//! Plugin discovery and loading.
//!
//! Plugins are discovered from ~/.config/ferrispad/plugins/
//! Each plugin is a directory containing an init.lua file.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::app::plugins::security::{MAX_COMMAND_CHARS, MAX_REQUESTED_COMMANDS};

/// Permissions requested by a plugin in its manifest.
/// These must be approved by the user before the plugin can use them.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginPermissions {
    /// Commands this plugin wants to execute via `api:run_command()`
    #[serde(default)]
    pub execute: Vec<String>,
}

/// A custom menu item registered by a plugin in its manifest.
/// Plugins declare these in `[[menu_items]]` arrays in plugin.toml.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginMenuItem {
    /// Display label in menu (e.g., "Run Lint")
    pub label: String,

    /// Action name passed to `on_menu_action` hook
    pub action: String,

    /// Optional keyboard shortcut (e.g., "Ctrl+Shift+P")
    /// Plugin authors can use either "shortcut" or "default_shortcut" in plugin.toml.
    #[serde(default, alias = "default_shortcut")]
    pub shortcut: Option<String>,
}

/// Definition of a configurable parameter for a plugin.
/// Plugins declare these in `[[config.params]]` arrays in plugin.toml.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConfigParamDef {
    /// Parameter key used in Lua (e.g., "max_line_length")
    pub key: String,

    /// Human-readable label for the UI
    pub label: String,

    /// Parameter type: "string", "number", "boolean", or "choice"
    /// - "choice": single selection from options list (dropdown)
    #[serde(rename = "type", default = "default_param_type")]
    pub param_type: String,

    /// Default value as string
    #[serde(default)]
    pub default: String,

    /// Placeholder text for input fields
    #[serde(default)]
    pub placeholder: Option<String>,

    /// Available options for "choice" type parameters
    /// Each option can be "value" or "value|Display Label"
    #[serde(default)]
    pub options: Vec<String>,

    /// Validation rule for the parameter value
    /// - "cli_args": Validates as safe CLI arguments (blocks shell metacharacters)
    /// - "regex:PATTERN": Validates against a regex pattern
    #[serde(default)]
    pub validate: Option<String>,
}

fn default_param_type() -> String {
    "string".to_string()
}

/// Plugin configuration schema from manifest.
/// Defines what parameters the plugin accepts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginConfigDef {
    /// Configurable parameters
    #[serde(default)]
    pub params: Vec<ConfigParamDef>,
}

/// Metadata extracted from a plugin's init.lua or plugin.toml
#[derive(Debug, Clone, Default)]
pub struct PluginMetadata {
    pub name: String,
    pub version: String,
    pub description: String,
    pub permissions: PluginPermissions,
    /// Custom menu items registered by this plugin
    pub menu_items: Vec<PluginMenuItem>,
    /// Configuration schema for this plugin
    pub config: PluginConfigDef,
}

/// Get the plugin directory path.
/// Returns ~/.config/ferrispad/plugins/ (or platform equivalent)
pub fn get_plugin_dir() -> PathBuf {
    let mut path = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    path.push("ferrispad");
    path.push("plugins");
    path
}

/// Discover all plugin directories.
/// Returns paths to directories that contain an init.lua file.
pub fn discover_plugins(dir: &std::path::Path) -> Vec<PathBuf> {
    if !dir.exists() || !dir.is_dir() {
        return Vec::new();
    }

    let mut plugins = Vec::new();

    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let init_lua = path.join("init.lua");
                if init_lua.exists() && init_lua.is_file() {
                    plugins.push(path);
                }
            }
        }
    }

    // Sort by name for consistent ordering
    plugins.sort();
    plugins
}

/// Load plugin.toml metadata if it exists.
/// Falls back to default values if file doesn't exist or can't be parsed.
pub fn load_plugin_toml(plugin_dir: &std::path::Path) -> Option<PluginMetadata> {
    let toml_path = plugin_dir.join("plugin.toml");
    if !toml_path.exists() {
        return None;
    }
    let content = std::fs::read_to_string(&toml_path).ok()?;
    parse_plugin_toml_content(&content)
}

/// Parse plugin.toml content from a string.
/// Same parsing as `load_plugin_toml()` but takes content directly.
pub fn parse_plugin_toml_content(content: &str) -> Option<PluginMetadata> {
    let parsed: toml::Value = toml::from_str(content).ok()?;

    let name = parsed
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let version = parsed
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("0.0.0")
        .to_string();

    let description = parsed
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    // Parse [permissions] section
    let permissions = if let Some(perms) = parsed.get("permissions") {
        let execute = perms
            .get("execute")
            .and_then(|v| v.as_array())
            .map(|arr| {
                let mut commands: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .filter(|cmd| {
                        let plain = crate::app::plugins::security::is_plain_command_text(cmd);
                        if !plain {
                            eprintln!(
                                "[plugins] Ignoring requested command {:?}: empty, or it has spaces, control or invisible characters",
                                cmd
                            );
                        }
                        let short = cmd.chars().count() <= MAX_COMMAND_CHARS;
                        if plain && !short {
                            eprintln!(
                                "[plugins] Ignoring a requested command of {} characters (at most {})",
                                cmd.chars().count(),
                                MAX_COMMAND_CHARS
                            );
                        }
                        plain && short
                    })
                    .map(String::from)
                    .collect();
                // The approval prompt lists every command: bound its height.
                if commands.len() > MAX_REQUESTED_COMMANDS {
                    eprintln!(
                        "[plugins] Ignoring {} requested commands past the first {}",
                        commands.len() - MAX_REQUESTED_COMMANDS,
                        MAX_REQUESTED_COMMANDS
                    );
                    commands.truncate(MAX_REQUESTED_COMMANDS);
                }
                commands
            })
            .unwrap_or_default();
        PluginPermissions { execute }
    } else {
        PluginPermissions::default()
    };

    // Parse [[menu_items]] array
    let menu_items = parsed
        .get("menu_items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let label = item.get("label")?.as_str()?.to_string();
                    let action = item.get("action")?.as_str()?.to_string();
                    let shortcut = item
                        .get("shortcut")
                        .and_then(|v| v.as_str())
                        .map(String::from);

                    // The label is one menu item: no menu syntax, no hidden
                    // characters (T0171).
                    if let Some(problem) =
                        crate::app::plugins::security::plugin_text_problem(&label)
                    {
                        eprintln!(
                            "[plugins] Warning: menu item label {:?} {}, skipping",
                            label, problem
                        );
                        return None;
                    }

                    Some(PluginMenuItem {
                        label,
                        action,
                        shortcut,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    // Parse [config] section with [[config.params]]
    let config = parsed
        .get("config")
        .map(|cfg| {
            let params = cfg
                .get("params")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|param| {
                            let key = param.get("key")?.as_str()?.to_string();
                            let label = param.get("label")?.as_str()?.to_string();
                            let param_type = param
                                .get("type")
                                .and_then(|v| v.as_str())
                                .unwrap_or("string")
                                .to_string();
                            let default = param
                                .get("default")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let placeholder = param
                                .get("placeholder")
                                .and_then(|v| v.as_str())
                                .map(String::from);
                            let options = param
                                .get("options")
                                .and_then(|v| v.as_array())
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|v| v.as_str().map(String::from))
                                        .collect()
                                })
                                .unwrap_or_default();
                            let validate = param
                                .get("validate")
                                .and_then(|v| v.as_str())
                                .map(String::from);

                            Some(ConfigParamDef {
                                key,
                                label,
                                param_type,
                                default,
                                placeholder,
                                options,
                                validate,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();

            PluginConfigDef { params }
        })
        .unwrap_or_default();

    Some(PluginMetadata {
        name,
        version,
        description,
        permissions,
        menu_items,
        config,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn test_get_plugin_dir() {
        let dir = get_plugin_dir();
        assert!(dir.ends_with("ferrispad/plugins"));
    }

    #[test]
    fn test_discover_plugins_nonexistent() {
        let plugins = discover_plugins(std::path::Path::new("/nonexistent/path"));
        assert!(plugins.is_empty());
    }

    #[test]
    fn test_load_plugin_toml_with_menu_items() {
        let dir = tempdir().unwrap();
        let toml_content = r#"
name = "Test Plugin"
version = "1.0.0"
description = "A test plugin"

[permissions]
execute = ["ruff"]

[[menu_items]]
label = "Run Lint"
action = "lint"
shortcut = "Ctrl+Shift+P"

[[menu_items]]
label = "Format Code"
action = "format"
"#;
        let toml_path = dir.path().join("plugin.toml");
        let mut file = std::fs::File::create(&toml_path).unwrap();
        file.write_all(toml_content.as_bytes()).unwrap();

        let metadata = load_plugin_toml(dir.path()).unwrap();

        assert_eq!(metadata.name, "Test Plugin");
        assert_eq!(metadata.version, "1.0.0");
        assert_eq!(metadata.menu_items.len(), 2);

        assert_eq!(metadata.menu_items[0].label, "Run Lint");
        assert_eq!(metadata.menu_items[0].action, "lint");
        assert_eq!(
            metadata.menu_items[0].shortcut,
            Some("Ctrl+Shift+P".to_string())
        );

        assert_eq!(metadata.menu_items[1].label, "Format Code");
        assert_eq!(metadata.menu_items[1].action, "format");
        assert!(metadata.menu_items[1].shortcut.is_none());
    }

    #[test]
    fn test_load_plugin_toml_without_menu_items() {
        let dir = tempdir().unwrap();
        let toml_content = r#"
name = "Simple Plugin"
version = "1.0.0"
"#;
        let toml_path = dir.path().join("plugin.toml");
        let mut file = std::fs::File::create(&toml_path).unwrap();
        file.write_all(toml_content.as_bytes()).unwrap();

        let metadata = load_plugin_toml(dir.path()).unwrap();

        assert_eq!(metadata.name, "Simple Plugin");
        assert!(metadata.menu_items.is_empty());
    }

    #[test]
    fn test_menu_item_label_sanitization() {
        let dir = tempdir().unwrap();
        let toml_content = r#"
name = "Bad Plugin"
version = "1.0.0"

[[menu_items]]
label = "Sub/Menu"
action = "bad"

[[menu_items]]
label = "Good Label"
action = "good"
"#;
        let toml_path = dir.path().join("plugin.toml");
        let mut file = std::fs::File::create(&toml_path).unwrap();
        file.write_all(toml_content.as_bytes()).unwrap();

        let metadata = load_plugin_toml(dir.path()).unwrap();

        // Only the valid menu item should be present
        assert_eq!(metadata.menu_items.len(), 1);
        assert_eq!(metadata.menu_items[0].label, "Good Label");
    }

    #[test]
    fn test_parse_plugin_toml_content_directly() {
        let content = r#"
name = "Direct Parse"
version = "2.0.0"
description = "Parsed from string"

[[menu_items]]
label = "Do Thing"
action = "thing"
"#;
        let metadata = parse_plugin_toml_content(content).unwrap();
        assert_eq!(metadata.name, "Direct Parse");
        assert_eq!(metadata.version, "2.0.0");
        assert_eq!(metadata.description, "Parsed from string");
        assert_eq!(metadata.menu_items.len(), 1);
        assert_eq!(metadata.menu_items[0].action, "thing");
    }

    #[test]
    fn test_parse_plugin_toml_content_invalid() {
        assert!(parse_plugin_toml_content("not valid toml {{{").is_none());
    }

    #[test]
    fn command_text_is_what_runs() {
        let toml = "name = \"P\"\n\n[permissions]\nexecute = [\"ruff\", \"ru\\u200bff\", \"\\u202emr\", \"rm -rf\", \" ruff\", \"a\\tb\", \"x\\u0007\", \"\"]\n";
        let meta = parse_plugin_toml_content(toml).expect("valid toml");
        assert_eq!(
            meta.permissions.execute,
            vec!["ruff".to_string()],
            "commands that do not read as what runs were kept"
        );
    }

    #[test]
    fn requested_commands_are_capped_at_load() {
        use crate::app::plugins::security::{MAX_COMMAND_CHARS, MAX_REQUESTED_COMMANDS};
        let long = "y".repeat(MAX_COMMAND_CHARS + 1);
        let mut cmds: Vec<String> = vec![long.clone()];
        cmds.extend((0..20).map(|i| format!("cmd{i}")));
        let list = cmds
            .iter()
            .map(|c| format!("\"{c}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let toml = format!("name = \"P\"\n\n[permissions]\nexecute = [{list}]\n");
        let meta = parse_plugin_toml_content(&toml).expect("valid toml");
        let execute = &meta.permissions.execute;
        assert!(
            !execute.contains(&long),
            "a {}-char command was kept",
            long.len()
        );
        assert_eq!(execute.len(), MAX_REQUESTED_COMMANDS, "{execute:?}");
        assert_eq!(execute[0], "cmd0");
    }

    /// A menu item's label is one item of a menu path: menu syntax and
    /// invisible characters in it are refused.
    #[test]
    fn unsafe_menu_item_labels_are_dropped() {
        let toml = "name = \"P\"\n\n[[menu_items]]\nlabel = \"back\\\\slash\"\naction = \"a\"\n\n[[menu_items]]\nlabel = \"_Divider\"\naction = \"b\"\n\n[[menu_items]]\nlabel = \"tab\\tx\"\naction = \"c\"\n\n[[menu_items]]\nlabel = \"Run\\u200b\"\naction = \"d\"\n\n[[menu_items]]\nlabel = \"Run Lint\"\naction = \"e\"\n";
        let meta = parse_plugin_toml_content(toml).expect("valid toml");
        let labels: Vec<_> = meta.menu_items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["Run Lint"]);
    }
}
