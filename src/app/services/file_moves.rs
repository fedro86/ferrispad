//! Files and folders a plugin renamed or moved, and where a path that was
//! theirs leads now (T0258): what an open tab, the recent files and a Save
//! follow.

use std::fs;
use std::path::{MAIN_SEPARATOR, Path, PathBuf, is_separator};

/// How many dangling links [`physical`] goes through.
const MAX_LINKS: usize = 40;

/// A rename or a move that was done. Both paths are resolved, as the plugin
/// API resolves them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMove {
    pub old: PathBuf,
    pub new: PathBuf,
}

/// Where `path` is after `moves`, done one after the other. `None`: where
/// it was.
pub fn follow(moves: &[FileMove], path: &str) -> Option<String> {
    let mut now = path.to_string();
    for step in moves {
        if let Some(new) = step.follow(&now) {
            now = new;
        }
    }
    (now != path).then_some(now)
}

impl FileMove {
    /// The new path of `path`, when it is what was moved or below it. It is
    /// written as `path` is, from the last folder the move did not touch:
    /// through the same link, with the same separator.
    fn follow(&self, path: &str) -> Option<String> {
        let at = physical(Path::new(path))?;
        let below = at.strip_prefix(&self.old).ok().or_else(|| {
            // Where case does not count, the old name still finds the file.
            self.only_case().then(|| at.strip_prefix(&self.new).ok())?
        })?;
        let (dir, name) = Path::new(path).ancestors().skip(1).find_map(|dir| {
            let at = physical(dir)?;
            let above = self.old != at && self.old.starts_with(&at);
            let name = self.new.strip_prefix(&at).ok().filter(|_| above)?;
            Some((dir.to_str()?, name))
        })?;
        let sep = path[dir.len()..]
            .chars()
            .next()
            .filter(|c| is_separator(*c));
        let mut new = dir.to_string();
        new.extend(sep);
        for (i, part) in name.components().chain(below.components()).enumerate() {
            if i > 0 {
                new.push(sep.unwrap_or(MAIN_SEPARATOR));
            }
            new.push_str(part.as_os_str().to_str()?);
        }
        Some(new)
    }

    /// Whether the two names differ in upper and lower case only.
    fn only_case(&self) -> bool {
        let lower = |p: &Path| p.to_string_lossy().to_lowercase();
        lower(&self.old) == lower(&self.new)
    }
}

/// `path` with its links resolved, as `fs::canonicalize` gives it, also when
/// there is nothing at `path` any more.
fn physical(path: &Path) -> Option<PathBuf> {
    let mut path = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        let (base, rest) = path.ancestors().find_map(|a| {
            let dir = match a.as_os_str().is_empty() {
                true => Path::new("."),
                false => a,
            };
            Some((fs::canonicalize(dir).ok()?, path.strip_prefix(a).ok()?))
        })?;
        let mut rest = rest.components();
        let Some(first) = rest.next() else {
            return Some(base);
        };
        let entry = base.join(first);
        match fs::read_link(&entry) {
            // A dangling link: on from where it points.
            Ok(target) => path = base.join(target).join(rest.as_path()),
            Err(_) => return Some(entry.join(rest.as_path())),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with `files`, and its path as [`physical`] gives it.
    fn folder(files: &[&str]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, file).unwrap();
        }
        let real = fs::canonicalize(dir.path()).unwrap();
        (dir, real)
    }

    /// Renames in `real`, as the plugin API does.
    fn rename(real: &Path, old: &str, new: &str) -> FileMove {
        let (old, new) = (real.join(old), real.join(new));
        fs::rename(&old, &new).unwrap();
        FileMove { old, new }
    }

    #[test]
    fn file_moves_follow_a_file_and_a_folder() {
        let (dir, real) = folder(&["a.txt", "src/deep/b.txt", "src2/c.txt"]);
        // As the user opened it: not resolved (macOS's temp folder is a
        // link, Windows resolves to `\\?\`).
        let at = |name: &str| format!("{}/{name}", dir.path().display());
        let moves = [rename(&real, "a.txt", "src/a.txt")];
        assert_eq!(follow(&moves, &at("a.txt")), Some(at("src/a.txt")));
        let moves = [rename(&real, "src", "lib")];
        assert_eq!(
            follow(&moves, &at("src/deep/b.txt")),
            Some(at("lib/deep/b.txt"))
        );
        assert_eq!(follow(&moves, &at("src2/c.txt")), None, "another folder");
        assert_eq!(follow(&moves, &at("none/d.txt")), None);
        assert_eq!(follow(&moves, ""), None);
    }

    #[test]
    fn file_moves_are_followed_in_order() {
        let (dir, real) = folder(&["a", "b"]);
        let at = |name: &str| format!("{}/{name}", dir.path().display());
        // Two files that change names.
        let moves = [
            rename(&real, "a", "t"),
            rename(&real, "b", "a"),
            rename(&real, "t", "b"),
        ];
        assert_eq!(follow(&moves, &at("a")), Some(at("b")));
        assert_eq!(follow(&moves, &at("b")), Some(at("a")));
        // There and back.
        let moves = [rename(&real, "a", "t"), rename(&real, "t", "a")];
        assert_eq!(follow(&moves, &at("a")), None);
    }

    /// On macOS and Windows the old name still finds the file.
    #[test]
    fn file_moves_follow_a_change_of_case() {
        let (dir, real) = folder(&["readme.txt", "src/a.txt"]);
        let at = |name: &str| format!("{}/{name}", dir.path().display());
        let moves = [
            rename(&real, "readme.txt", "README.txt"),
            rename(&real, "src", "Src"),
        ];
        assert_eq!(follow(&moves, &at("readme.txt")), Some(at("README.txt")));
        assert_eq!(follow(&moves, &at("src/a.txt")), Some(at("Src/a.txt")));
    }

    #[cfg(unix)]
    #[test]
    fn file_moves_follow_through_links() {
        let (dir, real) = folder(&["src/a.txt", "src/b.txt"]);
        let at = |name: &str| format!("{}/{name}", dir.path().display());
        std::os::unix::fs::symlink("src", real.join("link")).unwrap();
        std::os::unix::fs::symlink("src/b.txt", real.join("b")).unwrap();
        let moves = [rename(&real, "src/a.txt", "src/c.txt")];
        assert_eq!(follow(&moves, &at("link/a.txt")), Some(at("link/c.txt")));
        // The links lead nowhere now.
        let moves = [rename(&real, "src", "lib")];
        assert_eq!(follow(&moves, &at("link/b.txt")), Some(at("lib/b.txt")));
        assert_eq!(follow(&moves, &at("b")), Some(at("lib/b.txt")));
    }
}
