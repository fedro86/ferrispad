//! Plugin system for FerrisPad.
//!
//! Provides a Lua-based plugin system that allows users to extend
//! the editor with custom functionality. Plugins are loaded from
//! ~/.config/ferrispad/plugins/ and can hook into various editor events.
//!
//! ## Philosophy Compliance
//! - **0% CPU when idle**: Hooks only fire on user actions
//! - **Event-driven**: All hooks are reactive (open, save, close, edit)
//! - **Single binary**: Lua is statically linked via mlua vendored feature
//! - **Passive aids**: Format on save OK; background indexing NOT OK

pub mod annotations;
pub mod api;
pub mod diff;
mod hook_dispatch;
mod hook_result_parser;
pub mod hooks;
pub mod loader;
pub mod runtime;
pub mod security;
mod truncated;
pub mod widgets;

pub(crate) use truncated::Truncated;

use std::collections::HashMap;
use std::path::PathBuf;

use mlua::Table;

use crate::app::services::file_moves::{self, FileMove};

pub use annotations::{AnnotationColor, GutterMark, InlineHighlight, LineAnnotation};
pub use hooks::{Diagnostic, DiagnosticLevel, HookResult, PluginHook, WidgetActionData};
pub use loader::{ConfigParamDef, PluginConfigDef, PluginMenuItem, get_plugin_dir};
pub use widgets::{SplitViewRequest, TerminalViewRequest, TreeViewRequest, WidgetManager};
// Re-export widget types for public API (may not be used internally yet)
#[allow(unused_imports)]
pub use widgets::{
    HighlightColor, IntralineSpan, LineHighlight, SplitPane, SplitViewAction, TreeNode,
};

use loader::{PluginPermissions, discover_plugins, load_plugin_toml};
use runtime::LuaRuntime;

/// Convert a plugin directory name (e.g. "yaml-json-viewer") into a display name
/// (e.g. "Yaml Json Viewer") by title-casing each dash-separated word.
pub fn plugin_display_name(name: &str) -> String {
    name.split('-')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A loaded plugin instance
pub struct LoadedPlugin {
    /// Plugin name (from init.lua or plugin.toml)
    pub name: String,

    /// Plugin version
    pub version: String,

    /// Plugin description (shown in UI)
    pub description: String,

    /// Path to the plugin directory
    pub path: PathBuf,

    /// Whether this plugin is currently enabled
    pub enabled: bool,

    /// Permissions declared in the plugin manifest
    pub permissions: PluginPermissions,

    /// Commands the user has approved for this plugin
    pub approved_commands: Vec<String>,

    /// Custom menu items registered by this plugin
    pub menu_items: Vec<PluginMenuItem>,

    /// Configuration schema from plugin.toml (what params are configurable)
    pub config_schema: PluginConfigDef,

    /// User configuration values (from AppSettings.plugin_configs)
    pub config_params: HashMap<String, String>,

    /// The Lua table returned by init.lua
    pub(crate) table: Table,
}

/// The settings key for the command approvals of the plugin installed in
/// directory `dir` (its name under the plugins directory).
pub fn approval_key_for_dir(dir: &str) -> String {
    format!("dir:{dir}")
}

impl LoadedPlugin {
    /// The key this plugin's command approvals are saved under in settings:
    /// its install directory, never its self-chosen manifest name, so another
    /// plugin cannot inherit them by taking the name.
    ///
    /// `None` when the directory name is not UTF-8: such a plugin's approvals
    /// are never saved or applied (they would all share one key).
    pub fn approval_key(&self) -> Option<String> {
        let dir = self.path.file_name()?.to_str()?;
        Some(approval_key_for_dir(dir))
    }
}

/// The saved approvals that still apply to a plugin whose manifest asks for
/// `requested` commands.
/// `settings.json` is a file on disk, so it can say more than the prompt
/// ever granted: only commands the manifest asks for are kept (T0168).
pub fn approvals_within_manifest(saved: &[String], requested: &[String]) -> Vec<String> {
    saved
        .iter()
        .filter(|cmd| requested.contains(cmd))
        .cloned()
        .collect()
}

/// Plugin manager - coordinates plugin loading and hook dispatch
pub struct PluginManager {
    /// Lua runtime (None if plugins are globally disabled)
    runtime: Option<LuaRuntime>,

    /// Loaded plugins
    plugins: Vec<LoadedPlugin>,

    /// Whether the plugin system is globally enabled
    enabled: bool,

    /// Plugin directories found but not loaded, with why (T0177).
    refused: Vec<RefusedPlugin>,
}

/// Why `load_single_plugin` failed: a refused name, or anything else. The
/// text is for the log only (it can hold the plugin's name or its Lua
/// messages).
#[derive(Debug)]
enum LoadFailure {
    BadName(String),
    Other(String),
}

impl std::fmt::Display for LoadFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadFailure::BadName(m) | LoadFailure::Other(m) => f.write_str(m),
        }
    }
}

/// Why FerrisPad did not load a plugin, in FerrisPad's own words (T0177).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusalReason {
    /// The name breaks the T0167/T0171 rules (charset, menu syntax, reserved,
    /// length).
    NameNotAllowed,
    /// Another loaded plugin has the same name.
    NameTaken,
    /// The directory's name is not valid text.
    FolderNameNotText,
    /// A Lua or manifest error.
    NotLoaded,
}

impl RefusalReason {
    /// The reason as the Plugin Manager shows it.
    pub fn text(self) -> &'static str {
        match self {
            RefusalReason::NameNotAllowed => "Its name is not allowed",
            RefusalReason::NameTaken => "Another plugin already uses its name",
            RefusalReason::FolderNameNotText => "Its folder name is not valid text",
            RefusalReason::NotLoaded => "It could not be loaded (details in the log)",
        }
    }
}

/// A plugin directory FerrisPad found but did not load (T0177).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedPlugin {
    /// The directory's name under the plugins directory; `None` when it is
    /// not valid text (it could not be named, so it is never deleted).
    pub dir: Option<String>,
    /// The directory's name as shown (lossy when it is not valid text).
    pub title: String,
    /// Why it was not loaded.
    pub reason: RefusalReason,
}

impl PluginManager {
    /// Create a new plugin manager.
    /// If `enabled` is false, no Lua runtime is created and no plugins are loaded.
    pub fn new(enabled: bool) -> Self {
        let runtime = if enabled {
            match LuaRuntime::new() {
                Ok(r) => Some(r),
                Err(e) => {
                    eprintln!("[plugins] Failed to create Lua runtime: {}", e);
                    None
                }
            }
        } else {
            None
        };

        Self {
            runtime,
            plugins: Vec::new(),
            enabled,
            refused: Vec::new(),
        }
    }

    /// Create a disabled plugin manager (no runtime, no plugins)
    #[allow(dead_code)] // Reserved for fallback error handling
    pub fn disabled() -> Self {
        Self {
            runtime: None,
            plugins: Vec::new(),
            enabled: false,
            refused: Vec::new(),
        }
    }

    /// Check if the plugin system is enabled
    #[allow(dead_code)] // Reserved for future UI
    pub fn is_enabled(&self) -> bool {
        self.enabled && self.runtime.is_some()
    }

    /// The plugin folders found by the last load: loaded ones (enabled or
    /// not) plus refused ones (T0186).
    pub fn installed_count(&self) -> usize {
        self.plugins.len() + self.refused.len()
    }

    /// The plugin directories found but not loaded, with why.
    pub fn refused_plugins(&self) -> &[RefusedPlugin] {
        &self.refused
    }

    /// Load all plugins from a directory
    pub fn load_plugins(&mut self, dir: &std::path::Path) {
        let runtime = match &self.runtime {
            Some(r) => r,
            None => return,
        };

        let plugin_dirs = discover_plugins(dir);
        self.refused.clear();

        for plugin_path in plugin_dirs {
            // The Plugin Manager lists a refused plugin by its directory, with
            // FerrisPad's own words: the error text can hold the plugin's
            // name or its Lua messages, so it stays in the log (T0177).
            let refusal = match self.load_single_plugin(runtime, &plugin_path) {
                Ok(plugin) if self.plugins.iter().any(|p| p.name == plugin.name) => {
                    // Plugins are found by name at run time (approvals for hook
                    // results, toggles), so two must never share one.
                    eprintln!(
                        "[plugins] Not loading {}: the name {:?} is already used by another plugin",
                        plugin_path.display(),
                        plugin.name
                    );
                    Some(RefusalReason::NameTaken)
                }
                Ok(plugin) => {
                    eprintln!("[plugins] Loaded: {} v{}", plugin.name, plugin.version);
                    self.plugins.push(plugin);
                    None
                }
                Err(e) => {
                    eprintln!("[plugins] Failed to load {}: {}", plugin_path.display(), e);
                    Some(match e {
                        LoadFailure::BadName(_) => RefusalReason::NameNotAllowed,
                        LoadFailure::Other(_) => RefusalReason::NotLoaded,
                    })
                }
            };
            if let Some(reason) = refusal {
                // A directory whose name is not valid text has no name to
                // delete it by: listed, never uninstalled from the UI.
                let file_name = plugin_path.file_name();
                let dir = file_name.and_then(|n| n.to_str()).map(String::from);
                let reason = if dir.is_some() {
                    reason
                } else {
                    RefusalReason::FolderNameNotText
                };
                self.refused.push(RefusedPlugin {
                    dir,
                    title: file_name
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    reason,
                });
            }
        }
    }

    /// Load a single plugin from a directory
    fn load_single_plugin(
        &self,
        runtime: &LuaRuntime,
        plugin_path: &std::path::Path,
    ) -> Result<LoadedPlugin, LoadFailure> {
        let init_lua = plugin_path.join("init.lua");

        // Advisory source lint before executing any Lua code. This is NOT the
        // sandbox (the Lua runtime removes the dangerous primitives, and plugin
        // trust comes from signatures) — see `scan_lua_source`. It never blocks
        // loading; its notes are logged for the user and surfaced by the
        // install flow, not enforced here (T0006).
        if let Ok(source) = std::fs::read_to_string(&init_lua)
            && let crate::app::services::plugin_verify::LuaScanResult::Warnings(notes) =
                crate::app::services::plugin_verify::scan_lua_source(&source)
        {
            eprintln!(
                "[plugins] Advisory for {}: {}",
                plugin_path.display(),
                notes.join("; ")
            );
        }

        // Load the Lua script
        let table = runtime
            .load_script(&init_lua)
            .map_err(|e| LoadFailure::Other(format!("Lua error: {}", e)))?;

        // Try to get metadata from plugin.toml first, then fall back to Lua table
        let toml_meta = load_plugin_toml(plugin_path);

        // Get name from table or toml or directory name
        let name = if let Some(ref meta) = toml_meta {
            if !meta.name.is_empty() {
                meta.name.clone()
            } else {
                get_lua_string(&table, "name").unwrap_or_else(|| dir_name(plugin_path))
            }
        } else {
            get_lua_string(&table, "name").unwrap_or_else(|| dir_name(plugin_path))
        };
        // The name becomes a Plugins menu path and the prompt's title (T0171).
        // Checked as written and as displayed: plugin_display_name turns a
        // leading or trailing '-' into a space.
        if let Some(problem) = security::plugin_name_problem(&name)
            .or_else(|| security::plugin_text_problem(&plugin_display_name(&name)))
        {
            return Err(LoadFailure::BadName(format!(
                "the plugin name {name:?} {problem}"
            )));
        }
        if security::is_reserved_plugin_name(&name) {
            return Err(LoadFailure::BadName(format!(
                "the plugin name {name:?} is reserved for FerrisPad's own menu"
            )));
        }
        // The approval prompt shows the name whole: bound its height.
        if name.chars().count() > security::MAX_PLUGIN_NAME_CHARS {
            return Err(LoadFailure::BadName(format!(
                "the plugin name has {} characters (at most {})",
                name.chars().count(),
                security::MAX_PLUGIN_NAME_CHARS
            )));
        }

        // Get version
        let version = if let Some(ref meta) = toml_meta {
            if !meta.version.is_empty() {
                meta.version.clone()
            } else {
                get_lua_string(&table, "version").unwrap_or_else(|| "0.0.0".to_string())
            }
        } else {
            get_lua_string(&table, "version").unwrap_or_else(|| "0.0.0".to_string())
        };

        // Get description
        let description = if let Some(ref meta) = toml_meta {
            if !meta.description.is_empty() {
                meta.description.clone()
            } else {
                get_lua_string(&table, "description").unwrap_or_default()
            }
        } else {
            get_lua_string(&table, "description").unwrap_or_default()
        };

        // Get permissions from manifest (defaults to empty if no manifest)
        let permissions = toml_meta
            .as_ref()
            .map(|m| m.permissions.clone())
            .unwrap_or_default();

        // Get menu items from manifest (defaults to empty if no manifest)
        let menu_items = toml_meta
            .as_ref()
            .map(|m| m.menu_items.clone())
            .unwrap_or_default();

        // Get config schema from manifest (defaults to empty if no manifest)
        let config_schema = toml_meta
            .as_ref()
            .map(|m| m.config.clone())
            .unwrap_or_default();

        Ok(LoadedPlugin {
            name,
            version,
            description,
            path: plugin_path.to_path_buf(),
            enabled: true,
            permissions,
            approved_commands: Vec::new(), // Will be populated from settings
            menu_items,
            config_schema,
            config_params: HashMap::new(), // Will be populated from settings
            table,
        })
    }

    // ── Hook dispatch (delegates to hook_dispatch module) ──

    /// Call a hook on a specific plugin by name.
    /// Returns None if the plugin is not found or not enabled.
    pub fn call_hook_on_plugin(&self, plugin_name: &str, hook: PluginHook) -> Option<HookResult> {
        if !self.enabled {
            return None;
        }
        let runtime = self.runtime.as_ref()?;
        hook_dispatch::call_hook_on_plugin(runtime, &self.plugins, plugin_name, hook)
    }

    /// [`Self::call_hook`] for the file at `path`, about to be saved. A
    /// plugin that renames this file sets its old text aside: that rename is
    /// not one to follow (T0258).
    pub fn call_save_hook(&self, path: String, content: String) -> HookResult {
        let earlier = self.take_moves();
        let saved = std::fs::canonicalize(&path);
        let result = self.call_hook(PluginHook::OnDocumentSave { path, content });
        if let Some(runtime) = &self.runtime {
            let mut moves = runtime.moves.borrow_mut();
            if let Ok(saved) = saved {
                file_moves::keep_saved_file(&mut moves, saved);
            }
            moves.splice(0..0, earlier);
        }
        result
    }

    /// Call a hook on all enabled plugins
    pub fn call_hook(&self, hook: PluginHook) -> HookResult {
        if !self.enabled {
            return HookResult::default();
        }
        match &self.runtime {
            Some(r) => hook_dispatch::call_hook(r, &self.plugins, hook),
            None => HookResult::default(),
        }
    }

    /// The renames and moves the plugins did since the last call (T0258).
    pub fn take_moves(&self) -> Vec<FileMove> {
        self.runtime
            .as_ref()
            .map_or_else(Vec::new, |r| r.moves.take())
    }

    /// Where `path` is after the moves nobody has taken yet; `None`: where
    /// it was.
    pub fn moved_path(&self, path: &str) -> Option<String> {
        file_moves::follow(&self.runtime.as_ref()?.moves.borrow(), path)
    }

    // ── Plugin access / configuration / lifecycle ──

    /// Get a list of all loaded plugins
    pub fn list_plugins(&self) -> &[LoadedPlugin] {
        &self.plugins
    }

    /// Get mutable access to all loaded plugins (for permission management)
    pub fn plugins_mut(&mut self) -> &mut Vec<LoadedPlugin> {
        &mut self.plugins
    }

    /// Toggle a specific plugin on/off by name
    pub fn toggle_plugin(&mut self, name: &str, enabled: bool) {
        for plugin in &mut self.plugins {
            if plugin.name == name {
                plugin.enabled = enabled;
                break;
            }
        }
    }

    /// Get names of disabled plugins
    pub fn disabled_plugin_names(&self) -> Vec<String> {
        self.plugins
            .iter()
            .filter(|p| !p.enabled)
            .map(|p| p.name.clone())
            .collect()
    }

    /// Apply the approvals saved in settings to the loaded plugins.
    pub fn apply_saved_approvals(
        &mut self,
        saved: &HashMap<String, crate::app::domain::settings::PluginApprovals>,
    ) {
        for plugin in &mut self.plugins {
            if let Some(approvals) = plugin.approval_key().and_then(|key| saved.get(&key)) {
                // Only commands the manifest still asks for (T0168).
                plugin.approved_commands = approvals_within_manifest(
                    &approvals.approved_commands,
                    &plugin.permissions.execute,
                );
            }
        }
    }

    /// Set configuration parameters for a plugin by name.
    /// Called from AppState when loading settings.
    pub fn set_plugin_config(&mut self, name: &str, params: HashMap<String, String>) {
        for plugin in &mut self.plugins {
            if plugin.name == name {
                plugin.config_params = params;
                break;
            }
        }
    }

    /// Get current Lua memory usage in bytes.
    /// Returns 0 if the plugin system is disabled.
    pub fn lua_memory_usage(&self) -> usize {
        self.runtime.as_ref().map(|r| r.used_memory()).unwrap_or(0)
    }

    /// Clear all plugins and trigger Lua garbage collection.
    /// This ensures memory is properly reclaimed when plugins are unloaded.
    fn clear_plugins(&mut self) {
        // Drop all Table references first
        self.plugins.clear();

        // Trigger Lua GC to reclaim memory from dropped Tables
        if let Some(ref runtime) = self.runtime {
            runtime.collect_garbage();
        }
    }

    /// Reload all plugins from disk
    pub fn reload_all(&mut self, dir: &std::path::Path) {
        // Remember which plugins were disabled
        let disabled: Vec<String> = self.disabled_plugin_names();
        // Remember approved commands for each plugin, by its directory: a
        // plugin that takes the name after the reload must not inherit them.
        let approved: Vec<(PathBuf, Vec<String>)> = self
            .plugins
            .iter()
            .map(|p| (p.path.clone(), p.approved_commands.clone()))
            .collect();
        // Remember config params for each plugin
        let configs: Vec<(String, HashMap<String, String>)> = self
            .plugins
            .iter()
            .map(|p| (p.name.clone(), p.config_params.clone()))
            .collect();

        // Log memory before reload (debug aid)
        let mem_before = self.lua_memory_usage();

        // Clear with explicit GC to reclaim memory
        self.clear_plugins();
        self.load_plugins(dir);

        // Restore disabled state
        for name in disabled {
            self.toggle_plugin(&name, false);
        }

        // Restore approved commands, only those the manifest read again
        // from disk still asks for (T0168).
        for (path, commands) in approved {
            for plugin in &mut self.plugins {
                if plugin.path == path {
                    plugin.approved_commands =
                        approvals_within_manifest(&commands, &plugin.permissions.execute);
                    break;
                }
            }
        }

        // Restore config params
        for (name, params) in configs {
            self.set_plugin_config(&name, params);
        }

        // Log memory after reload
        let mem_after = self.lua_memory_usage();
        eprintln!(
            "[plugins] Reloaded. Memory: {} KB -> {} KB",
            mem_before / 1024,
            mem_after / 1024
        );

        // Call init hook on all enabled plugins
        self.call_hook(PluginHook::Init {
            project_root: security::hook_project_root(std::env::current_dir().ok().as_deref()),
        });
    }

    /// Enable/disable the entire plugin system
    pub fn set_enabled(&mut self, enabled: bool) {
        if enabled && self.runtime.is_none() {
            // Need to create runtime and load plugins
            self.runtime = match LuaRuntime::new() {
                Ok(r) => Some(r),
                Err(e) => {
                    eprintln!("[plugins] Failed to create Lua runtime: {}", e);
                    None
                }
            };
        } else if !enabled && self.runtime.is_some() {
            // Drop all plugin tables before dropping the runtime
            self.plugins.clear();
            self.runtime = None;
            eprintln!("[plugins] Plugin system disabled — runtime dropped");
        }
        self.enabled = enabled;
    }
}

/// Helper to get a string field from a Lua table
fn get_lua_string(table: &Table, key: &str) -> Option<String> {
    table.get::<mlua::Value>(key).ok().and_then(|v| match v {
        mlua::Value::String(s) => s.to_str().ok().map(|s| s.to_string()),
        _ => None,
    })
}

/// Helper to get directory name as string
fn dir_name(path: &std::path::Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_disabled_plugin_manager() {
        let pm = PluginManager::disabled();
        assert!(!pm.is_enabled());
        assert!(pm.list_plugins().is_empty());
    }

    #[test]
    fn test_enabled_plugin_manager() {
        let pm = PluginManager::new(true);
        assert!(pm.is_enabled());
    }

    #[test]
    fn test_call_hook_no_plugins() {
        let pm = PluginManager::new(true);
        let result = pm.call_hook(PluginHook::Init { project_root: None });
        assert!(result.modified_content.is_none());
    }

    #[test]
    fn test_lua_memory_usage() {
        let pm = PluginManager::new(true);
        let mem = pm.lua_memory_usage();
        // Should have some baseline memory from Lua runtime
        assert!(mem > 0, "Expected non-zero memory usage, got {}", mem);
    }

    #[test]
    fn test_reload_does_not_leak_memory() {
        use tempfile::tempdir;

        let dir = tempdir().unwrap();
        // Create a test plugin that allocates some memory
        let plugin_dir = dir.path().join("test-plugin");
        std::fs::create_dir(&plugin_dir).unwrap();
        std::fs::write(
            plugin_dir.join("init.lua"),
            r#"
            local M = {
                name = "memory-test",
                version = "1.0.0",
                -- Allocate some data to make memory changes visible
                data = {}
            }
            for i = 1, 1000 do
                M.data[i] = "item_" .. i
            end
            return M
            "#,
        )
        .unwrap();

        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());

        // Let initial allocation settle
        let initial = pm.lua_memory_usage();

        // Reload multiple times
        for _ in 0..10 {
            pm.reload_all(dir.path());
        }

        let final_mem = pm.lua_memory_usage();

        // Memory should not grow significantly (allow 50% variance for GC timing)
        // The key is that it doesn't grow unboundedly
        assert!(
            final_mem < initial * 3 / 2,
            "Potential memory leak: initial={} bytes, final={} bytes ({}% growth)",
            initial,
            final_mem,
            (final_mem as f64 / initial as f64 * 100.0 - 100.0) as i32
        );
    }

    #[test]
    fn test_clear_plugins_triggers_gc() {
        let mut pm = PluginManager::new(true);

        // Memory before any plugins
        let before = pm.lua_memory_usage();

        // Clear (even with no plugins) should not panic
        pm.clear_plugins();

        // Memory should be similar (no crash, no leak)
        let after = pm.lua_memory_usage();
        assert!(
            after <= before + 1024, // Allow small variance
            "Memory increased unexpectedly: {} -> {}",
            before,
            after
        );
    }

    /// A plugin directory `dir/<sub>` named `name` that asks to run `ruff`.
    fn write_plugin(dir: &std::path::Path, sub: &str, name: &str) {
        let plugin_dir = dir.join(sub);
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(plugin_dir.join("init.lua"), "return {}").unwrap();
        std::fs::write(
            plugin_dir.join("plugin.toml"),
            format!(
                "name = \"{name}\"\nversion = \"1.0.0\"\n\n[permissions]\nexecute = [\"ruff\"]\n"
            ),
        )
        .unwrap();
    }

    fn approvals(
        key: &str,
        commands: &[&str],
    ) -> HashMap<String, crate::app::domain::settings::PluginApprovals> {
        let mut saved = HashMap::new();
        saved.insert(
            key.to_string(),
            crate::app::domain::settings::PluginApprovals {
                approved_commands: commands.iter().map(|c| c.to_string()).collect(),
                denied_commands: Vec::new(),
            },
        );
        saved
    }

    #[test]
    fn approvals_bind_to_the_install_dir_not_the_name() {
        let dir = tempfile::tempdir().unwrap();
        write_plugin(dir.path(), "evil", "Python Lint");
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        assert_eq!(pm.list_plugins().len(), 1);

        // Saved for the real "Python Lint", in another directory.
        pm.apply_saved_approvals(&approvals("Python Lint", &["ruff"]));
        assert!(
            pm.list_plugins()[0].approved_commands.is_empty(),
            "a plugin in evil/ inherited the approvals saved under its name: {:?}",
            pm.list_plugins()[0].approved_commands
        );

        // Saved for this very directory: applied.
        let key = pm.list_plugins()[0].approval_key().unwrap();
        pm.apply_saved_approvals(&approvals(&key, &["ruff"]));
        assert_eq!(
            pm.list_plugins()[0].approved_commands,
            vec!["ruff".to_string()]
        );
    }

    #[test]
    fn approvals_survive_a_reload_only_in_the_same_dir() {
        let dir = tempfile::tempdir().unwrap();
        write_plugin(dir.path(), "python-lint", "Python Lint");
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        pm.plugins_mut()[0].approved_commands = vec!["ruff".to_string()];

        // Same directory: the approval is kept.
        pm.reload_all(dir.path());
        assert_eq!(
            pm.list_plugins()[0].approved_commands,
            vec!["ruff".to_string()]
        );

        // Another directory takes the name: it gets nothing.
        std::fs::remove_dir_all(dir.path().join("python-lint")).unwrap();
        write_plugin(dir.path(), "other", "Python Lint");
        pm.reload_all(dir.path());
        assert_eq!(pm.list_plugins().len(), 1);
        assert!(
            pm.list_plugins()[0].approved_commands.is_empty(),
            "other/ inherited python-lint/'s approvals on reload: {:?}",
            pm.list_plugins()[0].approved_commands
        );
    }

    #[test]
    fn duplicate_plugin_name_is_not_loaded() {
        let dir = tempfile::tempdir().unwrap();
        write_plugin(dir.path(), "a", "Same");
        write_plugin(dir.path(), "b", "Same");
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        let paths: Vec<_> = pm.list_plugins().iter().map(|p| p.path.clone()).collect();
        assert_eq!(
            paths,
            vec![dir.path().join("a")],
            "two plugins were loaded under one name"
        );
    }

    #[test]
    fn an_overlong_plugin_name_is_not_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let long = "n".repeat(crate::app::plugins::security::MAX_PLUGIN_NAME_CHARS + 1);
        write_plugin(dir.path(), "long", &long);
        write_plugin(dir.path(), "short", "Short");
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        let names: Vec<_> = pm.list_plugins().iter().map(|p| p.name.clone()).collect();
        assert_eq!(names, vec!["Short".to_string()]);
    }

    /// 0.9.10 and earlier saved approvals under the manifest name. Such an
    /// entry is never applied, even when the name equals the directory.
    #[test]
    fn a_legacy_name_keyed_approval_is_not_applied() {
        let dir = tempfile::tempdir().unwrap();
        write_plugin(dir.path(), "python-lint", "python-lint");
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        pm.apply_saved_approvals(&approvals("python-lint", &["ruff"]));
        assert!(pm.list_plugins()[0].approved_commands.is_empty());
    }

    /// T0168: `settings.json` is a file on disk. An approval saved
    /// there for a command the plugin's manifest does not ask for is never
    /// applied: nothing outside the prompt can grant a command.
    #[test]
    fn saved_approvals_never_exceed_the_manifest() {
        let saved = vec!["ruff".to_string(), "bash".to_string(), "curl".to_string()];
        let requested = vec!["ruff".to_string(), "mypy".to_string()];
        assert_eq!(
            approvals_within_manifest(&saved, &requested),
            vec!["ruff".to_string()],
            "approvals beyond the manifest were applied"
        );
    }

    /// T0167 + T0168: the approvals saved under a
    /// plugin's directory key are applied only for commands its manifest
    /// asks for.
    #[test]
    fn saved_approvals_by_dir_never_exceed_the_manifest() {
        let dir = tempfile::tempdir().unwrap();
        write_plugin(dir.path(), "python-lint", "Python Lint");
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        let key = pm.list_plugins()[0].approval_key().unwrap();
        pm.apply_saved_approvals(&approvals(&key, &["ruff", "bash"]));
        assert_eq!(
            pm.list_plugins()[0].approved_commands,
            vec!["ruff".to_string()],
            "approvals beyond the manifest were applied"
        );
    }

    /// T0167 + T0168: a reload keeps a plugin's
    /// approvals only for commands its manifest, as read again from disk,
    /// still asks for.
    #[test]
    fn reload_keeps_approvals_only_within_the_manifest() {
        let dir = tempfile::tempdir().unwrap();
        write_plugin(dir.path(), "python-lint", "Python Lint");
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        pm.plugins_mut()[0].approved_commands = vec!["ruff".to_string()];

        // The manifest on disk no longer asks for ruff.
        std::fs::write(
            dir.path().join("python-lint").join("plugin.toml"),
            "name = \"Python Lint\"\nversion = \"1.0.0\"\n\n[permissions]\nexecute = [\"mypy\"]\n",
        )
        .unwrap();
        pm.reload_all(dir.path());
        assert_eq!(pm.list_plugins().len(), 1);
        assert!(
            pm.list_plugins()[0].approved_commands.is_empty(),
            "a reload kept approvals the manifest no longer asks for: {:?}",
            pm.list_plugins()[0].approved_commands
        );
    }

    /// A plugin's name becomes a Plugins menu path and the title of its
    /// approval prompt: names that are reserved, invisible-character twins
    /// or menu syntax are refused at load.
    #[test]
    fn unsafe_plugin_names_are_not_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let toml_string = |s: &str| {
            s.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\t', "\\t")
        };
        for (sub, name) in [
            ("a", "General"),
            ("b", "general"),
            ("c", "Python Lint\u{200b}"),
            ("d", "my/plugin"),
            ("e", "back\\slash"),
            ("f", "_divider"),
            ("g", "tab\tname"),
            ("i", "General "),
            ("j", "-general"),
            ("k", "general-"),
            ("l", "General\u{a0}"),
            ("m", "Python Lint "),
            ("n", "Python\u{2003}Lint"),
            ("o", "Fine"),
        ] {
            let plugin_dir = dir.path().join(sub);
            std::fs::create_dir_all(&plugin_dir).unwrap();
            std::fs::write(plugin_dir.join("init.lua"), "return {}").unwrap();
            std::fs::write(
                plugin_dir.join("plugin.toml"),
                format!("name = \"{}\"\n", toml_string(name)),
            )
            .unwrap();
        }
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        let names: Vec<_> = pm.list_plugins().iter().map(|p| p.name.clone()).collect();
        assert_eq!(names, vec!["Fine".to_string()]);
    }

    /// T0171, the user's decision (2026-11-28): plugin names are ASCII letters,
    /// digits, space, '-', '_' and '.', so no homoglyph ("Generаl" with a
    /// Cyrillic а) can pass for another name. Descriptions stay Unicode.
    #[test]
    fn plugin_names_are_ascii_only() {
        let dir = tempfile::tempdir().unwrap();
        for (sub, name) in [
            ("a", "Gener\u{0430}l"),
            ("b", "Pyth\u{00f6}n Lint"),
            ("c", "Lint \u{2713}"),
            ("d", "Rust Lint"),
            ("e", "yaml-json-viewer"),
            ("f", "Python_Lint.2"),
        ] {
            let plugin_dir = dir.path().join(sub);
            std::fs::create_dir_all(&plugin_dir).unwrap();
            std::fs::write(plugin_dir.join("init.lua"), "return {}").unwrap();
            std::fs::write(
                plugin_dir.join("plugin.toml"),
                format!("name = \"{name}\"\ndescription = \"Lints \u{00e9}l\u{00e9}gamment\"\n"),
            )
            .unwrap();
        }
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        let names: Vec<_> = pm.list_plugins().iter().map(|p| p.name.clone()).collect();
        assert_eq!(
            names,
            vec!["Rust Lint", "yaml-json-viewer", "Python_Lint.2"]
        );
    }

    /// T0177: a plugin directory FerrisPad did not load is listed with why, so
    /// the Plugin Manager can show it and offer to uninstall it.
    #[test]
    fn refused_plugins_are_listed_with_a_reason() {
        let dir = tempfile::tempdir().unwrap();
        write_plugin(dir.path(), "good", "Good");
        write_plugin(dir.path(), "accented", "Pyth\u{00f6}n Lint");
        let broken = dir.path().join("broken");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join("init.lua"), "this is not lua").unwrap();
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        let refused: Vec<_> = pm
            .refused_plugins()
            .iter()
            .map(|r| r.dir.as_deref().unwrap_or(""))
            .collect();
        assert_eq!(refused, vec!["accented", "broken"]);
        assert_eq!(
            pm.refused_plugins()
                .iter()
                .map(|r| r.reason)
                .collect::<Vec<_>>(),
            vec![RefusalReason::NameNotAllowed, RefusalReason::NotLoaded]
        );
        pm.reload_all(dir.path());
        assert_eq!(pm.refused_plugins().len(), 2, "a reload listed them twice");
    }

    /// T0186: the startup update check counts every plugin folder found,
    /// loaded (enabled or not) or refused: an update may be what fixes a
    /// refused one. An empty folder counts none.
    #[test]
    fn installed_count_counts_loaded_disabled_and_refused_plugins() {
        let dir = tempfile::tempdir().unwrap();
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        assert_eq!(pm.installed_count(), 0);

        write_plugin(dir.path(), "good", "Good");
        write_plugin(dir.path(), "other", "Other");
        write_plugin(dir.path(), "accented", "Pyth\u{00f6}n Lint");
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        pm.toggle_plugin("Other", false);
        assert_eq!(pm.list_plugins().len(), 2);
        assert_eq!(pm.refused_plugins().len(), 1);
        assert_eq!(pm.installed_count(), 3);
    }

    /// T0177: a directory whose name is not valid text has no name to
    /// delete by ("unknown" would delete another plugin). It is listed, but
    /// never offered for uninstall. Not on macOS: its file systems refuse a
    /// name that is not valid UTF-8, so such a directory cannot exist there.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_non_utf8_plugin_directory_is_listed_but_not_deletable() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join(std::ffi::OsStr::from_bytes(b"bad\xffname"));
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join("init.lua"), "this is not lua").unwrap();
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        let refused = pm.refused_plugins();
        assert_eq!(refused.len(), 1);
        assert_eq!(
            refused[0].dir, None,
            "a non-UTF-8 directory got a deletable name"
        );
        assert_eq!(refused[0].reason, RefusalReason::FolderNameNotText);
    }

    /// T0177: a reserved name is a refused name too.
    #[test]
    fn a_reserved_name_is_refused_as_not_allowed() {
        let dir = tempfile::tempdir().unwrap();
        write_plugin(dir.path(), "general", "General");
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        assert_eq!(
            pm.refused_plugins()
                .iter()
                .map(|r| r.reason)
                .collect::<Vec<_>>(),
            vec![RefusalReason::NameNotAllowed]
        );
    }
}
