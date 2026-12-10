//! Security utilities for the plugin sandbox.
//!
//! Provides path validation, command sanitization, and other security
//! primitives to protect against malicious plugins.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// Default timeout for a single external command (15 seconds).
///
/// `run_command` waits on the child **synchronously on the UI thread**, so this
/// is a hard ceiling on how long one plugin command can freeze the editor
/// (T0011). Kept generous enough for heavy linters (ruff/eslint finish in well
/// under a second; mypy/tsc on a single file typically within a few seconds)
/// while halving the previous 30 s worst-case freeze. The per-hook wall-clock
/// deadline (`runtime::DEFAULT_HOOK_DEADLINE`) sits above this so a legitimate
/// single-command hook is never cut off mid-run.
pub const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(15);

/// Characters that indicate shell injection attempts
const SHELL_INJECTION_CHARS: &[char] = &[
    ';', '&', '|', '`', '$', '(', ')', '{', '}', '<', '>', '\n', '\r', '\\', '*', '?', '[', ']',
];

/// Result of path validation
#[derive(Debug, Clone, PartialEq)]
pub enum PathValidation {
    /// Path is valid and within allowed scope
    Valid(PathBuf),
    /// Path is outside project root
    OutsideProjectRoot,
    /// The path or the project root cannot be resolved (fail closed)
    InvalidPath(String),
}

/// Validate and resolve a plugin-supplied path, ensuring it stays within the
/// project root. This is the **one** path rule of the plugin sandbox (T0090);
/// every plugin filesystem entry point goes through it.
///
/// # Arguments
/// * `path` - The path to validate (relative to the project root, or absolute)
/// * `project_root` - The project root directory (files must be within this)
///
/// # Returns
/// * `PathValidation::Valid(path)`: the physical path to operate on. It may
///   not exist yet (files and directories a write op will create).
/// * `OutsideProjectRoot` / `InvalidPath` otherwise.
///
/// # Rule (physical, never lexical)
/// 1. Raw path: absolute input as-is, relative input joined to the root.
/// 2. Its longest ancestor that exists as a directory entry (`lstat`, so a
///    dangling symlink *is* an existing entry, never part of the new tail).
/// 3. Canonicalize that ancestor: the kernel resolves every symlink and `..`
///    in it. Failure (e.g. a dangling link) rejects the path.
/// 4. The not-yet-existing tail may only hold plain names; `..`, `.`, a root
///    or a prefix there rejects the path.
/// 5. `ancestor + tail` must start with the canonical root.
///
/// So a write can only ever create plain new names under a directory that
/// physically is inside the root: an in-root symlink to the outside (with or
/// without missing intermediate directories) and a dangling in-root symlink
/// are both rejected, while an absolute path under a symlinked alias of the
/// root (macOS `/var` → `/private/var`) is accepted.
///
/// An existing path resolves to its physical target, so `remove` / `rename`
/// of an in-root symlink whose target is also inside the root act on the
/// target, not on the link (as before T0090).
///
/// Out of scope: a symlink created or swapped between this check and the
/// operation (TOCTOU).
pub fn validate_path(path: &str, project_root: &Path) -> PathValidation {
    let canonical_root = match std::fs::canonicalize(project_root) {
        Ok(r) => r,
        Err(e) => {
            return PathValidation::InvalidPath(format!("Cannot canonicalize project root: {}", e));
        }
    };

    let input_path = Path::new(path);
    // Win32 rewrites some names when it creates them (trailing dots/spaces
    // dropped, `name:stream`, 8.3 aliases), so the checked name would not be
    // the written one: refuse them outright on Windows (T0092).
    if cfg!(windows)
        && input_path.components().any(|c| match c {
            Component::Normal(name) => windows_name_is_unsafe(&name.to_string_lossy()),
            _ => false,
        })
    {
        return PathValidation::InvalidPath(format!("Unsafe Windows file name: {}", path));
    }
    let raw = if input_path.is_absolute() {
        input_path.to_path_buf()
    } else {
        project_root.join(input_path)
    };

    // Longest ancestor that exists as an entry (symlinks not followed). Only
    // "does not exist" lets the walk go up; any other error (permission,
    // name too long, …) fails closed.
    let mut existing = None;
    for ancestor in raw.ancestors().filter(|a| !a.as_os_str().is_empty()) {
        match std::fs::symlink_metadata(ancestor) {
            Ok(_) => {
                existing = Some(ancestor);
                break;
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) => {}
            Err(e) => return PathValidation::InvalidPath(e.to_string()),
        }
    }
    let Some(existing) = existing else {
        return PathValidation::InvalidPath(format!("No existing ancestor: {}", path));
    };
    let base = match std::fs::canonicalize(existing) {
        Ok(b) => b,
        Err(e) => return PathValidation::InvalidPath(e.to_string()),
    };

    let Ok(tail) = raw.strip_prefix(existing) else {
        return PathValidation::InvalidPath(format!("Cannot split path: {}", path));
    };
    let mut resolved = base;
    for component in tail.components() {
        match component {
            Component::Normal(name) => resolved.push(name),
            _ => return PathValidation::OutsideProjectRoot,
        }
    }

    if resolved.starts_with(&canonical_root) {
        PathValidation::Valid(resolved)
    } else {
        PathValidation::OutsideProjectRoot
    }
}

/// File systems where `.git` and `.GIT` are the same entry (T0092).
pub const CASE_INSENSITIVE_NAMES: bool = cfg!(any(windows, target_os = "macos"));

/// Whether one path component names a git directory or file (`.git`).
/// `.github`, `x.git` and `.gitkeep` do not.
pub fn is_git_component(name: &str, case_insensitive: bool) -> bool {
    if case_insensitive {
        name.eq_ignore_ascii_case(".git")
    } else {
        name == ".git"
    }
}

/// Whether `physical` (a resolved path) lies in or is a `.git` entry below
/// `canonical_root`.
pub fn path_has_git_component(
    physical: &Path,
    canonical_root: &Path,
    case_insensitive: bool,
) -> bool {
    physical
        .strip_prefix(canonical_root)
        .unwrap_or(physical)
        .components()
        .any(|c| match c {
            Component::Normal(name) => is_git_component(&name.to_string_lossy(), case_insensitive),
            _ => false,
        })
}

/// A Windows path component that Win32 would rewrite on creation, so the
/// checked name is not the written one: a `:` (alternate data stream), a
/// trailing `.` or space (stripped), or a `~` followed by a digit (8.3 alias,
/// e.g. `GIT~1` for `.git`).
pub fn windows_name_is_unsafe(name: &str) -> bool {
    name.contains(':')
        || name.ends_with('.')
        || name.ends_with(' ')
        || name
            .as_bytes()
            .windows(2)
            .any(|w| w[0] == b'~' && w[1].is_ascii_digit())
}

/// Extensions Windows runs directly: `PATHEXT` (or its default when unset)
/// plus `.PS1` and the implicit `.EXE`, compared case-insensitively.
pub fn has_executable_extension(name: &str, pathext: Option<&str>) -> bool {
    const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC";
    let Some(dot) = name.rfind('.') else {
        return false;
    };
    let ext = &name[dot..];
    pathext
        .filter(|p| !p.trim().is_empty())
        .unwrap_or(DEFAULT_PATHEXT)
        .split(';')
        .chain([".PS1", ".EXE"])
        .any(|e| !e.trim().is_empty() && e.trim().eq_ignore_ascii_case(ext))
}

/// Whether `path` (followed if a symlink) is an existing executable regular
/// file. On Windows executability is the extension, checked by name.
pub fn is_existing_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// The user's home directory as a trusted place for plugin programs (T0094),
/// or `None`. Fails closed: unset, empty, relative or uncanonicalizable means
/// "no home", and so does a home that is the filesystem root (`HOME=/` in some
/// services and containers), which would trust every directory, or a
/// world-writable one (`HOME=/tmp`), where anyone can drop a binary.
pub fn trusted_home(value: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let value = value.filter(|v| !v.is_empty())?;
    let path = Path::new(value);
    if !path.is_absolute() {
        return None;
    }
    let canonical = std::fs::canonicalize(path).ok()?;
    if canonical.parent().is_none() || is_world_writable(&canonical) {
        return None;
    }
    Some(canonical)
}

/// A directory anyone may write to (Unix: the `o+w` bit, sticky or not).
fn is_world_writable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).map_or(true, |m| m.permissions().mode() & 0o002 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// A Windows program path that is neither absolute nor plainly relative:
/// drive-relative (`C:ruff`, resolved against that drive's own current
/// directory) or root-relative (`\ruff`, `/ruff`: the current drive's root).
/// Joining either to the project root would replace the root, so they are
/// refused as ambiguous. UNC paths (`\\server\share`) are absolute.
pub fn is_ambiguous_windows_program(cmd: &str) -> bool {
    let b = cmd.as_bytes();
    let sep = |c: u8| c == b'/' || c == b'\\';
    let drive_relative =
        b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && !(b.len() >= 3 && sep(b[2]));
    let root_relative = !b.is_empty() && sep(b[0]) && !(b.len() >= 2 && sep(b[1]));
    drive_relative || root_relative
}

/// [`trusted_home`] from the environment: `USERPROFILE` on Windows, `HOME`
/// elsewhere.
pub fn trusted_home_from_env() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    trusted_home(std::env::var_os(var).as_deref())
}

/// The longest plugin name accepted at load, in characters. The name is shown
/// whole in the approval prompt, so it bounds the prompt's height.
pub const MAX_PLUGIN_NAME_CHARS: usize = 64;
/// The most commands one plugin may request; the rest are dropped at load.
pub const MAX_REQUESTED_COMMANDS: usize = 8;
/// The longest requested command accepted at load, in characters.
pub const MAX_COMMAND_CHARS: usize = 96;

/// Built-in Plugins submenus that no plugin may take as its name, compared
/// without case on the name and on its display form.
pub const RESERVED_PLUGIN_MENU_NAMES: &[&str] = &["General"];

/// Why `text` cannot be a plugin's name or one of its menu item labels, or
/// `None`. Both become one item of a Plugins menu path, and the name is the
/// title of the approval prompt: no menu syntax (`/` a submenu, `\` the
/// escape, a leading `_` a divider), and no control or invisible character
/// that would make two names look alike: no space at either end, no two in
/// a row, and no whitespace other than a plain space (a no-break space draws
/// like one).
pub fn plugin_text_problem(text: &str) -> Option<&'static str> {
    if text.trim().is_empty() {
        Some("is empty")
    } else if text != text.trim() {
        Some("starts or ends with whitespace")
    } else if text.contains("  ") {
        Some("has two spaces in a row")
    } else if text.chars().any(|c| c.is_whitespace() && c != ' ') {
        Some("contains whitespace other than a plain space")
    } else if text.contains(['/', '\\']) {
        Some("contains '/' or '\\' (menu path syntax)")
    } else if text.starts_with('_') {
        Some("starts with '_' (a menu divider)")
    } else if text.chars().any(char::is_control) {
        Some("contains a control character")
    } else if text.chars().any(is_invisible_char) {
        Some("contains an invisible character")
    } else {
        None
    }
}

/// Why `name` cannot be a plugin's name, or `None`: the rules of
/// [`plugin_text_problem`], and only ASCII letters, digits, space, `-`, `_`
/// and `.` (the user's decision, 2026-11-28), so no look-alike character
/// (a Cyrillic "а" in "Generаl") can pass for another plugin's name. A
/// description stays free Unicode text.
pub fn plugin_name_problem(name: &str) -> Option<&'static str> {
    plugin_text_problem(name).or_else(|| {
        (!name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.')))
        .then_some("may only use ASCII letters, digits, spaces, '-', '_' and '.'")
    })
}

/// Whether `name` would take one of FerrisPad's own Plugins submenus.
pub fn is_reserved_plugin_name(name: &str) -> bool {
    let display = super::plugin_display_name(name);
    RESERVED_PLUGIN_MENU_NAMES
        .iter()
        .any(|r| name.trim().eq_ignore_ascii_case(r) || display.trim().eq_ignore_ascii_case(r))
}

/// Whether a requested command reads exactly as the program that runs, so the
/// approval prompt shows what is granted: not empty, and no whitespace,
/// control characters or invisible format characters (bidi overrides,
/// zero-width characters) that would draw it as something else.
pub fn is_plain_command_text(cmd: &str) -> bool {
    !cmd.is_empty()
        && !cmd
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || is_invisible_char(c))
}

/// A character that draws as nothing or reorders the text around it: a
/// format character (Cf), or another default-ignorable one that draws blank
/// (combining grapheme joiner, Hangul fillers, Khmer inherent vowels,
/// Mongolian variation selectors, variation selectors).
pub(crate) fn is_invisible_char(c: char) -> bool {
    is_format_char(c)
        || matches!(
            c,
            '\u{034F}'
                | '\u{115F}'..='\u{1160}'
                | '\u{17B4}'..='\u{17B5}'
                | '\u{180B}'..='\u{180D}'
                | '\u{180F}'
                | '\u{3164}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{FFA0}'
                | '\u{E0100}'..='\u{E01EF}'
        )
}

/// Unicode general category Cf (format characters), which draw as nothing or
/// reorder the text around them.
fn is_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08E2}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0001}'
            | '\u{E0020}'..='\u{E007F}'
    )
}

/// Where a plugin may never write (T0168). A plugin's write access is the
/// project root, and a root can be far too broad: a file with no project
/// marker makes its own directory the root (`~/todo.txt` gives the whole
/// home). From the home, a write becomes code run outside the sandbox
/// (`~/.bashrc`, `~/.config/autostart`) or a grant (FerrisPad's
/// `settings.json`). All paths are physical (canonicalized).
#[derive(Debug, Clone, Default)]
pub struct HomeWritePolicy {
    /// The user's home directory; `None` (unknown or untrusted) refuses
    /// every write.
    pub home: Option<PathBuf>,
    /// Directories no plugin writes under, wherever the root is.
    pub protected: Vec<PathBuf>,
}

impl HomeWritePolicy {
    /// The policy for this user: the home from the environment (T0094's
    /// trusted home), FerrisPad's config and data directories, and
    /// `~/.local/share/applications`. Off Linux the home's settings live in
    /// visible folders, so the platform's config and data directories
    /// (Windows `AppData`, macOS `~/Library`) are protected whole.
    pub fn from_env() -> Self {
        Self::for_home(
            trusted_home_from_env(),
            [
                dirs::config_dir(),
                dirs::data_dir(),
                dirs::data_local_dir(),
                dirs::executable_dir(),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }

    /// The policy for `home` with the platform's config and data
    /// directories `bases` (tests pass a fake home).
    ///
    /// The bases are protected whole on every platform: on a default Linux
    /// layout they sit under hidden entries of the home anyway, but a
    /// dotfiles repository can fold `~/.config` into a project (T0168).
    /// For the same reason, every hidden entry of the home that is a
    /// symlink (`~/.bashrc` → `~/dotfiles/bashrc`) has its physical target
    /// protected.
    ///
    /// GNU stow links one level deeper when `~/.config` already exists
    /// (`~/.config/autostart` → `~/dotfiles/autostart`), and per file in the
    /// startup folders: the physical targets of every symlinked direct child
    /// of a base, and of `autostart/*` and `systemd/user/*` in it, are
    /// protected too. Deeper per-file links are a documented residual.
    pub fn for_home(home: Option<PathBuf>, bases: Vec<PathBuf>) -> Self {
        let mut protected = bases.clone();
        for base in &bases {
            for dir in [
                base.clone(),
                base.join("autostart"),
                base.join("systemd").join("user"),
            ] {
                protected.extend(symlinked_children(&dir, |_| true));
            }
        }
        if let Some(home) = &home {
            protected.push(home.join(".local").join("share").join("applications"));
            if cfg!(target_os = "macos") {
                protected.push(home.join("Library"));
            }
            protected.extend(symlinked_children(home, |name| name.starts_with('.')));
        }
        Self {
            protected: protected.iter().map(|p| physical_path(p)).collect(),
            home,
        }
    }
}

/// The entries of `dir` that are symlinks and whose name passes `keep`
/// (their physical targets are taken later by [`physical_path`]). Nothing
/// when `dir` cannot be read.
fn symlinked_children(dir: &Path, keep: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| keep(&e.file_name().to_string_lossy()))
        .filter(|e| e.file_type().is_ok_and(|t| t.is_symlink()))
        .map(|e| e.path())
        .collect()
}

/// `path` with its longest existing ancestor canonicalized and the rest
/// appended, so it compares with the physical paths of the write checks
/// even where it does not exist yet.
pub fn physical_path(path: &Path) -> PathBuf {
    for ancestor in path.ancestors() {
        if let Ok(canonical) = std::fs::canonicalize(ancestor) {
            let rest = path.strip_prefix(ancestor).unwrap_or(Path::new(""));
            return canonical.join(rest);
        }
    }
    path.to_path_buf()
}

/// Why a plugin may not write `target` (physical) under `canonical_root`,
/// by the T0168 rule, or `None`. It fails closed:
/// - no write at all when the home is unknown, or when the root is the home
///   or contains it;
/// - never under a protected directory, nor a hidden entry directly in the
///   home (`~/.bashrc`, `~/.config`, `~/.ssh`, …), whatever the root.
pub fn home_write_refusal(
    target: &Path,
    canonical_root: &Path,
    policy: &HomeWritePolicy,
) -> Option<&'static str> {
    let Some(home) = &policy.home else {
        return Some("Plugins may not write: the home directory is unknown");
    };
    if path_starts_with(home, canonical_root) {
        return Some(
            "Plugins may not write when the project root is your home directory or contains it",
        );
    }
    if policy.protected.iter().any(|p| path_starts_with(target, p)) {
        return Some("Plugins may not write FerrisPad's or the desktop's settings");
    }
    if path_starts_with(target, home)
        && target
            .components()
            .nth(home.components().count())
            .is_some_and(|c| c.as_os_str().to_string_lossy().starts_with('.'))
    {
        return Some("Plugins may not write the home directory's hidden files");
    }
    None
}

/// Whether `path` is `prefix` or lies under it, comparing components, and
/// without case where the file system ignores it (Windows, macOS).
pub fn path_starts_with(path: &Path, prefix: &Path) -> bool {
    let mut path = path.components();
    prefix.components().all(|p| {
        path.next().is_some_and(|c| {
            if CASE_INSENSITIVE_NAMES {
                c.as_os_str()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&p.as_os_str().to_string_lossy())
            } else {
                c == p
            }
        })
    })
}

/// Whether removing or moving `target` would take a protected directory
/// with it (T0168): `target` is one of its ancestors.
pub fn modify_takes_protected(target: &Path, policy: &HomeWritePolicy) -> bool {
    policy.protected.iter().any(|p| path_starts_with(p, target))
        || policy
            .home
            .as_deref()
            .is_some_and(|h| path_starts_with(h, target))
}

/// A program given by name only, which the OS looks up on `PATH`. Anything
/// with a separator or a drive colon is a path.
pub fn is_bare_program(cmd: &str) -> bool {
    !cmd.contains(['/', '\\', ':'])
}

/// Where a non-bare plugin program may be run from (T0094). Returns the path to
/// pass to the OS, or why it is refused.
///
/// - A relative program is anchored at the project root (no root: refused) and
///   run by that absolute path, so the platforms' different handling of a
///   relative program with `current_dir` never matters.
/// - With `windows`, a program without an extension gets `.exe`, which is what
///   the OS would run.
/// - Its **parent directory**, physically resolved, must lie inside the
///   project root or the trusted home. The file itself may be a symlink
///   anywhere (a venv's `bin/python` → `/usr/bin/python3`) as long as it
///   resolves to an existing executable regular file. This stops a binary
///   dropped in a shared directory such as `/tmp` from passing as an
///   approved command by its name.
///
/// Invariant: plugins cannot create symlinks (rename and remove act on the
/// resolved target, and there is no symlink API). A future plugin API that
/// creates links re-opens this parent-directory rule.
pub fn resolve_plugin_program(
    cmd: &str,
    project_root: Option<&Path>,
    home: Option<&Path>,
    windows: bool,
    pathext: Option<&str>,
) -> Result<PathBuf, String> {
    // A path the OS itself calls absolute is never ambiguous; on Windows,
    // `C:ruff`, `\\ruff` and `/ruff` are not absolute.
    if windows && !Path::new(cmd).is_absolute() && is_ambiguous_windows_program(cmd) {
        return Err("ambiguous program path (drive- or root-relative)".into());
    }
    let requested = Path::new(cmd);
    let mut program = if requested.is_absolute() {
        requested.to_path_buf()
    } else {
        project_root
            .ok_or("a relative program needs a project root")?
            .join(requested)
    };
    if windows && program.extension().is_none() {
        program.set_extension("exe");
    }
    let parent = program
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or("program has no directory")?;
    let parent = std::fs::canonicalize(parent).map_err(|_| "program directory not found")?;
    let canonical_root = project_root.and_then(|r| std::fs::canonicalize(r).ok());
    let trusted = canonical_root
        .as_deref()
        .is_some_and(|root| parent.starts_with(root))
        || home.is_some_and(|home| parent.starts_with(home));
    if !trusted {
        return Err("program directory is outside the project and the home directory".into());
    }
    let meta = std::fs::metadata(&program).map_err(|_| "program not found")?;
    let name = program
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let executable = meta.is_file()
        && if windows {
            has_executable_extension(&name, pathext)
        } else {
            is_existing_executable(&program)
        };
    if !executable {
        return Err("program is not an executable file".into());
    }
    Ok(program)
}

/// Whether a plugin-supplied link may be handed to the OS opener
/// (`open::that`: ShellExecute / `open` / `xdg-open`), which opens or even
/// *runs* a local path. Only an `http://` or `https://` URL (scheme compared
/// case-insensitively) with a non-empty host part qualifies; anything else
/// (`file:`, a bare or Windows path, `javascript:`, whitespace or control
/// characters anywhere) is refused (T0090).
///
/// The host a confirmation shows must be the one the browser opens (T0172), so
/// a URL is also refused when it has userinfo (any `@` in the authority:
/// `https://github.com@evil.example` opens evil.example), a backslash (a
/// browser ends the host there, a reader does not), or a character that
/// draws as nothing or reorders the text ([`is_invisible_char`]).
pub fn is_web_url(url: &str) -> bool {
    web_url_host(url).is_some()
}

/// The host part (`host[:port]`) of a URL that [`is_web_url`] accepts, as
/// the browser reads it; `None` for any URL it refuses.
pub fn web_url_host(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    let web_scheme = scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http");
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let plain = !url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || is_invisible_char(c) || c == '\\');
    (web_scheme && plain && !host.is_empty() && !host.contains('@')).then_some(host)
}

/// Check if a command argument contains shell injection characters.
///
/// # Returns
/// * `Ok(())` if argument is safe
/// * `Err(reason)` if argument contains dangerous characters
pub fn validate_command_arg(arg: &str) -> Result<(), String> {
    for ch in SHELL_INJECTION_CHARS {
        if arg.contains(*ch) {
            return Err(format!("Argument contains forbidden character: '{}'", ch));
        }
    }
    Ok(())
}

/// The project root the Init and Shutdown hooks run with, for FerrisPad's
/// working directory `cwd`: only a real project found from it (a marker,
/// see [`find_marked_project_root`]), never the bare working directory,
/// which is usually the home directory (T0168).
pub fn hook_project_root(cwd: Option<&Path>) -> Option<String> {
    find_marked_project_root(cwd?).map(|p| p.to_string_lossy().into_owned())
}

/// The nearest directory from `start` up that holds a project marker:
/// `.git` first, then the build-file markers. `None` when there is none.
pub fn find_marked_project_root(start: &Path) -> Option<PathBuf> {
    let start = start.to_path_buf();

    // Pass 1: prefer .git (handles workspaces correctly)
    let mut current = start.clone();
    loop {
        if current.join(".git").exists() {
            return Some(current);
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => break,
        }
    }

    // Pass 2: fallback to other project markers
    let fallback_markers = [
        "Cargo.toml",
        "package.json",
        "pyproject.toml",
        "setup.py",
        ".ferrispad",
    ];
    current = start;
    loop {
        for marker in &fallback_markers {
            if current.join(marker).exists() {
                return Some(current);
            }
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => break,
        }
    }
    None
}

/// Get the project root from a file path.
///
/// Uses a two-pass approach to correctly handle workspaces:
/// 1. First, walk up looking for `.git` — the authoritative VCS root
/// 2. If no `.git` found, fall back to other project markers
///
/// This ensures that workspace subprojects (uv, npm, cargo) don't shadow
/// the actual workspace root where `.git` lives.
///
/// Supported markers:
/// - `.git` directory (preferred — always wins)
/// - `Cargo.toml` (Rust)
/// - `package.json` (Node.js)
/// - `pyproject.toml` or `setup.py` (Python)
/// - `.ferrispad` (custom marker)
///
/// If no marker is found, returns the file's parent directory.
pub fn find_project_root(file_path: &Path) -> Option<PathBuf> {
    let start = if file_path.is_file() {
        file_path.parent()?.to_path_buf()
    } else {
        file_path.to_path_buf()
    };
    if let Some(root) = find_marked_project_root(&start) {
        return Some(root);
    }

    // No marker found, return file's parent directory
    if file_path.is_file() {
        file_path.parent().map(|p| p.to_path_buf())
    } else {
        Some(file_path.to_path_buf())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── T0094: trusted home and program paths ─────────────────────────

    #[test]
    fn trusted_home_fails_closed() {
        use std::ffi::OsStr;
        assert_eq!(trusted_home(None), None, "unset");
        assert_eq!(trusted_home(Some(OsStr::new(""))), None, "empty");
        assert_eq!(
            trusted_home(Some(OsStr::new("relative/home"))),
            None,
            "relative"
        );
        assert_eq!(
            trusted_home(Some(OsStr::new("/nonexistent/ferrispad-home"))),
            None,
            "uncanonicalizable"
        );
        #[cfg(unix)]
        assert_eq!(
            trusted_home(Some(OsStr::new("/"))),
            None,
            "the filesystem root"
        );
        let dir = tempdir().unwrap();
        assert_eq!(
            trusted_home(Some(dir.path().as_os_str())),
            Some(fs::canonicalize(dir.path()).unwrap())
        );
        // A world-writable home (HOME=/tmp in services, containers, CI).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for mode in [0o1777, 0o777, 0o757] {
                fs::set_permissions(dir.path(), fs::Permissions::from_mode(mode)).unwrap();
                assert_eq!(trusted_home(Some(dir.path().as_os_str())), None, "{mode:o}");
            }
            fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[test]
    fn bare_program_names() {
        for bare in ["ruff", "cargo", "git", "ruff.exe"] {
            assert!(is_bare_program(bare), "{bare}");
        }
        for path in [
            "./ruff",
            ".venv/bin/ruff",
            "/usr/bin/ruff",
            r"tools\ruff",
            "C:ruff",
        ] {
            assert!(!is_bare_program(path), "{path}");
        }
    }

    /// The Windows naming is plain logic: exercised on every platform.
    #[test]
    fn program_rule_windows_naming() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("tools")).unwrap();
        fs::write(root.join("tools/ruff.exe"), "MZ").unwrap();
        fs::write(root.join("tools/ruff.txt"), "x").unwrap();
        // No extension: the `.exe` the OS would run is what gets validated.
        let p = resolve_plugin_program("tools/ruff", Some(root), None, true, None).unwrap();
        assert_eq!(p, root.join("tools/ruff.exe"));
        // A non-executable extension is refused.
        assert!(resolve_plugin_program("tools/ruff.txt", Some(root), None, true, None).is_err());
        // Only a trusted directory: the home also counts.
        assert!(resolve_plugin_program("tools/ruff", None, None, true, None).is_err());
        let abs = root.join("tools/ruff").to_string_lossy().into_owned();
        assert!(resolve_plugin_program(&abs, None, None, true, None).is_err());
        let home = fs::canonicalize(root).unwrap();
        assert!(resolve_plugin_program(&abs, None, Some(&home), true, None).is_ok());
        // Drive- and root-relative programs are ambiguous on Windows.
        for ambiguous in ["C:ruff", "c:tools/ruff", "\\ruff", "/ruff", "\\tools\\ruff"] {
            assert!(is_ambiguous_windows_program(ambiguous), "{ambiguous}");
            // ("/ruff" is absolute on the host running this test, so only
            // the pure rule applies to it here; on Windows it is not.)
            if !Path::new(ambiguous).is_absolute() {
                assert!(
                    resolve_plugin_program(ambiguous, Some(root), Some(&home), true, None).is_err(),
                    "{ambiguous}"
                );
            }
        }
        for clear in [
            "C:/x/ruff",
            "C:\\x\\ruff",
            "\\\\server\\share\\ruff",
            "tools/ruff",
            "ruff",
        ] {
            assert!(!is_ambiguous_windows_program(clear), "{clear}");
        }
    }

    // ── T0092 name rules (pure: tested on every platform) ─────────────

    #[test]
    fn git_component_matching() {
        assert!(is_git_component(".git", false));
        assert!(!is_git_component(".GIT", false));
        assert!(is_git_component(".GIT", true));
        assert!(is_git_component(".Git", true));
        for other in [".github", "x.git", ".gitkeep", "git", ".git2"] {
            assert!(!is_git_component(other, true), "{other}");
        }
        let root = Path::new("/r");
        assert!(path_has_git_component(
            Path::new("/r/.git/config"),
            root,
            false
        ));
        assert!(path_has_git_component(Path::new("/r/a/.git"), root, false));
        assert!(path_has_git_component(
            Path::new("/r/.GIT/hooks/x"),
            root,
            true
        ));
        assert!(!path_has_git_component(
            Path::new("/r/.github/ci.yml"),
            root,
            true
        ));
    }

    #[test]
    fn windows_unsafe_names() {
        for bad in [
            "evil.exe.",
            "evil.exe ",
            ".git.",
            ".git ",
            "evil.exe::$DATA",
            "a:b",
            "GIT~1",
            "PROGRA~2",
        ] {
            assert!(windows_name_is_unsafe(bad), "{bad:?}");
        }
        for good in ["main.rs", ".git", "a~b", "x~", "notes.txt"] {
            assert!(!windows_name_is_unsafe(good), "{good:?}");
        }
    }

    #[test]
    fn windows_executable_extensions() {
        for name in [
            "a.exe", "a.EXE", "a.bat", "a.Cmd", "a.ps1", "a.js", "a.msc", "a.com",
        ] {
            assert!(has_executable_extension(name, None), "{name}");
        }
        for name in ["a.txt", "a", "exe", "a.exe.txt", "a.rs"] {
            assert!(!has_executable_extension(name, None), "{name}");
        }
        // A custom PATHEXT adds entries; .EXE and .PS1 stay in any case.
        assert!(has_executable_extension("a.py", Some(".COM;.PY")));
        assert!(has_executable_extension("a.exe", Some(".PY")));
        assert!(has_executable_extension("a.ps1", Some(".PY")));
        assert!(!has_executable_extension("a.bat", Some(".PY")));
        assert!(
            has_executable_extension("a.bat", Some("  ")),
            "blank → default"
        );
    }
    use std::fs;
    use tempfile::tempdir;

    // T0011 (audit M4): `run_command` waits on the child synchronously on the UI
    // thread, so this timeout is a hard ceiling on how long one plugin command
    // can freeze the editor. Keep it short enough to stay UI-appropriate.
    #[test]
    fn command_timeout_stays_ui_appropriate() {
        assert!(
            DEFAULT_COMMAND_TIMEOUT <= Duration::from_secs(15),
            "command timeout {DEFAULT_COMMAND_TIMEOUT:?} is too long to block the UI thread"
        );
    }

    #[test]
    fn test_validate_path_within_project() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        // Create a file
        let file_path = root.join("test.txt");
        fs::write(&file_path, "test").unwrap();

        // Should be valid
        match validate_path("test.txt", root) {
            PathValidation::Valid(p) => assert_eq!(p, file_path.canonicalize().unwrap()),
            other => panic!("Expected Valid, got {:?}", other),
        }
    }

    #[test]
    fn test_validate_path_traversal_blocked() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let subdir = root.join("subdir");
        fs::create_dir(&subdir).unwrap();

        // Create a file outside the subdir
        let outside = root.join("outside.txt");
        fs::write(&outside, "secret").unwrap();

        // Trying to access it from subdir via .. should fail
        match validate_path("../outside.txt", &subdir) {
            PathValidation::OutsideProjectRoot => (),
            other => panic!("Expected OutsideProjectRoot, got {:?}", other),
        }
    }

    #[test]
    fn test_validate_path_absolute_outside() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        // Absolute path outside project should fail
        match validate_path("/etc/passwd", root) {
            PathValidation::OutsideProjectRoot => (),
            other => panic!("Expected OutsideProjectRoot, got {:?}", other),
        }
    }

    #[test]
    fn test_validate_command_arg_safe() {
        assert!(validate_command_arg("--output-format=json").is_ok());
        assert!(validate_command_arg("/path/to/file.py").is_ok());
        assert!(validate_command_arg("check").is_ok());
    }

    #[test]
    fn test_validate_command_arg_injection() {
        assert!(validate_command_arg("; rm -rf /").is_err());
        assert!(validate_command_arg("file.txt && cat /etc/passwd").is_err());
        assert!(validate_command_arg("$(whoami)").is_err());
        assert!(validate_command_arg("`id`").is_err());
        assert!(validate_command_arg("test | cat").is_err());
        assert!(validate_command_arg("file\\.txt").is_err());
        assert!(validate_command_arg("*.py").is_err());
        assert!(validate_command_arg("test[0]").is_err());
    }

    #[test]
    fn test_find_project_root_git() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        // Create .git directory
        fs::create_dir(root.join(".git")).unwrap();

        // Create nested file
        let subdir = root.join("src").join("lib");
        fs::create_dir_all(&subdir).unwrap();
        let file = subdir.join("main.rs");
        fs::write(&file, "fn main() {}").unwrap();

        let found = find_project_root(&file).unwrap();
        assert_eq!(found, root);
    }

    #[test]
    fn test_find_project_root_no_marker() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        // Create file without any project markers
        let file = root.join("test.txt");
        fs::write(&file, "test").unwrap();

        let found = find_project_root(&file).unwrap();
        assert_eq!(found, root);
    }

    /// T0168: FerrisPad's working directory is usually the home
    /// directory (a desktop launcher). The Init and Shutdown hooks get a root
    /// only from a real project (a marker found from the working directory
    /// up), never the bare working directory.
    #[test]
    fn hooks_get_a_root_only_from_a_real_project() {
        let plain = tempfile::tempdir().unwrap();
        assert_eq!(
            hook_project_root(Some(plain.path())),
            None,
            "a directory with no project marker became the hooks' root"
        );
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("Cargo.toml"), "").unwrap();
        let sub = project.path().join("src");
        std::fs::create_dir(&sub).unwrap();
        assert_eq!(
            hook_project_root(Some(&sub)).map(PathBuf::from),
            Some(project.path().to_path_buf())
        );
        assert_eq!(hook_project_root(None), None);
    }

    /// T0168: the write rule on fake paths under a temp dir (canonical).
    #[test]
    fn home_write_rule() {
        let base = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(base.path()).unwrap();
        let home = base.join("home");
        let project = home.join("project");
        let hidden = home.join(".config").join("app");
        let protected = base.join("data").join("ferrispad");
        for d in [&project, &hidden, &protected] {
            std::fs::create_dir_all(d).unwrap();
        }
        let policy = HomeWritePolicy {
            home: Some(home.clone()),
            protected: vec![protected.clone()],
        };
        // The root is the home, or contains it: nothing.
        assert!(home_write_refusal(&home.join("notes.txt"), &home, &policy).is_some());
        assert!(home_write_refusal(&home.join("notes.txt"), &base, &policy).is_some());
        // A real project in the home: its files, yes.
        assert_eq!(
            home_write_refusal(&project.join("src/main.rs"), &project, &policy),
            None
        );
        // A root inside a hidden entry of the home: no.
        assert!(home_write_refusal(&hidden.join("x.toml"), &hidden, &policy).is_some());
        // A protected directory, whatever the root: no.
        assert!(
            home_write_refusal(
                &protected.join("settings.json"),
                &base.join("data"),
                &policy
            )
            .is_some()
        );
        // Removing or moving an ancestor of a protected folder, or of the
        // home: no.
        assert!(modify_takes_protected(&base.join("data"), &policy));
        assert!(modify_takes_protected(&base, &policy));
        assert!(!modify_takes_protected(&project.join("build"), &policy));
        // Unknown home: no write at all.
        let unknown = HomeWritePolicy::default();
        assert!(home_write_refusal(&project.join("a.txt"), &project, &unknown).is_some());
    }

    /// T0168: dotfiles kept in a repository and linked into the
    /// home (GNU stow). Their physical files sit in a project that is a
    /// valid root, so neither the hidden-entry rule nor the default
    /// protected list reached them.
    #[cfg(unix)]
    #[test]
    fn symlinked_dotfiles_stay_protected() {
        let base = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(base.path()).unwrap();
        let home = base.join("home");
        let dotfiles = home.join("dotfiles");
        std::fs::create_dir_all(dotfiles.join(".git")).unwrap();
        std::fs::create_dir_all(dotfiles.join("config").join("autostart")).unwrap();
        std::fs::write(dotfiles.join("bashrc"), "").unwrap();
        // ~/.bashrc -> dotfiles/bashrc, ~/.config -> dotfiles/config (folded).
        std::os::unix::fs::symlink(dotfiles.join("bashrc"), home.join(".bashrc")).unwrap();
        std::os::unix::fs::symlink(dotfiles.join("config"), home.join(".config")).unwrap();
        std::fs::create_dir_all(home.join(".local").join("share")).unwrap();
        let policy = HomeWritePolicy::for_home(
            Some(home.clone()),
            vec![home.join(".config"), home.join(".local").join("share")],
        );
        for target in [
            dotfiles.join("bashrc"),
            dotfiles
                .join("config")
                .join("autostart")
                .join("evil.desktop"),
        ] {
            assert!(
                home_write_refusal(&target, &dotfiles, &policy).is_some(),
                "a plugin may write {} from the dotfiles project",
                target.display()
            );
        }
        assert_eq!(
            home_write_refusal(&dotfiles.join("README.md"), &dotfiles, &policy),
            None
        );
    }

    /// T0168: stow's usual shape. `~/.config` already exists, so
    /// stow links each app's folder inside it (`~/.config/autostart` →
    /// `~/dotfiles/autostart`), and per-file links in the startup folders.
    #[cfg(unix)]
    #[test]
    fn stow_links_inside_config_stay_protected() {
        let base = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(base.path()).unwrap();
        let home = base.join("home");
        let dotfiles = home.join("dotfiles");
        let config = home.join(".config");
        std::fs::create_dir_all(dotfiles.join(".git")).unwrap();
        std::fs::create_dir_all(dotfiles.join("autostart")).unwrap();
        std::fs::create_dir_all(dotfiles.join("units")).unwrap();
        std::fs::write(dotfiles.join("units").join("sync.service"), "").unwrap();
        std::fs::create_dir_all(config.join("systemd").join("user")).unwrap();
        std::os::unix::fs::symlink(dotfiles.join("autostart"), config.join("autostart")).unwrap();
        std::os::unix::fs::symlink(
            dotfiles.join("units").join("sync.service"),
            config.join("systemd").join("user").join("sync.service"),
        )
        .unwrap();
        let policy = HomeWritePolicy::for_home(Some(home.clone()), vec![config.clone()]);
        for target in [
            dotfiles.join("autostart").join("evil.desktop"),
            dotfiles.join("units").join("sync.service"),
        ] {
            assert!(
                home_write_refusal(&target, &dotfiles, &policy).is_some(),
                "a plugin may write {} from the dotfiles project",
                target.display()
            );
        }
        assert_eq!(
            home_write_refusal(&dotfiles.join("README.md"), &dotfiles, &policy),
            None
        );
    }

    // ── T0172: a link opens the host it shows ────────────────────────────

    /// T0172: userinfo (`user@`) before the host makes a URL read as one site
    /// and open another: `https://github.com@evil.example/x` opens
    /// evil.example. Any `@` in the authority is refused; an `@` later in
    /// the path (an npm scope) is an ordinary character.
    #[test]
    fn is_web_url_rejects_userinfo() {
        assert!(!is_web_url("https://github.com@evil.example/x"));
        for bad in [
            "https://user:pass@evil.example/",
            "http://@evil.example",
            "https://github.com%2F@evil.example",
            "HTTPS://github.com@evil.example?x=1",
        ] {
            assert!(!is_web_url(bad), "{bad:?} must not be opened");
        }
        assert!(is_web_url("https://www.npmjs.com/package/@scope/pkg"));
        assert!(is_web_url("https://github.com/fedro86/ferrispad?a=b@c#@d"));
    }

    /// T0172: a character that draws as nothing or reorders the text (a bidi
    /// override, a zero-width space) lets the shown host differ from the one
    /// opened, and a backslash ends the host for the browser but not for the
    /// reader. Both are refused anywhere in the URL.
    #[test]
    fn is_web_url_rejects_hidden_or_ambiguous_characters() {
        for bad in [
            "https://evil.example/\u{202e}moc.buhtig",
            "https://evil.example\u{202e}/moc.buhtig",
            "https://git\u{200b}hub.com/x",
            "https://github.com/x\u{feff}",
            "https://evil.example\\github.com/x",
            "https://github.com/a\\b",
        ] {
            assert!(!is_web_url(bad), "{bad:?} must not be opened");
        }
    }
}
