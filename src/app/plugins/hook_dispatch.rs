//! Hook dispatch — calls plugin hooks and collects results.
//!
//! All functions are free functions that take `&LuaRuntime` and `&[LoadedPlugin]`
//! as parameters instead of requiring `&self` on `PluginManager`.

use super::LoadedPlugin;
use super::api::EditorApi;
use super::hook_result_parser;
use super::hooks::{Diagnostic, DiagnosticLevel, HookResult, PluginHook, StatusMessage};
use super::runtime::LuaRuntime;

/// Call a hook on a specific plugin by name.
/// Returns None if the plugin is not found or not enabled.
pub(super) fn call_hook_on_plugin(
    runtime: &LuaRuntime,
    plugins: &[LoadedPlugin],
    plugin_name: &str,
    hook: PluginHook,
) -> Option<HookResult> {
    let plugin = plugins.iter().find(|p| p.name == plugin_name)?;

    if !plugin.enabled {
        return None;
    }

    let mut result = HookResult::default();

    match call_plugin_hook(runtime, plugin, &hook) {
        Ok(hook_output) => {
            result = hook_output;
        }
        Err(e) => {
            eprintln!("[plugins] {} hook error: {}", plugin.name, e);
            result.status_message = Some(StatusMessage {
                level: crate::ui::toast::ToastLevel::Error,
                text: format!("Plugin '{}' failed", plugin.name),
            });
            let error_msg = e.to_string();
            let clean_msg = error_msg
                .lines()
                .next()
                .unwrap_or(&error_msg)
                .trim_start_matches("runtime error: ")
                .to_string();

            result.diagnostics.push(Diagnostic {
                line: 1,
                column: None,
                message: clean_msg,
                level: DiagnosticLevel::Error,
                source: plugin.name.clone(),
                fix_message: None,
                url: None,
            });
        }
    }

    Some(result)
}

/// Call a hook on all enabled plugins, in the order of their folders' names.
/// At a save each gets the text as the one before it left it (T0271).
pub(super) fn call_hook(
    runtime: &LuaRuntime,
    plugins: &[LoadedPlugin],
    mut hook: PluginHook,
) -> HookResult {
    let mut result = HookResult::default();
    let mut text_returned = false;

    for plugin in plugins {
        if !plugin.enabled {
            continue;
        }

        match call_plugin_hook(runtime, plugin, &hook) {
            Ok(hook_output) => {
                if let Some(modified) = hook_output.modified_content {
                    if let PluginHook::OnDocumentSave { content, .. } = &mut hook {
                        *content = modified;
                        text_returned = true;
                    } else {
                        result.modified_content = Some(modified);
                    }
                }
                // Collect diagnostics from all plugins
                result.diagnostics.extend(hook_output.diagnostics);
                // Collect line annotations from all plugins
                result.line_annotations.extend(hook_output.line_annotations);
                // Propagate lint flag: true if ANY plugin produced results
                result.had_lint_results |= hook_output.had_lint_results;
                // Use the last plugin's status message (or first non-None)
                if hook_output.status_message.is_some() {
                    result.status_message = hook_output.status_message;
                }
                // Propagate widget requests (last plugin wins)
                if hook_output.split_view.is_some() {
                    result.split_view = hook_output.split_view;
                    result.view_file = hook_output.view_file;
                    result.source_plugin = Some(plugin.name.clone());
                }
                if hook_output.tree_view.is_some() {
                    result.tree_view = hook_output.tree_view;
                    result.source_plugin = Some(plugin.name.clone());
                }
                if hook_output.open_file.is_some() {
                    result.open_file = hook_output.open_file;
                }
                if hook_output.clipboard_text.is_some() {
                    result.clipboard_text = hook_output.clipboard_text;
                }
                if hook_output.goto_line.is_some() {
                    result.goto_line = hook_output.goto_line;
                }
            }
            Err(e) => {
                eprintln!("[plugins] {} hook error: {}", plugin.name, e);
                // Short toast notification
                result.status_message = Some(StatusMessage {
                    level: crate::ui::toast::ToastLevel::Error,
                    text: format!("Plugin '{}' failed", plugin.name),
                });
                // Extract just the error message, not the stack trace
                let error_msg = e.to_string();
                let clean_msg = error_msg
                    .lines()
                    .next()
                    .unwrap_or(&error_msg)
                    .trim_start_matches("runtime error: ")
                    .to_string();

                // Check if this is a permission error - add clickable action to open plugin folder
                let (fix_message, url) =
                    if clean_msg.contains("No permissions") || clean_msg.contains("not approved") {
                        // Create file:// URL to the plugin directory
                        // On Windows paths are C:\..., need file:///C:/...
                        let plugin_url = {
                            let p = plugin.path.to_string_lossy();
                            let slash_path = p.replace('\\', "/");
                            if slash_path.starts_with('/') {
                                format!("file://{}", slash_path)
                            } else {
                                format!("file:///{}", slash_path)
                            }
                        };
                        (
                            Some("Double-click to open plugin folder".to_string()),
                            Some(plugin_url),
                        )
                    } else {
                        (None, None)
                    };

                // Error in diagnostic panel
                result.diagnostics.push(Diagnostic {
                    line: 1,
                    column: None,
                    message: clean_msg,
                    level: DiagnosticLevel::Error,
                    source: plugin.name.clone(),
                    fix_message,
                    url,
                });
            }
        }
    }

    if text_returned && let PluginHook::OnDocumentSave { content, .. } = hook {
        result.modified_content = Some(content);
    }

    // Sort diagnostics by severity (errors first)
    result.diagnostics.sort_by_key(|a| a.level);

    // Sort line annotations by line number
    result.line_annotations.sort_by_key(|a| a.line);

    result
}

/// Call a specific hook on a single plugin
fn call_plugin_hook(
    runtime: &LuaRuntime,
    plugin: &LoadedPlugin,
    hook: &PluginHook,
) -> Result<HookResult, mlua::Error> {
    let hook_name = hook.lua_name();
    let mut result = HookResult::default();

    // Create the API object for this hook with plugin context for permissions
    let mut api = create_api_for_hook(hook, plugin);
    api.moves = runtime.moves.clone();

    // Call the hook with appropriate arguments
    let value = match hook {
        PluginHook::Init { .. } | PluginHook::Shutdown { .. } => {
            runtime.call_hook(&plugin.table, hook_name, api)?
        }

        PluginHook::OnDocumentOpen { path, .. } => {
            let value = runtime.call_hook(&plugin.table, hook_name, (api, path.clone()))?;
            if let mlua::Value::Table(return_table) = value {
                hook_result_parser::parse_lint_result(&return_table, &plugin.name, &mut result);
            }
            return Ok(result);
        }

        PluginHook::OnDocumentSave { path, content } => {
            let value = runtime.call_hook(
                &plugin.table,
                hook_name,
                (api, path.clone(), content.clone()),
            )?;

            // If the hook returns a string, use it as modified content
            if let mlua::Value::String(s) = value {
                result.modified_content = Some(s.to_str()?.to_string());
            }
            return Ok(result);
        }

        PluginHook::OnDocumentClose { path } => {
            runtime.call_hook(&plugin.table, hook_name, (api, path.clone()))?
        }

        PluginHook::OnTextChanged {
            position,
            inserted_len,
            deleted_len,
        } => runtime.call_hook(
            &plugin.table,
            hook_name,
            (api, *position, *inserted_len, *deleted_len),
        )?,

        PluginHook::OnThemeChanged { is_dark } => {
            runtime.call_hook(&plugin.table, hook_name, (api, *is_dark))?
        }

        PluginHook::OnDocumentLint { path, content } => {
            let value = runtime.call_hook(
                &plugin.table,
                hook_name,
                (api, path.clone(), content.clone()),
            )?;

            // Parse diagnostics and highlights from the returned table.
            // Only mark had_lint_results if the table contains actual lint data
            // (diagnostics or highlights), not just widget requests like tree_view.
            if let mlua::Value::Table(return_table) = value {
                let has_lint_data = return_table.contains_key("diagnostics").unwrap_or(false)
                    || return_table.raw_len() > 0; // old format: array of diagnostics
                if has_lint_data {
                    result.had_lint_results = true;
                }
                hook_result_parser::parse_lint_result(&return_table, &plugin.name, &mut result);
            }
            return Ok(result);
        }

        PluginHook::OnHighlightRequest { path, content } => {
            let value = runtime.call_hook(
                &plugin.table,
                hook_name,
                (api, path.clone(), content.clone()),
            )?;

            // Parse highlights from the returned table
            if let mlua::Value::Table(return_table) = value {
                let has_lint_data = return_table.contains_key("diagnostics").unwrap_or(false)
                    || return_table.raw_len() > 0;
                if has_lint_data {
                    result.had_lint_results = true;
                }
                hook_result_parser::parse_lint_result(&return_table, &plugin.name, &mut result);
            }
            return Ok(result);
        }

        PluginHook::OnMenuAction {
            action,
            path,
            content,
            open: _,
        } => {
            let value = runtime.call_hook(
                &plugin.table,
                hook_name,
                (api, action.clone(), path.clone(), content.clone()),
            )?;

            // Parse result similar to lint hooks (diagnostics, highlights, modified_content, status_message)
            if let mlua::Value::Table(return_table) = value {
                // Check for modified_content
                if let Ok(mlua::Value::String(s)) =
                    return_table.get::<mlua::Value>("modified_content")
                {
                    result.modified_content = Some(s.to_str()?.to_string());
                }
                let has_lint_data = return_table.contains_key("diagnostics").unwrap_or(false)
                    || return_table.raw_len() > 0;
                if has_lint_data {
                    result.had_lint_results = true;
                }
                hook_result_parser::parse_lint_result(&return_table, &plugin.name, &mut result);
            }
            return Ok(result);
        }

        PluginHook::OnWidgetAction {
            widget_type,
            action,
            session_id,
            data,
            path: _,
        } => {
            // Convert WidgetActionData to a Lua table
            let lua = runtime.lua();
            let data_table = lua.create_table()?;
            if let Some(ref content) = data.right_content {
                data_table.set("right_content", content.as_str())?;
            }
            if let Some(ref path) = data.node_path {
                let path_table = lua.create_table()?;
                for (i, segment) in path.iter().enumerate() {
                    path_table.set(i + 1, segment.as_str())?;
                }
                data_table.set("node_path", path_table)?;
            }
            if let Some(ref text) = data.input_text {
                data_table.set("input_text", text.as_str())?;
            }
            if let Some(ref target) = data.target_path {
                let target_table = lua.create_table()?;
                for (i, segment) in target.iter().enumerate() {
                    target_table.set(i + 1, segment.as_str())?;
                }
                data_table.set("target_path", target_table)?;
            }

            let value = runtime.call_hook(
                &plugin.table,
                hook_name,
                (
                    api,
                    widget_type.clone(),
                    action.clone(),
                    *session_id,
                    data_table,
                ),
            )?;

            // Parse result similar to menu action hooks
            if let mlua::Value::Table(return_table) = value {
                if let Ok(mlua::Value::String(s)) =
                    return_table.get::<mlua::Value>("modified_content")
                {
                    result.modified_content = Some(s.to_str()?.to_string());
                }
                hook_result_parser::parse_lint_result(&return_table, &plugin.name, &mut result);
            }
            return Ok(result);
        }
    };

    // Most hooks don't return anything useful
    let _ = value;
    Ok(result)
}

/// The text of the file at `path` as the editor shows it, for a hook that
/// was given no content: no byte order mark (T0206), NUL bytes shown as
/// their placeholder (T0205).
fn disk_text(path: Option<&str>) -> Option<String> {
    let raw = std::fs::read_to_string(path?).ok()?;
    Some(crate::app::domain::document::FileText::from_file(raw).text)
}

/// Create an EditorApi instance for a specific hook with plugin context
fn create_api_for_hook(hook: &PluginHook, plugin: &LoadedPlugin) -> EditorApi {
    let mut api = match hook {
        PluginHook::Init { project_root } | PluginHook::Shutdown { project_root } => {
            EditorApi::with_project_root(project_root.clone())
        }

        PluginHook::OnDocumentOpen { path, content } => {
            // Use passed content (avoids disk re-read for large files).
            // Fall back to disk read for callers that don't provide content.
            let text = content.clone().or_else(|| disk_text(path.as_deref()));
            match text {
                Some(t) => EditorApi::with_path_and_content(path.clone(), t),
                None => EditorApi::with_path(path.clone()),
            }
        }

        PluginHook::OnDocumentSave { path, content } => {
            EditorApi::with_content(path.clone(), content.clone())
        }

        PluginHook::OnDocumentClose { path } => EditorApi::with_path(path.clone()),

        PluginHook::OnTextChanged {
            position,
            inserted_len,
            deleted_len,
        } => EditorApi::for_text_change(*position, *inserted_len, *deleted_len, None),

        PluginHook::OnThemeChanged { .. } => EditorApi::default(),

        PluginHook::OnDocumentLint { path, content } => {
            EditorApi::with_content(path.clone(), content.clone())
        }

        PluginHook::OnHighlightRequest { path, content } => {
            EditorApi::with_path_and_content(path.clone(), content.clone())
        }

        PluginHook::OnMenuAction {
            path,
            content,
            open,
            ..
        } => {
            let mut api = EditorApi::with_path_and_content(path.clone(), content.clone());
            api.open = open.clone();
            api
        }

        PluginHook::OnWidgetAction {
            widget_type,
            path,
            data,
            ..
        } => {
            // Prefer buffer content (avoids stale reads for unsaved files),
            // fall back to reading from disk. Not for a split view: it has the
            // text at Accept, and needs none when it closes (T0274).
            let content = data.content.clone().or_else(|| {
                let on_disk = path.as_deref().filter(|_| widget_type != "split_view");
                disk_text(on_disk)
            });
            match content {
                Some(text) => EditorApi::with_path_and_content(path.clone(), text),
                None => EditorApi::with_path(path.clone()),
            }
        }
    };

    // Add plugin context for permission checking
    api.plugin_name = Some(plugin.name.clone());
    api.allowed_commands = plugin.approved_commands.clone();

    // Add plugin-specific configuration
    api.config = plugin.config_params.clone();

    api
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T0206: a hook given no content reads the file the way the editor
    /// shows it, without the byte order mark.
    #[test]
    fn hook_reads_a_bom_file_without_the_bom() {
        let dir = tempfile::tempdir().expect("scratch dir");
        let file = dir.path().join("bom.txt");
        std::fs::write(&file, b"\xEF\xBB\xBFPort: 64839\r\n").expect("fixture");
        assert_eq!(
            disk_text(Some(&file.to_string_lossy())).as_deref(),
            Some("Port: 64839\r\n"),
            "a hook read the BOM as text"
        );
        assert_eq!(disk_text(None), None);
    }
}
