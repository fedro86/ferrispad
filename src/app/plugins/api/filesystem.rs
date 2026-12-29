//! File system operations exposed to Lua plugins.
//!
//! All paths are sandboxed to project_root via validate_path().

use std::path::{Path, PathBuf};
use std::process::Command;

use super::super::security::{PathValidation, validate_path};
use super::EditorApi;
use super::sandbox::{WriteKind, resolve_and_validate, resolve_for_write, scan_dir_recursive};
use crate::app::plugins::Truncated;
use crate::app::services::disk_state::{DiskState, write_whole};

/// Check if a file exists at the given path.
/// Returns true if the file exists AND is within project root, false otherwise.
pub fn file_exists(_: &mlua::Lua, this: &EditorApi, path: String) -> mlua::Result<bool> {
    let Some(ref project_root) = this.project_root else {
        return Ok(false);
    };

    match validate_path(&path, project_root) {
        PathValidation::Valid(canonical) => Ok(canonical.exists()),
        PathValidation::OutsideProjectRoot | PathValidation::InvalidPath(_) => {
            eprintln!(
                "[plugin:security] file_exists blocked: '{}' outside project root",
                path
            );
            Ok(false)
        }
    }
}

/// Read the contents of a file inside the project root.
/// Returns (content, nil) on success, (nil, error_msg) on failure.
pub fn read_file(
    lua: &mlua::Lua,
    this: &EditorApi,
    path: String,
) -> mlua::Result<(mlua::Value, Option<String>)> {
    let Some(ref project_root) = this.project_root else {
        return Ok((mlua::Value::Nil, Some("No project root".to_string())));
    };

    match validate_path(&path, project_root) {
        PathValidation::Valid(canonical) => {
            let disk = DiskState::stat(&canonical);
            match std::fs::read_to_string(&canonical) {
                Ok(content) => {
                    // What a `write_file` of this call may replace (T0236).
                    let seen = disk.holding(content.as_bytes());
                    this.seen.borrow_mut().insert(canonical, seen);
                    let lua_str = lua.create_string(&content)?;
                    Ok((mlua::Value::String(lua_str), None))
                }
                Err(e) => Ok((mlua::Value::Nil, Some(e.to_string()))),
            }
        }
        _ => {
            eprintln!(
                "[plugin:security] read_file blocked: '{}' outside project root",
                path
            );
            Ok((
                mlua::Value::Nil,
                Some("Path outside project root".to_string()),
            ))
        }
    }
}

/// Check if a path is a regular file (not a directory).
/// Returns false for directories, non-existent paths, and paths outside project root.
pub fn is_file(_: &mlua::Lua, this: &EditorApi, path: String) -> mlua::Result<bool> {
    let Some(ref project_root) = this.project_root else {
        return Ok(false);
    };
    match resolve_and_validate(&path, project_root)? {
        Some(p) => Ok(p.is_file()),
        None => Ok(false),
    }
}

/// List entries in a single directory (non-recursive).
/// Returns array of { name = "...", is_dir = bool } or nil on failure.
pub fn list_dir(lua: &mlua::Lua, this: &EditorApi, path: String) -> mlua::Result<mlua::Value> {
    let Some(ref project_root) = this.project_root else {
        return Ok(mlua::Value::Nil);
    };
    let resolved = match resolve_and_validate(&path, project_root)? {
        Some(p) => p,
        None => return Ok(mlua::Value::Nil),
    };
    let entries = match std::fs::read_dir(&resolved) {
        Ok(e) => e,
        Err(_) => return Ok(mlua::Value::Nil),
    };

    let result = lua.create_table()?;
    let mut sorted: Vec<_> = entries.filter_map(|e| e.ok()).collect();
    sorted.sort_by_key(|e| e.file_name());

    for (idx, entry) in sorted.into_iter().enumerate() {
        let t = lua.create_table()?;
        t.set(
            "name",
            entry.file_name().to_string_lossy().as_ref().to_owned(),
        )?;
        t.set("is_dir", entry.path().is_dir())?;
        result.set(idx + 1, t)?;
    }
    Ok(mlua::Value::Table(result))
}

/// Recursively scan a directory up to max_depth (default 5, cap 10).
/// Optional third argument: a table of directory names to skip (e.g. {"node_modules", "target"}).
/// Returns array of { name, rel_path, is_dir } or nil on failure.
pub fn scan_dir(
    lua: &mlua::Lua,
    this: &EditorApi,
    (path, max_depth, skip_dirs_table): (String, Option<Truncated<u32>>, Option<mlua::Table>),
) -> mlua::Result<mlua::Value> {
    let Some(ref project_root) = this.project_root else {
        return Ok(mlua::Value::Nil);
    };
    let resolved = match resolve_and_validate(&path, project_root)? {
        Some(p) => p,
        None => return Ok(mlua::Value::Nil),
    };
    if !resolved.is_dir() {
        return Ok(mlua::Value::Nil);
    }

    // Parse optional skip_dirs table: { "node_modules", ".git", ... }
    let skip_dirs: std::collections::HashSet<String> = if let Some(tbl) = skip_dirs_table {
        tbl.sequence_values::<String>()
            .filter_map(|r| r.ok())
            .collect()
    } else {
        std::collections::HashSet::new()
    };

    let depth = max_depth.map_or(5, |Truncated(d)| d).min(10);
    let mut raw = Vec::new();
    scan_dir_recursive(&resolved, &resolved, depth, 1, &mut raw, &skip_dirs);

    let result = lua.create_table()?;
    for (i, entry) in raw.iter().enumerate() {
        let t = lua.create_table()?;
        t.set("name", entry.name.as_str())?;
        t.set("rel_path", entry.rel_path.as_str())?;
        t.set("is_dir", entry.is_dir)?;
        if let Some(has_children) = entry.has_children {
            t.set("has_children", has_children)?;
        }
        result.set(i + 1, t)?;
    }
    Ok(mlua::Value::Table(result))
}

/// Create a new empty file. Fails if the file already exists (no truncation).
/// Returns (true, "") on success, (false, error_msg) on failure.
pub fn create_file(_: &mlua::Lua, this: &EditorApi, path: String) -> mlua::Result<(bool, String)> {
    let Some(ref project_root) = this.project_root else {
        return Ok((false, "No project root".to_string()));
    };
    let resolved = match resolve_for_write(
        &path,
        project_root,
        WriteKind::Create,
        this.home_write_policy(),
    ) {
        Ok(p) => p,
        Err(e) => return Ok((false, e)),
    };
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&resolved)
    {
        Ok(_) => {
            let empty = DiskState::stat(&resolved).holding(b"");
            this.seen.borrow_mut().insert(resolved, empty);
            Ok((true, String::new()))
        }
        Err(e) => Ok((false, e.to_string())),
    }
}

/// Create a directory (and all missing parents).
/// Returns (true, "") on success, (false, error_msg) on failure.
pub fn create_dir(_: &mlua::Lua, this: &EditorApi, path: String) -> mlua::Result<(bool, String)> {
    let Some(ref project_root) = this.project_root else {
        return Ok((false, "No project root".to_string()));
    };
    let resolved = match resolve_for_write(
        &path,
        project_root,
        WriteKind::Create,
        this.home_write_policy(),
    ) {
        Ok(p) => p,
        Err(e) => return Ok((false, e)),
    };
    match std::fs::create_dir_all(&resolved) {
        Ok(_) => Ok((true, String::new())),
        Err(e) => Ok((false, e.to_string())),
    }
}

/// Rename (move) a file or directory. Both paths must be inside project root.
/// Returns (true, "") on success, (false, error_msg) on failure.
pub fn rename(
    _: &mlua::Lua,
    this: &EditorApi,
    (old, new): (String, String),
) -> mlua::Result<(bool, String)> {
    let Some(ref project_root) = this.project_root else {
        return Ok((false, "No project root".to_string()));
    };
    let old_resolved = match resolve_for_write(
        &old,
        project_root,
        WriteKind::Modify,
        this.home_write_policy(),
    ) {
        Ok(p) => p,
        Err(e) => return Ok((false, format!("Source: {}", e))),
    };
    let new_resolved = match resolve_for_write(
        &new,
        project_root,
        WriteKind::Create,
        this.home_write_policy(),
    ) {
        Ok(p) => p,
        Err(e) => return Ok((false, format!("Destination: {}", e))),
    };
    match std::fs::rename(&old_resolved, &new_resolved) {
        Ok(_) => {
            moved(this, &old_resolved, &new_resolved);
            Ok((true, String::new()))
        }
        Err(e) => Ok((false, e.to_string())),
    }
}

/// Remove a file or directory (recursive for directories).
/// Returns (true, "") on success, (false, error_msg) on failure.
pub fn remove(_: &mlua::Lua, this: &EditorApi, path: String) -> mlua::Result<(bool, String)> {
    let Some(ref project_root) = this.project_root else {
        return Ok((false, "No project root".to_string()));
    };
    let resolved = match resolve_for_write(
        &path,
        project_root,
        WriteKind::Modify,
        this.home_write_policy(),
    ) {
        Ok(p) => p,
        Err(e) => return Ok((false, e)),
    };
    let result = if resolved.is_dir() {
        std::fs::remove_dir_all(&resolved)
    } else if resolved.is_file() {
        std::fs::remove_file(&resolved)
    } else {
        return Ok((false, "Path does not exist".to_string()));
    };
    match result {
        Ok(_) => {
            forget_below(this, &resolved);
            Ok((true, String::new()))
        }
        Err(e) => Ok((false, e.to_string())),
    }
}

/// The plugin left nothing at `path`, nor below it when it was a folder: a
/// file found there later is another program's (T0236). What it had seen
/// there.
fn forget_below(this: &EditorApi, path: &Path) -> Vec<(PathBuf, DiskState)> {
    let mut seen = this.seen.borrow_mut();
    let taken: Vec<_> = seen.extract_if(|p, _| p.starts_with(path)).collect();
    let gone = taken.iter().map(|(p, _)| p.clone());
    seen.extend(
        gone.chain([path.to_path_buf()])
            .map(|p| (p, DiskState::NoFile)),
    );
    taken
}

/// The plugin moved `old` to `new`: what it has seen moves along (of a
/// folder's files, only those it had seen), what it had seen at `new` is
/// replaced, and nothing is left at `old` (T0236).
fn moved(this: &EditorApi, old: &Path, new: &Path) {
    if old == new {
        return;
    }
    let taken = forget_below(this, old);
    let mut seen = this.seen.borrow_mut();
    seen.retain(|p, _| !p.starts_with(new));
    for (path, state) in taken {
        let Ok(below) = path.strip_prefix(old) else {
            continue;
        };
        // `join("")` would add a slash to a file's own path.
        let to = if below.as_os_str().is_empty() {
            new.to_path_buf()
        } else {
            new.join(below)
        };
        seen.insert(to, state);
    }
    // One it had not seen: as it is now, just moved.
    seen.entry(new.to_path_buf())
        .or_insert_with(|| DiskState::now(new));
}

/// Write content to a file inside the project root.
/// Creates the file if it doesn't exist, overwrites if it does.
/// Also creates any missing parent directories.
/// A file this hook call has read, written, created, moved or removed is
/// replaced only while it is still as the call left it: nobody can be asked
/// here, so a change by another program is refused (T0236).
/// Returns (true, "") on success, (false, error_msg) on failure.
pub fn write_file(
    _: &mlua::Lua,
    this: &EditorApi,
    (path, content): (String, String),
) -> mlua::Result<(bool, String)> {
    let Some(ref project_root) = this.project_root else {
        return Ok((false, "No project root".to_string()));
    };
    let resolved = match resolve_for_write(
        &path,
        project_root,
        WriteKind::Create,
        this.home_write_policy(),
    ) {
        Ok(p) => p,
        Err(e) => return Ok((false, e)),
    };
    // Create parent directories if they don't exist
    if let Some(parent) = resolved.parent()
        && !parent.exists()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        return Ok((false, e.to_string()));
    }
    let changed = match this.seen.borrow().get(&resolved) {
        Some(seen) => seen.changed(&resolved),
        None => Ok(false),
    };
    match changed {
        Ok(false) => {}
        Ok(true) => {
            let refusal =
                "The file changed on disk since the plugin last saw it: nothing was written";
            return Ok((false, refusal.to_string()));
        }
        Err(e) => return Ok((false, e.to_string())),
    }
    match write_whole(&resolved, content.as_bytes()) {
        Ok(written) => {
            this.seen.borrow_mut().insert(resolved, written);
            Ok((true, String::new()))
        }
        Err(e) => {
            // Its own half-written file, no other program's (T0236).
            if let Some(left) = e.left {
                this.seen.borrow_mut().insert(resolved, left);
            }
            Ok((false, e.error.to_string()))
        }
    }
}

/// Query git status for a directory.
/// Returns a table mapping relative file paths to status codes, or nil on error.
pub fn git_status(lua: &mlua::Lua, this: &EditorApi, path: String) -> mlua::Result<mlua::Value> {
    let validated_path = if let Some(ref project_root) = this.project_root {
        match validate_path(&path, project_root) {
            PathValidation::Valid(canonical) => canonical,
            _ => {
                eprintln!(
                    "[plugin:security] git_status blocked: '{}' outside project root",
                    path
                );
                return Ok(mlua::Value::Nil);
            }
        }
    } else {
        return Ok(mlua::Value::Nil);
    };

    // Cheap precheck: only spawn `git` if `path` is inside a git working tree.
    // Process creation costs ~50-200ms on Windows, so for non-git projects this
    // saves the entire spawn. Walk up parents looking for a `.git` entry (file
    // for worktrees, dir for normal repos).
    let mut probe = Some(validated_path.as_path());
    let in_repo = loop {
        match probe {
            Some(p) if p.join(".git").exists() => break true,
            Some(p) => probe = p.parent(),
            None => break false,
        }
    };
    if !in_repo {
        return Ok(mlua::Value::Table(lua.create_table()?));
    }

    let path_str = validated_path.to_string_lossy();

    let mut cmd = Command::new("git");
    // `--no-optional-locks` skips writing the index lock when only reading state,
    // measurably faster on Windows where lock-file I/O hits Defender.
    cmd.args([
        "-C",
        &path_str,
        "--no-optional-locks",
        "status",
        "--porcelain=v1",
        "-unormal",
    ])
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::null());

    // Suppress the brief console-window flash on Windows GUI processes and
    // shave a few ms off process creation.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = match cmd.output() {
        Ok(o) if o.status.success() => o,
        _ => return Ok(mlua::Value::Nil),
    };

    let stdout = match String::from_utf8(output.stdout) {
        Ok(s) => s,
        Err(_) => return Ok(mlua::Value::Nil),
    };

    let result = lua.create_table()?;
    for line in stdout.lines() {
        if line.len() < 4 {
            continue;
        }
        // Porcelain v1 format: XY <space> <path>
        let status = line[..2].trim().to_string();
        let file_path = &line[3..];
        // Handle renames: "R  old -> new" — use the new path
        let effective_path = if let Some(arrow_pos) = file_path.find(" -> ") {
            &file_path[arrow_pos + 4..]
        } else {
            file_path
        };
        result.set(effective_path.to_string(), status)?;
    }

    Ok(mlua::Value::Table(result))
}

/// Compute an aligned diff between old_text and new_text.
/// Returns: { left_content, right_content, left_highlights, right_highlights }
pub fn diff_text(
    lua: &mlua::Lua,
    _this: &EditorApi,
    (old_text, new_text): (String, String),
) -> mlua::Result<mlua::Value> {
    use super::super::diff::{MAX_DIFF_INPUT_BYTES, compute_aligned_diff, diff_input_too_large};

    // Bound Rust-side work: the plugin controls both strings, and the diff is
    // O(n·m). Refuse oversized input instead of hanging the UI thread (T0008).
    if diff_input_too_large(&old_text, &new_text) {
        return Err(mlua::Error::RuntimeError(format!(
            "diff_text: input too large (max {} bytes per side)",
            MAX_DIFF_INPUT_BYTES
        )));
    }

    let result = compute_aligned_diff(&old_text, &new_text);

    let table = lua.create_table()?;
    table.set("left_content", result.left_content)?;
    table.set("right_content", result.right_content)?;

    // Convert left highlights
    let left_hl_table = lua.create_table()?;
    for (i, hl) in result.left_highlights.iter().enumerate() {
        let hl_table = lua.create_table()?;
        hl_table.set("line", hl.line)?;
        hl_table.set("color", hl.color)?;
        if !hl.spans.is_empty() {
            let spans_table = lua.create_table()?;
            for (j, span) in hl.spans.iter().enumerate() {
                let span_table = lua.create_table()?;
                span_table.set("start", span.start)?;
                span_table.set("end", span.end)?;
                spans_table.set(j + 1, span_table)?;
            }
            hl_table.set("spans", spans_table)?;
        }
        left_hl_table.set(i + 1, hl_table)?;
    }
    table.set("left_highlights", left_hl_table)?;

    // Convert right highlights
    let right_hl_table = lua.create_table()?;
    for (i, hl) in result.right_highlights.iter().enumerate() {
        let hl_table = lua.create_table()?;
        hl_table.set("line", hl.line)?;
        hl_table.set("color", hl.color)?;
        if !hl.spans.is_empty() {
            let spans_table = lua.create_table()?;
            for (j, span) in hl.spans.iter().enumerate() {
                let span_table = lua.create_table()?;
                span_table.set("start", span.start)?;
                span_table.set("end", span.end)?;
                spans_table.set(j + 1, span_table)?;
            }
            hl_table.set("spans", spans_table)?;
        }
        right_hl_table.set(i + 1, hl_table)?;
    }
    table.set("right_highlights", right_hl_table)?;

    Ok(mlua::Value::Table(table))
}
