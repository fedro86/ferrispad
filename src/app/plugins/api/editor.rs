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

/// Write `.mcp.json` to a project root directory.
/// Resolves the binary path and MCP port internally — never exposes them to Lua.
/// Also appends `.mcp.json` to `.gitignore` if not already present.
/// Skips if `.mcp.json` already exists (don't overwrite user customizations).
/// Returns `(true, "")` on success, `(false, error_msg)` on failure.
pub fn setup_mcp_config(
    _: &mlua::Lua,
    this: &EditorApi,
    root: String,
) -> mlua::Result<(bool, String)> {
    setup_mcp_config_with(this, root, crate::app::mcp::port_file_path())
}

/// [`setup_mcp_config`] with the port file at `port_file`.
pub(super) fn setup_mcp_config_with(
    this: &EditorApi,
    root: String,
    port_file: Option<std::path::PathBuf>,
) -> mlua::Result<(bool, String)> {
    let Some(ref project_root) = this.project_root else {
        return Ok((false, "No project root".to_string()));
    };

    // Validate root path is inside the sandbox
    let resolved_root = match super::sandbox::resolve_and_validate(&root, project_root)? {
        Some(p) => p,
        None => return Ok((false, "Path outside project root".to_string())),
    };

    // Read MCP port
    let port = match mcp_port_from(port_file) {
        Some(p) => p,
        None => return Ok((false, "MCP port not available".to_string())),
    };
    // Suppress unused-variable warning — port is reserved for future
    // transport modes (e.g. SSE) but stdio mode doesn't need it.
    let _ = port;

    // Resolve binary path
    let Some(binary) = crate::app::services::updater::program_path() else {
        return Ok((false, "Cannot determine binary path".to_string()));
    };
    let binary = binary.to_string_lossy();

    match write_mcp_files(
        &resolved_root,
        project_root,
        &binary,
        this.home_write_policy(),
    ) {
        Ok(()) => Ok((true, String::new())),
        Err(e) => Ok((false, e)),
    }
}

/// Write `<root>/.mcp.json` (unless it exists) and make sure `.gitignore`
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
    if mcp_path.exists() {
        return Ok(());
    }

    // Escape backslashes and quotes for JSON string value
    let escaped = binary.replace('\\', "\\\\").replace('"', "\\\"");
    let config = format!(
        "{{\n  \"mcpServers\": {{\n    \"ferrispad\": {{\n      \"type\": \"stdio\",\n      \"command\": \"{}\",\n      \"args\": [\"--mcp-server\"]\n    }}\n  }}\n}}",
        escaped
    );

    std::fs::write(&mcp_path, &config).map_err(|e| format!("Failed to write .mcp.json: {}", e))?;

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
