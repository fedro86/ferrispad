//! Widget controller — manages tree view and split view lifecycle.
//!
//! Extracted from AppState to isolate widget management from core coordination.

use fltk::app::Sender;

use super::highlight::HighlightController;
use super::hook_dispatch::{self, HookContext, process_widget_requests};
use super::tabs::TabManager;
use super::view::ViewController;
use crate::app::domain::document::{Document, DocumentId, ViewedDocument};
use crate::app::domain::messages::Message;
use crate::app::infrastructure::buffer::buffer_text_no_leak;
use crate::app::infrastructure::defer::defer_send;
use crate::app::plugins::{HookResult, PluginHook, PluginManager, WidgetActionData, WidgetManager};
use crate::ui::split_panel::SplitPanel;
use crate::ui::theme::{PanelTheme, Themeable};
use crate::ui::toast::ToastLevel;
use crate::ui::tree_panel::TreePanel;

/// Look up a plugin's approved commands by name.
fn approved_commands_for(plugins: &PluginManager, name: &str) -> Vec<String> {
    plugins
        .list_plugins()
        .iter()
        .find(|p| p.name == name)
        .map(|p| p.approved_commands.clone())
        .unwrap_or_default()
}

pub struct WidgetController {
    pub widget_manager: WidgetManager,
    /// Whether the tree view is logically active (opened and not user-closed).
    /// Stays true when the tree is hidden for a non-tree-view file type.
    pub tree_view_active: bool,
    sender: Sender<Message>,
}

#[allow(clippy::too_many_arguments)]
impl WidgetController {
    pub fn new(sender: Sender<Message>) -> Self {
        Self {
            widget_manager: WidgetManager::new(),
            tree_view_active: false,
            sender,
        }
    }

    /// Show a split view panel from a plugin request.
    pub fn show_split_view(
        &self,
        session_id: u32,
        _plugin_name: &str,
        request: &crate::app::plugins::SplitViewRequest,
        split_panel: &mut SplitPanel,
        highlight: &mut HighlightController,
        view: &mut ViewController,
        tab_manager: &TabManager,
        settings: &crate::app::domain::settings::AppSettings,
    ) {
        split_panel.apply_theme(PanelTheme {
            is_dark: view.dark_mode,
            bg: highlight.highlighter().theme_background(),
        });

        // Get syntax name from active document
        let syntax_name = tab_manager.active_doc().and_then(|d| d.syntax_name.clone());

        let font = settings.current_font();
        // The panes are editor panes: at the view zoom (T0219).
        let font_size =
            crate::app::domain::zoom::zoomed_size(settings.font_size_clamped(), view.zoom_percent);

        // Its line numbers at the zoom too, before the gutters are sized.
        split_panel.set_zoom(font, font_size, view.zoom_percent);
        split_panel.show_request(session_id, request, syntax_name);
        self.color_split_view(split_panel, highlight);
    }

    /// Color the split view's text in the highlighter's theme, when it opens
    /// and at every theme change (T0255). It highlights the text again: a
    /// style char stands for a color of one theme, and two kinds of token
    /// that share a color there can differ in the next theme.
    pub fn color_split_view(
        &self,
        split_panel: &mut SplitPanel,
        highlight: &mut HighlightController,
    ) {
        let (syntax_name, texts) = split_panel.texts();
        let syntax =
            texts.map(|text| syntax_name.map(|name| highlight.highlight_full(&text, name)));
        let style_table = highlight.style_table();
        split_panel.color_text(
            syntax.each_ref().map(Option::as_ref),
            &style_table,
            highlight.highlighter().theme_background(),
            highlight.highlighter().theme_foreground(),
        );
    }

    /// Hide the split view panel.
    pub fn hide_split_view(&mut self, session_id: u32, split_panel: &mut SplitPanel) {
        if split_panel.session_id() == Some(session_id) {
            split_panel.hide();
        }
        self.widget_manager.remove_session(session_id);
    }

    /// Accept in a plugin's split view: the plugin is told, and the view
    /// closes. The text to put in the document that the view was opened for,
    /// if the plugin returns one (T0274).
    pub fn handle_split_view_accept(
        &mut self,
        session_id: u32,
        split_panel: &mut SplitPanel,
        plugins: &PluginManager,
        tab_manager: &TabManager,
    ) -> Option<(DocumentId, String)> {
        let about = self.widget_manager.get_session(session_id)?.document;
        let doc = about.and_then(|about| tab_manager.viewed_doc(about));
        let closed = about.is_some() && doc.is_none();
        // Nothing is asked of the plugin for a document that is closed.
        let content = (!closed)
            .then(|| self.tell_split_view(session_id, "accept", split_panel, plugins, tab_manager))
            .flatten()
            .and_then(|result| result.modified_content);
        self.hide_split_view(session_id, split_panel);

        let text = match (doc, content) {
            (Some(doc), Some(content)) => doc.text_from_plugin(content).map(|text| (doc.id, text)),
            // Short, so that the narrowest window shows it whole.
            (None, content) if closed || content.is_some() => {
                Err("Not changed: its document is not open".to_string())
            }
            _ => return None,
        };
        text.map_err(|why| {
            self.sender
                .send(Message::ToastShow(ToastLevel::Warning, why));
        })
        .ok()
    }

    /// Reject in a plugin's split view: the plugin is told, and the view
    /// closes. No text that it returns is used: the user refused the change.
    pub fn handle_split_view_reject(
        &mut self,
        session_id: u32,
        split_panel: &mut SplitPanel,
        plugins: &PluginManager,
        tab_manager: &TabManager,
    ) {
        self.tell_split_view(session_id, "reject", split_panel, plugins, tab_manager);
        self.hide_split_view(session_id, split_panel);
    }

    /// Tells the plugin what the user did in its split view, with the path
    /// that the view's document has now.
    fn tell_split_view(
        &self,
        session_id: u32,
        action: &str,
        split_panel: &SplitPanel,
        plugins: &PluginManager,
        tab_manager: &TabManager,
    ) -> Option<HookResult> {
        let session = self.widget_manager.get_session(session_id)?;
        let doc = session
            .document
            .and_then(|about| tab_manager.viewed_doc(about));
        plugins.call_hook_on_plugin(
            &session.plugin_name,
            PluginHook::OnWidgetAction {
                widget_type: "split_view".to_string(),
                action: action.to_string(),
                session_id,
                data: WidgetActionData {
                    right_content: Some(split_panel.right_content()),
                    ..WidgetActionData::default()
                },
                path: doc.and_then(|d| d.file_path.clone()),
            },
        )
    }

    /// Show a tree view panel from a plugin request.
    pub fn show_tree_view(
        &mut self,
        session_id: u32,
        plugin_name: &str,
        request: &crate::app::plugins::TreeViewRequest,
        tree_panel: &mut TreePanel,
        highlight: &HighlightController,
        view: &mut ViewController,
        tab_manager: &mut TabManager,
    ) {
        let theme_bg = highlight.highlighter().theme_background();
        tree_panel.apply_theme(PanelTheme {
            is_dark: view.dark_mode,
            bg: theme_bg,
        });

        // If YAML content is provided, parse it into a tree
        let final_request = if let (Some(yaml_content), None) =
            (request.yaml_content.as_ref(), request.root.as_ref())
        {
            let root =
                crate::app::services::yaml_parser::parse_yaml_to_tree(yaml_content, &request.title);
            crate::app::plugins::TreeViewRequest {
                title: request.title.clone(),
                root: Some(root),
                yaml_content: None,
                on_click_action: request.on_click_action.clone(),
                expand_depth: request.expand_depth,
                click_mode: request.click_mode,
                context_path: request.context_path.clone(),
                context_menu: request.context_menu.clone(),
                persistent: request.persistent,
            }
        } else {
            request.clone()
        };

        // Cache the parsed tree on the active document for instant tab-switch
        if let Some(doc) = tab_manager.active_doc_mut() {
            doc.cached_tree = Some((plugin_name.to_string(), final_request.clone()));
        }

        self.tree_view_active = true;
        tree_panel.show_request(session_id, &final_request);
    }

    /// Hide the tree view panel.
    pub fn hide_tree_view(&mut self, session_id: u32, tree_panel: &mut TreePanel) {
        tree_panel.hide();
        self.widget_manager.remove_session(session_id);

        // session_id 0 = system hide (file type mismatch), keep tree_view_active true
        // session_id > 0 = user clicked X, deactivate tree view
        if session_id > 0 {
            self.tree_view_active = false;
        }
    }

    /// Handle tree view node click.
    pub fn handle_tree_view_node_click(
        &mut self,
        session_id: u32,
        node_path: Vec<String>,
        plugins: &mut PluginManager,
        tab_manager: &mut TabManager,
        view: &mut ViewController,
    ) {
        let session = match self.widget_manager.get_session(session_id) {
            Some(s) => s.clone(),
            None => return,
        };

        let plugin_name = session.plugin_name.clone();

        let current_path = tab_manager.active_doc().and_then(|d| d.file_path.clone());

        let buffer_content = tab_manager
            .active_doc()
            .map(|d| buffer_text_no_leak(&d.buffer))
            .unwrap_or_default();

        let result = plugins.call_hook_on_plugin(
            &plugin_name,
            PluginHook::OnWidgetAction {
                widget_type: "tree_view".to_string(),
                action: "node_clicked".to_string(),
                session_id,
                data: WidgetActionData {
                    right_content: None,
                    node_path: Some(node_path),
                    input_text: None,
                    content: Some(buffer_content),
                    target_path: None,
                },
                path: current_path,
            },
        );

        if let Some(result) = result {
            let approved = approved_commands_for(plugins, &plugin_name);
            process_widget_requests(
                &result,
                &plugin_name,
                &approved,
                tab_manager.active_doc().map(Document::viewed),
                &mut self.widget_manager,
                self.sender,
            );
            let mut ctx = HookContext {
                tab_manager,
                view,
                widget_manager: &mut self.widget_manager,
                sender: self.sender,
                approved_commands: approved,
            };
            hook_dispatch::dispatch_hook_result(result, &plugin_name, &mut ctx, Default::default());
        }
    }

    /// Handle lazy-load expansion: a node with a placeholder child was expanded.
    pub fn handle_tree_view_node_expanded(
        &mut self,
        session_id: u32,
        node_path: Vec<String>,
        plugins: &mut PluginManager,
        tab_manager: &mut TabManager,
        view: &mut ViewController,
    ) {
        let session = match self.widget_manager.get_session(session_id) {
            Some(s) => s.clone(),
            None => return,
        };

        let plugin_name = session.plugin_name.clone();
        let current_path = tab_manager.active_doc().and_then(|d| d.file_path.clone());
        let buffer_content = tab_manager
            .active_doc()
            .map(|d| buffer_text_no_leak(&d.buffer))
            .unwrap_or_default();

        let result = plugins.call_hook_on_plugin(
            &plugin_name,
            PluginHook::OnWidgetAction {
                widget_type: "tree_view".to_string(),
                action: "node_expanded".to_string(),
                session_id,
                data: WidgetActionData {
                    right_content: None,
                    node_path: Some(node_path),
                    input_text: None,
                    content: Some(buffer_content),
                    target_path: None,
                },
                path: current_path,
            },
        );

        if let Some(result) = result {
            let approved = approved_commands_for(plugins, &plugin_name);
            process_widget_requests(
                &result,
                &plugin_name,
                &approved,
                tab_manager.active_doc().map(Document::viewed),
                &mut self.widget_manager,
                self.sender,
            );
            let mut ctx = HookContext {
                tab_manager,
                view,
                widget_manager: &mut self.widget_manager,
                sender: self.sender,
                approved_commands: approved,
            };
            hook_dispatch::dispatch_hook_result(result, &plugin_name, &mut ctx, Default::default());
        }
    }

    /// Handle tree view context menu action (new file, rename, delete, etc.).
    pub fn handle_tree_view_context_action(
        &mut self,
        session_id: u32,
        action: String,
        node_path: Vec<String>,
        input_text: Option<String>,
        target_path: Option<Vec<String>>,
        plugins: &mut PluginManager,
        tab_manager: &mut TabManager,
        view: &mut ViewController,
    ) {
        let session = match self.widget_manager.get_session(session_id) {
            Some(s) => s.clone(),
            None => return,
        };

        let plugin_name = session.plugin_name.clone();

        let current_path = tab_manager.active_doc().and_then(|d| d.file_path.clone());

        let result = plugins.call_hook_on_plugin(
            &plugin_name,
            PluginHook::OnWidgetAction {
                widget_type: "tree_view".to_string(),
                action,
                session_id,
                data: WidgetActionData {
                    right_content: None,
                    node_path: Some(node_path),
                    input_text,
                    content: None,
                    target_path,
                },
                path: current_path,
            },
        );

        if let Some(result) = result {
            let approved = approved_commands_for(plugins, &plugin_name);
            process_widget_requests(
                &result,
                &plugin_name,
                &approved,
                tab_manager.active_doc().map(Document::viewed),
                &mut self.widget_manager,
                self.sender,
            );
            let mut ctx = HookContext {
                tab_manager,
                view,
                widget_manager: &mut self.widget_manager,
                sender: self.sender,
                approved_commands: approved,
            };
            hook_dispatch::dispatch_hook_result(result, &plugin_name, &mut ctx, Default::default());
        }
    }

    /// Handle a plugin's custom menu action.
    pub fn handle_plugin_menu_action(
        &mut self,
        plugin_name: &str,
        action: &str,
        plugins: &mut PluginManager,
        tab_manager: &mut TabManager,
        view: &mut ViewController,
    ) {
        // If any tree view is already open, remove it so process_widget_requests
        // will create a fresh one (refresh, not toggle off).
        if let Some(existing_id) = self.widget_manager.any_tree_view_session() {
            let is_persistent = self
                .widget_manager
                .get_session(existing_id)
                .is_some_and(|s| s.persistent);
            if !is_persistent {
                self.sender.send(Message::TreeViewHide(existing_id));
            }
        }

        // Get current document info for the hook
        let path = tab_manager
            .active_doc()
            .and_then(|d| d.file_path.as_ref().cloned());
        let content = tab_manager
            .active_doc()
            .map(|d| buffer_text_no_leak(&d.buffer))
            .unwrap_or_default();
        let hook = PluginHook::OnMenuAction {
            action: action.to_string(),
            path,
            content,
            open: tab_manager.active_doc().map(|d| d.open_text()),
        };

        let result = plugins.call_hook_on_plugin(plugin_name, hook);

        if let Some(result) = result {
            eprintln!(
                "[debug:menu] hook returned: split_view={}, tree_view={}, status_msg={:?}, modified_content={}",
                result.split_view.is_some(),
                result.tree_view.is_some(),
                result.status_message.as_ref().map(|m| &m.text),
                result.modified_content.is_some(),
            );

            let approved = approved_commands_for(plugins, plugin_name);
            process_widget_requests(
                &result,
                plugin_name,
                &approved,
                tab_manager.active_doc().map(Document::viewed),
                &mut self.widget_manager,
                self.sender,
            );
            let mut ctx = HookContext {
                tab_manager,
                view,
                widget_manager: &mut self.widget_manager,
                sender: self.sender,
                approved_commands: approved,
            };
            hook_dispatch::dispatch_hook_result(result, plugin_name, &mut ctx, Default::default());
        } else {
            eprintln!(
                "[plugins] Plugin '{}' not found or not enabled for action '{}'",
                plugin_name, action
            );
        }
    }

    /// Refresh the tree view panel for the current active document.
    pub fn refresh_tree_view_for_active_doc(&mut self, tab_manager: &TabManager) {
        // Handle persistent + non-persistent coexistence
        if let Some(persistent_id) = self.widget_manager.persistent_tree_session() {
            if let Some(non_persistent_id) = self.widget_manager.non_persistent_tree_session() {
                self.widget_manager.remove_session(non_persistent_id);
                self.widget_manager.remove_session(persistent_id);
                let path = tab_manager
                    .active_doc()
                    .and_then(|doc| doc.file_path.clone());
                self.sender.send(Message::TreeViewLoading);
                defer_send(
                    self.sender,
                    0.0,
                    Message::DeferredTreeRefresh {
                        path,
                        content: String::new(),
                    },
                );
                return;
            }
            // Only persistent, no overlay — nothing to do
            return;
        }

        let existing_id = self.widget_manager.any_tree_view_session();

        // If active doc has a cached tree, show it
        if self.tree_view_active
            && let Some((cached_plugin, cached_request)) = tab_manager
                .active_doc()
                .and_then(|doc| doc.cached_tree.clone())
        {
            if let Some(id) = existing_id {
                self.widget_manager.remove_session(id);
            }
            let persistent = cached_request.persistent;
            let new_id = self
                .widget_manager
                .create_tree_view_session(&cached_plugin, persistent);
            self.sender.send(Message::TreeViewShow {
                session_id: new_id,
                plugin_name: cached_plugin,
                request: cached_request,
            });
            return;
        }

        // No cached tree — need an existing session to proceed
        let existing_id = match existing_id {
            Some(id) => id,
            None => {
                if self.tree_view_active {
                    let path = tab_manager
                        .active_doc()
                        .and_then(|doc| doc.file_path.clone());
                    self.sender.send(Message::TreeViewLoading);
                    defer_send(
                        self.sender,
                        0.0,
                        Message::DeferredTreeRefresh {
                            path,
                            content: String::new(),
                        },
                    );
                }
                return;
            }
        };

        // Cache miss: defer to avoid blocking tab switch
        let path = tab_manager
            .active_doc()
            .and_then(|doc| doc.file_path.clone());
        self.widget_manager.remove_session(existing_id);
        self.sender.send(Message::TreeViewLoading);
        defer_send(
            self.sender,
            0.0,
            Message::DeferredTreeRefresh {
                path,
                content: String::new(),
            },
        );
    }

    /// Process widget requests from a hook result (convenience wrapper).
    pub fn process_widget_requests(
        &mut self,
        result: &HookResult,
        plugin_name: &str,
        approved_commands: &[String],
        document: Option<ViewedDocument>,
    ) {
        process_widget_requests(
            result,
            plugin_name,
            approved_commands,
            document,
            &mut self.widget_manager,
            self.sender,
        );
    }
}
