//! Replacing a file whole: the settings, the session.

use std::fs;
use std::io::Write;
use std::path::Path;

use crate::app::infrastructure::error::AppError;

/// Whether [`write_atomic`] waits until the new file is on the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flush {
    /// Wait. After a power cut the file is the old one or the new one. It
    /// costs several milliseconds for each file.
    ToDisk,
    /// Leave it to the operating system, as `fs::write` does. A power cut
    /// or a system crash soon after can lose the new text; a failed write,
    /// a full disk or a crash of FerrisPad cannot.
    LeaveToSystem,
}

impl Flush {
    /// Wait only when `path` is not there yet. A new file has no old text to
    /// fall back on, and what it replaces under another name may be deleted
    /// next. One that is there is only brought up to date.
    pub fn if_new(path: &Path) -> Self {
        if path.exists() {
            Self::LeaveToSystem
        } else {
            Self::ToDisk
        }
    }
}

/// Write `contents` to `path` atomically: a temp file in the same directory,
/// flushed to disk if `flush` says so, then renamed over the target. A write
/// that fails, or a crash in the middle, leaves the old file, never a
/// truncated one.
///
/// A symlinked `settings.json` (dotfiles repo, stow, home-manager) is
/// followed: the temp file is renamed onto the link's *target*, so the link
/// survives. The existing file's permissions are carried over.
pub fn write_atomic(path: &Path, contents: &[u8], flush: Flush) -> Result<(), AppError> {
    // canonicalize() fails when the file does not exist yet: write `path`.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = target.parent().unwrap_or_else(|| Path::new("."));
    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    // The pid keeps two instances closing at once from sharing a temp file.
    let tmp = dir.join(format!(".{}.{}.tmp", file_name, std::process::id()));
    let permissions = fs::metadata(&target).ok().map(|m| m.permissions());

    let result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.write_all(contents)?;
        if flush == Flush::ToDisk {
            file.sync_all()?;
        }
        drop(file);
        fs::rename(&tmp, &target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(AppError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let entries = fs::read_dir(dir).unwrap();
        entries
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    /// T0216: a file is flushed at its first write under a name, not at the
    /// later ones.
    #[test]
    fn write_atomic_flushes_a_new_name_only() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.tmp"), dir.path().join("b.tmp"));
        assert_eq!(Flush::if_new(&a), Flush::ToDisk);
        write_atomic(&a, b"one", Flush::if_new(&a)).unwrap();
        assert_eq!(Flush::if_new(&a), Flush::LeaveToSystem);
        assert_eq!(Flush::if_new(&b), Flush::ToDisk, "another name");
    }

    /// T0216: a write that fails leaves the target and no temp file.
    #[test]
    fn write_atomic_failed_leaves_nothing_behind() {
        for flush in [Flush::ToDisk, Flush::LeaveToSystem] {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("a.json");
            // The rename fails: a folder that is not empty is in its place.
            fs::create_dir_all(target.join("inside")).unwrap();
            assert!(write_atomic(&target, b"new", flush).is_err());
            assert_eq!(names(dir.path()), ["a.json"]);
        }
    }

    /// T0216: a replaced file keeps its permissions, and a new one has those
    /// `fs::write` gives it.
    #[cfg(unix)]
    #[test]
    fn write_atomic_permissions_are_not_looser() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode();
        for flush in [Flush::ToDisk, Flush::LeaveToSystem] {
            let dir = tempfile::tempdir().unwrap();
            let private = dir.path().join("private.tmp");
            fs::write(&private, "old").unwrap();
            fs::set_permissions(&private, fs::Permissions::from_mode(0o600)).unwrap();
            write_atomic(&private, b"new", flush).unwrap();
            assert_eq!(fs::read(&private).unwrap(), b"new");
            assert_eq!(mode(&private) & 0o777, 0o600);

            let (plain, new) = (dir.path().join("plain.tmp"), dir.path().join("new.tmp"));
            fs::write(&plain, "x").unwrap();
            write_atomic(&new, b"x", flush).unwrap();
            assert_eq!(mode(&new), mode(&plain));
        }
    }
}
