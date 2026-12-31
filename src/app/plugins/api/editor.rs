//! Editor query methods exposed to Lua plugins.

use super::EditorApi;
use crate::app::plugins::Truncated;

/// Get full document text.
pub fn get_text(_: &mlua::Lua, this: &EditorApi, _: ()) -> mlua::Result<Option<String>> {
    Ok(this.text.clone())
}

/// `api:part_of(text)` (T0262): the open tab's own text in `text`, a text of
/// the whole file, and the part's name (`tail`, `lines 2-10`).
///
/// - The tab holds the whole file: `text`, nil.
/// - It holds a part: its text in `text`, or nil when that cannot be told;
///   then the name.
///
/// To put a text in the tab, return the whole file's as `modified_content`:
/// FerrisPad finds the part in it the same way.
pub fn part_of(
    _: &mlua::Lua,
    this: &EditorApi,
    text: String,
) -> mlua::Result<(Option<String>, Option<String>)> {
    let open = this.open.as_ref().ok_or_else(|| {
        mlua::Error::RuntimeError("part_of: only in on_menu_action, with a tab open".to_string())
    })?;
    Ok((open.of(text), open.part_label()))
}

/// Get current file path.
pub fn get_file_path(_: &mlua::Lua, this: &EditorApi, _: ()) -> mlua::Result<Option<String>> {
    Ok(this.file_path.clone())
}

/// Get detected language.
pub fn get_language(_: &mlua::Lua, this: &EditorApi, _: ()) -> mlua::Result<Option<String>> {
    Ok(this.language.clone())
}

/// Check if document has unsaved changes.
pub fn is_dirty(_: &mlua::Lua, this: &EditorApi, _: ()) -> mlua::Result<bool> {
    Ok(this.is_dirty)
}

/// Get cursor position.
pub fn get_cursor_position(_: &mlua::Lua, this: &EditorApi, _: ()) -> mlua::Result<i32> {
    Ok(this.cursor_position)
}

/// Get selected text.
pub fn get_selection(_: &mlua::Lua, this: &EditorApi, _: ()) -> mlua::Result<Option<String>> {
    Ok(this.selection.clone())
}

/// Get a specific line by number (1-indexed).
/// Returns nil if line doesn't exist.
/// A number with a fraction is truncated toward zero ([`Truncated`]).
pub fn get_line(
    _: &mlua::Lua,
    this: &EditorApi,
    Truncated(line_num): Truncated<i32>,
) -> mlua::Result<Option<String>> {
    if line_num < 1 {
        return Ok(None);
    }
    let Some(ref text) = this.text else {
        return Ok(None);
    };
    let line = text.lines().nth((line_num - 1) as usize);
    Ok(line.map(|s| s.to_string()))
}

/// Get the file extension (without the dot).
/// Returns nil for files without extension or untitled documents.
pub fn get_file_extension(_: &mlua::Lua, this: &EditorApi, _: ()) -> mlua::Result<Option<String>> {
    let Some(ref path) = this.file_path else {
        return Ok(None);
    };
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_string());
    Ok(ext)
}

/// Log a message to stderr (for debugging).
pub fn log(_: &mlua::Lua, _this: &EditorApi, msg: String) -> mlua::Result<()> {
    eprintln!("[plugin] {}", msg);
    Ok(())
}

/// Get the directory containing the current file.
/// Returns nil for untitled documents.
pub fn get_file_dir(_: &mlua::Lua, this: &EditorApi, _: ()) -> mlua::Result<Option<String>> {
    let Some(ref path) = this.file_path else {
        return Ok(None);
    };
    let dir = std::path::Path::new(path)
        .parent()
        .and_then(|p| p.to_str())
        .map(|s| s.to_string());
    Ok(dir)
}

/// Get the project root directory.
/// Returns nil for untitled documents or if no project markers found.
pub fn get_project_root(_: &mlua::Lua, this: &EditorApi, _: ()) -> mlua::Result<Option<String>> {
    Ok(this
        .project_root
        .as_ref()
        .and_then(|p| p.to_str())
        .map(|s| s.to_string()))
}

/// Get a plugin configuration value as string.
/// Returns nil if key not set.
pub fn get_config(_: &mlua::Lua, this: &EditorApi, key: String) -> mlua::Result<Option<String>> {
    Ok(this.config.get(&key).cloned())
}

/// Get a plugin configuration value as number.
/// Returns nil if key not set or not a valid number.
pub fn get_config_number(
    _: &mlua::Lua,
    this: &EditorApi,
    key: String,
) -> mlua::Result<Option<f64>> {
    Ok(this.config.get(&key).and_then(|v| v.parse::<f64>().ok()))
}

/// Get a plugin configuration value as boolean.
/// Returns false if key not set.
pub fn get_config_bool(_: &mlua::Lua, this: &EditorApi, key: String) -> mlua::Result<bool> {
    Ok(this
        .config
        .get(&key)
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false))
}

/// Get the MCP server port (read from ~/.config/ferrispad/mcp-port).
/// Returns nil if the port file doesn't exist or is invalid. Only the port:
/// the file's connection token is never handed to Lua.
pub fn get_mcp_port(_: &mlua::Lua, _this: &EditorApi, _: ()) -> mlua::Result<Option<u16>> {
    Ok(mcp_port_from(crate::app::mcp::port_file_path()))
}

/// The port in the port file at `port_file`, if any.
pub(super) fn mcp_port_from(port_file: Option<std::path::PathBuf>) -> Option<u16> {
    port_file.and_then(|p| crate::app::mcp::read_port_at(&p))
}

/// What `setup_mcp_config` answers: whether it went well, the error or "",
/// and the path of this FerrisPad.
type McpSetup = (bool, String, Option<String>);

thread_local! {
    /// The projects `setup_mcp_config` ran in since the start: at exit the
    /// plugin has one project root at most, and `remove_mcp_config` still
    /// reaches the others.
    static SET_UP: std::cell::RefCell<std::collections::BTreeSet<String>> =
        const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
}

/// Write `.mcp.json` to a project root directory, with the path of this
/// FerrisPad, and keep it and `.claude/settings.local.json` out of git.
/// An `.mcp.json` that exists stays (the user may have customized it), but one
/// that a FerrisPad at another path left behind is written again.
/// Without FerrisPad's server only `.gitignore` is written.
/// Returns `(true, "", path)`, or `(false, reasons, path)` when a file could
/// not be written. `path` is the running program's, for a plugin that writes
/// a command which runs FerrisPad (T0263); nil when it is not known, or the
/// folder is not the project's.
pub fn setup_mcp_config(_: &mlua::Lua, this: &EditorApi, root: String) -> mlua::Result<McpSetup> {
    setup_mcp_config_with(this, root, crate::app::mcp::port_file_path())
}

/// [`setup_mcp_config`] with the port file at `port_file`.
pub(super) fn setup_mcp_config_with(
    this: &EditorApi,
    root: String,
    port_file: Option<std::path::PathBuf>,
) -> mlua::Result<McpSetup> {
    let Some(ref project_root) = this.project_root else {
        return Ok((false, "No project root".to_string(), None));
    };

    // Validate root path is inside the sandbox
    let resolved_root = match super::sandbox::resolve_and_validate(&root, project_root)? {
        Some(p) => p,
        None => return Ok((false, "Path outside project root".to_string(), None)),
    };

    let binary = match own_path() {
        Ok(path) => path,
        Err(e) => return Ok((false, e, None)),
    };

    // The stdio bridge finds the port by itself: here it only says that
    // FerrisPad's server runs.
    if mcp_port_from(port_file).is_none() {
        // The plugin writes its settings all the same.
        let mut why = "MCP port not available".to_string();
        let policy = this.home_write_policy();
        if let Err(e) = ignore_plugin_files(&resolved_root, project_root, false, policy) {
            why = format!("{why}; .gitignore not written: {e}");
        }
        return Ok((false, why, Some(binary)));
    }
    SET_UP.with_borrow_mut(|roots| roots.insert(root));

    match write_mcp_files(
        &resolved_root,
        project_root,
        &binary,
        this.home_write_policy(),
    ) {
        Ok(()) => Ok((true, String::new(), Some(binary))),
        Err(e) => Ok((false, e, Some(binary))),
    }
}

/// The path of the running FerrisPad.
fn own_path() -> Result<String, String> {
    crate::app::services::updater::program_path()
        .ok_or("Cannot determine binary path")?
        .to_str()
        .map(str::to_string)
        .ok_or_else(|| "FerrisPad's own path is not UTF-8".to_string())
}

/// Remove `<root>/.mcp.json` when it is, byte for byte, the one
/// `setup_mcp_config` writes for this FerrisPad. Any other file stays.
/// Works in the plugin's project, and in every one set up since the start.
/// Returns `(true, "")` when removed, `(false, reason)` otherwise.
pub fn remove_mcp_config(
    _: &mlua::Lua,
    this: &EditorApi,
    root: String,
) -> mlua::Result<(bool, String)> {
    let set_up = SET_UP.with_borrow(|roots| roots.contains(&root));
    let own_root = set_up.then(|| std::path::PathBuf::from(&root));
    let Some(project_root) = own_root.as_ref().or(this.project_root.as_ref()) else {
        return Ok((false, "No project root".to_string()));
    };
    let binary = match own_path() {
        Ok(path) => path,
        Err(e) => return Ok((false, e)),
    };
    let path = match super::sandbox::resolve_for_write(
        &std::path::Path::new(&root)
            .join(".mcp.json")
            .to_string_lossy(),
        project_root,
        super::sandbox::WriteKind::Create,
        this.home_write_policy(),
    ) {
        Ok(path) => path,
        Err(e) => return Ok((false, e)),
    };
    if std::fs::read_to_string(&path).ok() != Some(mcp_config_text(&binary)) {
        return Ok((false, "Not FerrisPad's own .mcp.json".to_string()));
    }
    Ok(match std::fs::remove_file(&path) {
        Ok(()) => (true, String::new()),
        Err(e) => (false, e.to_string()),
    })
}

/// The `.mcp.json` of the FerrisPad at `binary`.
pub(super) fn mcp_config_text(binary: &str) -> String {
    // Escape backslashes and quotes for JSON string value
    let escaped = binary.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "{{\n  \"mcpServers\": {{\n    \"ferrispad\": {{\n      \"type\": \"stdio\",\n      \"command\": \"{}\",\n      \"args\": [\"--mcp-server\"]\n    }}\n  }}\n}}",
        escaped
    )
}

/// Whether `text` is the `.mcp.json` that a program named as `binary`, at
/// another path, wrote: a FerrisPad that crashed, or has moved since.
fn left_by_another_path(text: &str, binary: &str) -> bool {
    let Ok(config) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    let Some(command) = config["mcpServers"]["ferrispad"]["command"].as_str() else {
        return false;
    };
    let (old, own) = (std::path::Path::new(command), std::path::Path::new(binary));
    command != binary
        && old.is_absolute()
        && old.file_name() == own.file_name()
        && text == mcp_config_text(command)
}

/// Write `<root>/.mcp.json` (unless the user has one) and make sure `.gitignore`
/// lists it, if it is FerrisPad's, and the settings the plugin writes. Each
/// file is resolved through the sandbox rule itself (T0090), so neither can be
/// written through a symlink that leaves `project_root`. One that fails does
/// not stop the other.
pub(super) fn write_mcp_files(
    root: &std::path::Path,
    project_root: &std::path::Path,
    binary: &str,
    policy: &crate::app::plugins::security::HomeWritePolicy,
) -> Result<(), String> {
    let mcp = in_root(root, ".mcp.json", project_root, policy).and_then(|path| {
        let own = mcp_config_text(binary);
        // Don't overwrite existing .mcp.json (user may have customized it)
        if path.exists() {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            if !left_by_another_path(&text, binary) {
                return Ok(text == own);
            }
        }
        std::fs::write(&path, own).map_err(|e| e.to_string())?;
        Ok(true)
    });
    let ignored = ignore_plugin_files(root, project_root, mcp == Ok(true), policy);

    let failed = [(".mcp.json", mcp.err()), (".gitignore", ignored.err())];
    let why: Vec<String> = failed
        .into_iter()
        .filter_map(|(name, e)| Some(format!("{name} not written: {}", e?)))
        .collect();
    if why.is_empty() {
        Ok(())
    } else {
        Err(why.join("; "))
    }
}

/// `<root>/<name>`, when the sandbox rule lets a plugin write it.
fn in_root(
    root: &std::path::Path,
    name: &str,
    project_root: &std::path::Path,
    policy: &crate::app::plugins::security::HomeWritePolicy,
) -> Result<std::path::PathBuf, String> {
    super::sandbox::resolve_for_write(
        &root.join(name).to_string_lossy(),
        project_root,
        super::sandbox::WriteKind::Create,
        policy,
    )
}

/// Make sure `<root>/.gitignore` lists the settings the plugin writes, and
/// `.mcp.json` when it is FerrisPad's (`own_mcp`).
fn ignore_plugin_files(
    root: &std::path::Path,
    project_root: &std::path::Path,
    own_mcp: bool,
    policy: &crate::app::plugins::security::HomeWritePolicy,
) -> Result<(), String> {
    let settings = ".claude/settings.local.json";
    let names: &[&str] = if own_mcp {
        &[".mcp.json", settings]
    } else {
        &[settings]
    };
    in_root(root, ".gitignore", project_root, policy).and_then(|path| ignore_in_git(&path, names))
}

/// Add the `names` that the `.gitignore` at `path` does not have yet. A file
/// that cannot be read, or is not UTF-8, stays as it is.
fn ignore_in_git(path: &std::path::Path, names: &[&str]) -> Result<(), String> {
    let mut text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let missing: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| !text.lines().any(|line| is_line_for(line, name)))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for name in missing {
        text.push_str(name);
        text.push('\n');
    }
    std::fs::write(path, text).map_err(|e| e.to_string())
}

/// Whether a line of a `.gitignore` is about `name`, also to keep it in git
/// (`!name`), or ignores the folder it is in.
fn is_line_for(line: &str, name: &str) -> bool {
    let line = line.trim();
    let bare = |line: &str| {
        let line = line.strip_prefix("**").unwrap_or(line);
        line.strip_prefix('/').unwrap_or(line).to_string()
    };
    let folder = name.split_once('/').map(|(folder, _)| folder);
    bare(line.strip_prefix('!').unwrap_or(line)) == name
        || folder == Some(bare(line).trim_end_matches(['/', '*']))
}
