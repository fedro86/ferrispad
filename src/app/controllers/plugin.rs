use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use fltk::{app::Sender, menu::MenuBar};

use crate::app::domain::messages::Message;
use crate::app::domain::settings::{AppSettings, PluginApprovals};
use crate::app::plugins::{PluginManager, WidgetManager, get_plugin_dir};
use crate::app::services::shortcut_registry::ShortcutRegistry;
use crate::ui::dialogs::plugin_manager::{
    PluginManagerResult, UninstalledPlugin, show_plugin_manager_dialog,
};
use crate::ui::dialogs::plugin_permissions::{
    ApprovalResult, PermissionRequest, show_permission_dialog,
};

/// Process plugin uninstalls: delete each plugin's own directory, skipping
/// any that was reinstalled. The directory comes from where the plugin was
/// loaded (T0177), not from its name: a manual install's directory can differ
/// from its name, and a refused plugin has no trustworthy name.
///
/// `installed` lists the directories installed into this session: only an
/// install into the same directory (without case, as on macOS and Windows)
/// cancels an uninstall.
///
/// Returns `(actually_deleted, errors)`.
pub fn apply_plugin_uninstalls(
    plugins_dir: &Path,
    installed: &[String],
    uninstalled: &[UninstalledPlugin],
) -> (Vec<UninstalledPlugin>, Vec<String>) {
    let mut deleted = Vec::new();
    let mut errors = Vec::new();

    for plugin in uninstalled {
        // Skip if this plugin was reinstalled during the same session
        if installed
            .iter()
            .any(|d| d.eq_ignore_ascii_case(&plugin.dir))
        {
            eprintln!(
                "[plugins] Skipping uninstall of {} (was reinstalled)",
                plugin.name
            );
            continue;
        }
        // One plain directory name under the plugins directory, nothing else.
        let plain = !plugin.dir.is_empty()
            && plugin.dir != "."
            && plugin.dir != ".."
            && !plugin.dir.contains(['/', '\\']);
        if !plain {
            errors.push(format!("{}: not a plugin directory", plugin.dir));
            continue;
        }

        let plugin_path = plugins_dir.join(&plugin.dir);
        if plugin_path.exists() {
            if let Err(e) = std::fs::remove_dir_all(&plugin_path) {
                errors.push(format!("{}: {}", plugin.dir, e));
            } else {
                eprintln!("[plugins] Uninstalled: {} ({})", plugin.name, plugin.dir);
                deleted.push(plugin.clone());
            }
        }
    }

    (deleted, errors)
}

/// Forget the saved command approvals of uninstalled plugins, so a plugin
/// installed later in the same directory is asked again.
pub fn forget_uninstalled_approvals(
    approvals: &mut HashMap<String, PluginApprovals>,
    deleted: &[UninstalledPlugin],
) {
    for plugin in deleted {
        approvals.remove(&crate::app::plugins::approval_key_for_dir(&plugin.dir));
    }
}

/// Manages plugin lifecycle operations (toggle, reload, permissions, config dialogs).
///
/// Stateless — all plugin state lives in `PluginManager`.
/// Holds cheap FLTK widget clones for menu rebuilds.
pub struct PluginController {
    menu: MenuBar,
    sender: Sender<Message>,
}

impl PluginController {
    pub fn new(menu: MenuBar, sender: Sender<Message>) -> Self {
        Self { menu, sender }
    }

    /// Rebuild the plugins menu bar from current plugin state.
    fn rebuild_plugins_menu(
        &mut self,
        settings: &Rc<RefCell<AppSettings>>,
        plugins: &PluginManager,
        shortcut_registry: &ShortcutRegistry,
    ) {
        crate::ui::menu::rebuild_plugins_menu(
            &mut self.menu,
            &self.sender,
            &settings.borrow(),
            plugins,
            shortcut_registry,
        );
    }

    /// Check plugin permissions and show approval dialog for unapproved commands.
    pub fn check_permissions(
        plugins: &mut PluginManager,
        settings: &Rc<RefCell<AppSettings>>,
        theme_bg: (u8, u8, u8),
    ) {
        for plugin in plugins.plugins_mut() {
            let unapproved: Vec<String> = plugin
                .permissions
                .execute
                .iter()
                .filter(|cmd| !plugin.approved_commands.contains(cmd))
                .cloned()
                .collect();

            if unapproved.is_empty() {
                continue;
            }

            let request = PermissionRequest {
                plugin_name: plugin.name.clone(),
                description: plugin.description.clone(),
                commands: unapproved,
            };

            match show_permission_dialog(&request, theme_bg) {
                ApprovalResult::Approved(cmds) => {
                    plugin.approved_commands.extend(cmds.clone());
                    // Without a key the approval holds for this session only.
                    if let Some(key) = plugin.approval_key() {
                        let mut s = settings.borrow_mut();
                        let approvals = s.plugin_approvals.entry(key).or_default();
                        for cmd in cmds {
                            if !approvals.approved_commands.contains(&cmd) {
                                approvals.approved_commands.push(cmd);
                            }
                        }
                    }
                    if let Err(e) = settings.borrow().save() {
                        eprintln!("[plugins] Failed to save permission approvals: {}", e);
                    }
                }
                ApprovalResult::Denied => {
                    plugin.enabled = false;
                    eprintln!(
                        "[plugins] {} disabled: user denied permissions",
                        plugin.name
                    );
                }
                ApprovalResult::Cancelled => {
                    eprintln!(
                        "[plugins] {} permission dialog cancelled - running with limited permissions",
                        plugin.name
                    );
                }
            }
        }
    }

    /// Check plugin permissions (deferred until after UI is ready).
    pub fn check_permissions_deferred(
        plugins: &mut PluginManager,
        settings: &Rc<RefCell<AppSettings>>,
        theme_bg: (u8, u8, u8),
    ) {
        Self::check_permissions(plugins, settings, theme_bg);
    }

    /// Toggle the global plugin system on/off
    pub fn handle_toggle_global(
        &mut self,
        plugins: &mut PluginManager,
        settings: &Rc<RefCell<AppSettings>>,
        shortcut_registry: &ShortcutRegistry,
        widget_manager: &mut WidgetManager,
        theme_bg: (u8, u8, u8),
    ) {
        let currently_enabled = settings.borrow().plugins_enabled;
        let new_enabled = !currently_enabled;

        {
            let mut s = settings.borrow_mut();
            s.plugins_enabled = new_enabled;
            let _ = s.save();
        }

        // Collect plugin names before disabling (set_enabled(false) clears the list)
        let pre_disable_names: Vec<String> = if !new_enabled {
            plugins
                .list_plugins()
                .iter()
                .map(|p| p.name.clone())
                .collect()
        } else {
            Vec::new()
        };

        // Clean up all widget sessions when disabling plugins globally
        if !new_enabled {
            for plugin in plugins.list_plugins() {
                widget_manager.clear_plugin_sessions(&plugin.name);
            }
        }

        plugins.set_enabled(new_enabled);
        if new_enabled {
            plugins.reload_all(&get_plugin_dir());
            let disabled = settings.borrow().disabled_plugins.clone();
            for name in &disabled {
                plugins.toggle_plugin(name, false);
            }
            Self::check_permissions(plugins, settings, theme_bg);
            self.rebuild_plugins_menu(settings, plugins, shortcut_registry);
        } else {
            // Pass pre-disable names as orphans so menu rebuild can remove stale entries
            crate::ui::menu::rebuild_plugins_menu_with_orphans(
                &mut self.menu,
                &self.sender,
                &settings.borrow(),
                plugins,
                &pre_disable_names,
                shortcut_registry,
            );
        }
    }

    /// Toggle a specific plugin on/off
    pub fn handle_toggle(
        &mut self,
        plugins: &mut PluginManager,
        settings: &Rc<RefCell<AppSettings>>,
        shortcut_registry: &ShortcutRegistry,
        name: String,
        widget_manager: &mut WidgetManager,
    ) {
        let was_enabled = plugins
            .list_plugins()
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.enabled)
            .unwrap_or(false);

        plugins.toggle_plugin(&name, !was_enabled);

        // Clean up widget sessions when disabling a plugin
        if was_enabled {
            widget_manager.clear_plugin_sessions(&name);
        }

        {
            let mut s = settings.borrow_mut();
            let disabled = plugins.disabled_plugin_names();
            s.disabled_plugins = disabled;
            let _ = s.save();
        }

        self.rebuild_plugins_menu(settings, plugins, shortcut_registry);
    }

    /// Reload all plugins from disk
    pub fn handle_reload(
        &mut self,
        plugins: &mut PluginManager,
        settings: &Rc<RefCell<AppSettings>>,
        shortcut_registry: &ShortcutRegistry,
        widget_manager: &mut WidgetManager,
        theme_bg: (u8, u8, u8),
    ) {
        // Clean up all widget sessions before reload
        for plugin in plugins.list_plugins() {
            widget_manager.clear_plugin_sessions(&plugin.name);
        }

        plugins.reload_all(&get_plugin_dir());

        let disabled = settings.borrow().disabled_plugins.clone();
        for name in &disabled {
            plugins.toggle_plugin(name, false);
        }

        Self::check_permissions(plugins, settings, theme_bg);
        self.rebuild_plugins_menu(settings, plugins, shortcut_registry);
    }

    /// Show the plugin manager dialog and process results
    pub fn show_manager(
        &mut self,
        plugins: &mut PluginManager,
        settings: &Rc<RefCell<AppSettings>>,
        shortcut_registry: &ShortcutRegistry,
        theme_bg: (u8, u8, u8),
    ) {
        let result = show_plugin_manager_dialog(plugins, theme_bg);

        match result {
            PluginManagerResult::ReloadAll => {
                self.sender.send(Message::PluginsReloadAll);
            }
            PluginManagerResult::Changed {
                toggled,
                installed,
                uninstalled,
            } => {
                // 1. Handle uninstalls first (delete plugin directories,
                //    skipping any that were reinstalled in the same session)
                let plugins_dir = crate::app::plugins::loader::get_plugin_dir();
                let (actually_deleted, errors) =
                    apply_plugin_uninstalls(&plugins_dir, &installed, &uninstalled);
                forget_uninstalled_approvals(
                    &mut settings.borrow_mut().plugin_approvals,
                    &actually_deleted,
                );

                if !errors.is_empty() {
                    crate::ui::dialogs::show_themed_message(
                        theme_bg,
                        "Plugin Manager",
                        &format!("Failed to uninstall some plugins:\n{}", errors.join("\n")),
                    );
                }

                // 2. Handle installs (reload picks them up)
                if !installed.is_empty() {
                    eprintln!("[plugins] Installed plugins: {}", installed.join(", "));
                }

                // 3. If any install or uninstall happened, reload all plugins
                if !installed.is_empty() || !actually_deleted.is_empty() {
                    plugins.reload_all(&get_plugin_dir());
                    let disabled = settings.borrow().disabled_plugins.clone();
                    for disabled_name in &disabled {
                        plugins.toggle_plugin(disabled_name, false);
                    }
                    // Check permissions for newly installed plugins
                    Self::check_permissions(plugins, settings, theme_bg);
                }

                // 4. Apply toggles
                if !toggled.is_empty() {
                    for (name, enabled) in &toggled {
                        plugins.toggle_plugin(name, *enabled);
                    }
                }

                // 5. Save settings and rebuild menu
                {
                    let mut s = settings.borrow_mut();
                    s.disabled_plugins = plugins.disabled_plugin_names();
                    let _ = s.save();
                }

                if !actually_deleted.is_empty() {
                    let orphaned: Vec<String> =
                        actually_deleted.iter().map(|p| p.name.clone()).collect();
                    crate::ui::menu::rebuild_plugins_menu_with_orphans(
                        &mut self.menu,
                        &self.sender,
                        &settings.borrow(),
                        plugins,
                        &orphaned,
                        shortcut_registry,
                    );
                } else {
                    self.rebuild_plugins_menu(settings, plugins, shortcut_registry);
                }
            }
            PluginManagerResult::Cancelled => {}
        }
    }

    /// Show the plugin settings dialog (Run All Checks configuration)
    pub fn show_settings(
        &mut self,
        plugins: &PluginManager,
        settings: &Rc<RefCell<AppSettings>>,
        shortcut_registry: &ShortcutRegistry,
        theme_bg: (u8, u8, u8),
    ) {
        use crate::ui::dialogs::plugin_settings::show_plugin_settings_dialog;

        let available_plugins: Vec<(String, bool)> = plugins
            .list_plugins()
            .iter()
            .map(|p| (p.name.clone(), p.enabled))
            .collect();

        if let Some(result) =
            show_plugin_settings_dialog(&settings.borrow(), &available_plugins, theme_bg)
        {
            {
                let mut s = settings.borrow_mut();
                s.run_all_checks_plugins = result.run_all_checks_plugins;
                s.run_all_checks_shortcut = result.run_all_checks_shortcut;
                let _ = s.save();
            }
            self.rebuild_plugins_menu(settings, plugins, shortcut_registry);
        }
    }

    /// Show per-plugin configuration dialog
    pub fn show_config(
        &mut self,
        plugins: &mut PluginManager,
        settings: &Rc<RefCell<AppSettings>>,
        shortcut_registry: &ShortcutRegistry,
        plugin_name: &str,
        theme_bg: (u8, u8, u8),
    ) {
        use crate::app::domain::settings::PluginConfig;
        use crate::ui::dialogs::plugin_config::show_plugin_config_dialog;

        let plugin = plugins
            .list_plugins()
            .iter()
            .find(|p| p.name == plugin_name);

        let Some(plugin) = plugin else {
            eprintln!("[plugins] Plugin not found: {}", plugin_name);
            return;
        };

        let current_config = settings
            .borrow()
            .plugin_configs
            .get(plugin_name)
            .cloned()
            .unwrap_or_default();

        let config_schema = plugin.config_schema.clone();
        if let Some(result) = show_plugin_config_dialog(
            plugin_name,
            &config_schema.params,
            &current_config,
            theme_bg,
        ) {
            let new_config = PluginConfig {
                params: result.params.clone(),
            };
            {
                let mut s = settings.borrow_mut();
                s.plugin_configs.insert(plugin_name.to_string(), new_config);
                let _ = s.save();
            }
            plugins.set_plugin_config(plugin_name, result.params);
            self.rebuild_plugins_menu(settings, plugins, shortcut_registry);
        }
    }

    /// Trigger a background check for plugin updates
    pub fn check_updates(sender: &Sender<Message>) {
        use crate::app::services::plugin_update_checker::check_for_plugin_updates;

        let sender = *sender;
        std::thread::spawn(move || match check_for_plugin_updates() {
            Ok(updates) => {
                sender.send(Message::PluginUpdatesChecked(updates));
            }
            Err(e) => {
                eprintln!("[plugin-update-checker] Error: {}", e);
                sender.send(Message::PluginUpdatesChecked(Vec::new()));
            }
        });
    }

    /// Handle the result of a plugin update check
    pub fn handle_updates_checked(
        settings: &Rc<RefCell<AppSettings>>,
        updates: &[crate::app::services::plugin_update_checker::PluginUpdateInfo],
    ) {
        {
            let mut s = settings.borrow_mut();
            s.last_plugin_update_check =
                crate::app::services::plugin_update_checker::current_timestamp();
            let _ = s.save_automatic();
        }

        if updates.is_empty() {
            eprintln!("[plugin-update-checker] All plugins are up to date");
        } else {
            eprintln!(
                "[plugin-update-checker] {} plugin update(s) available:",
                updates.len()
            );
            for update in updates {
                eprintln!(
                    "  - {} ({} -> {})",
                    update.plugin_name, update.installed_version, update.available_version
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::plugins::approval_key_for_dir;

    #[test]
    fn approvals_are_forgotten_on_uninstall() {
        let mut approvals = HashMap::new();
        for dir in ["python-lint", "other"] {
            approvals.insert(
                approval_key_for_dir(dir),
                PluginApprovals {
                    approved_commands: vec!["ruff".to_string()],
                    denied_commands: Vec::new(),
                },
            );
        }
        forget_uninstalled_approvals(
            &mut approvals,
            &[UninstalledPlugin {
                dir: "python-lint".to_string(),
                name: "Python Lint".to_string(),
            }],
        );
        let mut left: Vec<_> = approvals.keys().cloned().collect();
        left.sort();
        assert_eq!(
            left,
            vec![approval_key_for_dir("other")],
            "the uninstalled plugin's approvals were kept"
        );
    }

    /// T0177: a manual install's directory can differ from its name; the
    /// uninstall removes the plugin's own directory.
    #[test]
    fn uninstall_removes_the_plugins_own_directory() {
        let dir = tempfile::tempdir().unwrap();
        let plugin_dir = dir.path().join("my-tools");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(plugin_dir.join("init.lua"), "return {}").unwrap();
        let (deleted, errors) = apply_plugin_uninstalls(
            dir.path(),
            &[],
            &[UninstalledPlugin {
                dir: "my-tools".to_string(),
                name: "Python Lint".to_string(),
            }],
        );
        assert!(errors.is_empty(), "{errors:?}");
        assert!(
            !plugin_dir.exists(),
            "my-tools/ was not removed: {deleted:?}"
        );
    }

    /// T0177: only an install into the same directory cancels an
    /// uninstall. Uninstalling my-tools/ (named "Python Lint") and installing
    /// the official python-lint/ in the same dialog removes my-tools/.
    #[test]
    fn an_install_elsewhere_does_not_cancel_an_uninstall() {
        let dir = tempfile::tempdir().unwrap();
        let plugin_dir = dir.path().join("my-tools");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        let (_, errors) = apply_plugin_uninstalls(
            dir.path(),
            &["python-lint".to_string()],
            &[UninstalledPlugin {
                dir: "my-tools".to_string(),
                name: "Python Lint".to_string(),
            }],
        );
        assert!(errors.is_empty(), "{errors:?}");
        assert!(!plugin_dir.exists(), "my-tools/ was kept");
    }
}
