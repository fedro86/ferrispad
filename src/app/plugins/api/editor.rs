//! Editor query methods exposed to Lua plugins.

use super::EditorApi;
use crate::app::plugins::Truncated;

/// Get full document text.
pub fn get_text(_: &mlua::Lua, this: &EditorApi, _: ()) -> mlua::Result<Option<String>> {
    Ok(this.text.clone())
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

/// Write `.mcp.json` to a project root directory, with the path of this
/// FerrisPad. Also appends `.mcp.json` to `.gitignore` if not already present.
/// An `.mcp.json` that exists stays (the user may have customized it), but one
/// that a FerrisPad at another path left behind is written again.
/// Returns `(true, "", path)` on success, `(false, error_msg, nil)` on failure.
/// `path` is the running program's, for a plugin that writes a command which
/// runs FerrisPad (T0263).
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

    // Read MCP port
    let port = match mcp_port_from(port_file) {
        Some(p) => p,
        None => return Ok((false, "MCP port not available".to_string(), None)),
    };
    // Suppress unused-variable warning — port is reserved for future
    // transport modes (e.g. SSE) but stdio mode doesn't need it.
    let _ = port;

    // Resolve binary path
    let binary = match own_path() {
        Ok(path) => path,
        Err(e) => return Ok((false, e, None)),
    };

    match write_mcp_files(
        &resolved_root,
        project_root,
        &binary,
        this.home_write_policy(),
    ) {
        Ok(()) => Ok((true, String::new(), Some(binary))),
        Err(e) => Ok((false, e, None)),
    }
}

/// The path of the running FerrisPad.
fn own_path() -> Result<String, String> {
    let path =
        std::env::current_exe().map_err(|e| format!("Cannot determine binary path: {}", e))?;
    path.into_os_string()
        .into_string()
        .map_err(|_| "FerrisPad's own path is not UTF-8".to_string())
}

/// Remove `<root>/.mcp.json` when it is, byte for byte, the one
/// `setup_mcp_config` writes for this FerrisPad. Any other file stays.
/// Returns `(true, "")` when removed, `(false, reason)` otherwise.
pub fn remove_mcp_config(
    _: &mlua::Lua,
    this: &EditorApi,
    root: String,
) -> mlua::Result<(bool, String)> {
    let Some(ref project_root) = this.project_root else {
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
/// lists it. Each file is resolved through the sandbox rule itself (T0090),
/// so neither can be written through a symlink that leaves `project_root`.
pub(super) fn write_mcp_files(
    root: &std::path::Path,
    project_root: &std::path::Path,
    binary: &str,
    policy: &crate::app::plugins::security::HomeWritePolicy,
) -> Result<(), String> {
    let in_root = |name: &str| -> Result<std::path::PathBuf, String> {
        let path = root.join(name);
        super::sandbox::resolve_for_write(
            &path.to_string_lossy(),
            project_root,
            super::sandbox::WriteKind::Create,
            policy,
        )
        .map_err(|e| format!("{}: {}", name, e))
    };
    let mcp_path = in_root(".mcp.json")?;

    // Don't overwrite existing .mcp.json (user may have customized it)
    if mcp_path.exists()
        && !std::fs::read_to_string(&mcp_path).is_ok_and(|text| left_by_another_path(&text, binary))
    {
        return Ok(());
    }

    std::fs::write(&mcp_path, mcp_config_text(binary))
        .map_err(|e| format!("Failed to write .mcp.json: {}", e))?;

    // Ensure .mcp.json is in .gitignore
    let gitignore_path = in_root(".gitignore")?;
    let content = std::fs::read_to_string(&gitignore_path).unwrap_or_default();
    if !content.contains(".mcp.json") {
        let prefix = if !content.is_empty() && !content.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        let new_content = format!("{}{}.mcp.json\n", content, prefix);
        std::fs::write(&gitignore_path, &new_content)
            .map_err(|e| format!("Failed to update .gitignore: {}", e))?;
    }
    Ok(())
}
