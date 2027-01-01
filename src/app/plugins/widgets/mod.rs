//! Widget API for plugins.
//!
//! Provides a way for plugins to create and manage UI widgets such as:
//! - Split views for diffs and suggestions
//! - Tree views for file browsers and YAML viewers
//!
//! ## Architecture
//!
//! Plugins return widget requests in their HookResult. The WidgetManager
//! creates and tracks widget sessions. User interactions with widgets
//! are sent back to plugins via the OnWidgetAction hook.

pub mod split_view;
pub mod terminal_view;
pub mod tree_view;

pub use split_view::{
    HighlightColor, IntralineSpan, LineHighlight, SplitDisplayMode, SplitPane, SplitViewAction,
    SplitViewRequest,
};
pub use terminal_view::TerminalViewRequest;
pub use tree_view::{ContextMenuItem, ContextMenuTarget, TreeClickMode, TreeNode, TreeViewRequest};

use crate::app::domain::document::ViewedDocument;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};

/// Global session ID counter
static NEXT_SESSION_ID: AtomicU32 = AtomicU32::new(1);

/// Generate a unique session ID for a widget
pub fn next_session_id() -> u32 {
    NEXT_SESSION_ID.fetch_add(1, Ordering::SeqCst)
}

/// A widget session tracks an active widget created by a plugin
#[derive(Debug, Clone)]
pub struct WidgetSession {
    /// Unique session ID
    pub id: u32,
    /// Name of the plugin that created this widget
    pub plugin_name: String,
    /// Type of widget
    pub widget_type: WidgetType,
    /// If true, this session persists across tab switches (e.g., file explorer)
    pub persistent: bool,
    /// The document that a split view was opened for (T0274)
    pub document: Option<ViewedDocument>,
    /// The file that a split view is about, until it is open: the answer that
    /// has the view asked to open it too
    pub opens: Option<String>,
}

/// Type of widget being managed
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WidgetType {
    SplitView,
    TreeView,
    TerminalView,
}

/// Manages widget sessions created by plugins
#[derive(Debug, Default)]
pub struct WidgetManager {
    /// Active sessions by ID
    sessions: HashMap<u32, WidgetSession>,
}

impl WidgetManager {
    /// Create a new widget manager
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
        }
    }

    /// Create a new split view session, about `document`
    pub fn create_split_view_session(
        &mut self,
        plugin_name: &str,
        document: Option<ViewedDocument>,
    ) -> u32 {
        let id = next_session_id();
        self.sessions.insert(
            id,
            WidgetSession {
                id,
                plugin_name: plugin_name.to_string(),
                widget_type: WidgetType::SplitView,
                persistent: false,
                document,
                opens: None,
            },
        );
        id
    }

    /// A split view is about the file at `path`, and about no document as
    /// long as that is not open.
    pub fn wait_for_file(&mut self, id: u32, path: &str) {
        if let Some(session) = self.sessions.get_mut(&id) {
            session.document = None;
            session.opens = Some(path.to_string());
        }
    }

    /// The file at `path` is open as `document`, for the views that wait for it.
    pub fn file_opened(&mut self, path: &str, document: ViewedDocument) {
        for session in self.sessions.values_mut() {
            if session.opens.as_deref() == Some(path) {
                session.opens = None;
                session.document = Some(document);
            }
        }
    }

    /// Create a new tree view session
    pub fn create_tree_view_session(&mut self, plugin_name: &str, persistent: bool) -> u32 {
        let id = next_session_id();
        self.sessions.insert(
            id,
            WidgetSession {
                id,
                plugin_name: plugin_name.to_string(),
                widget_type: WidgetType::TreeView,
                persistent,
                document: None,
                opens: None,
            },
        );
        id
    }

    /// Create a new terminal view session
    pub fn create_terminal_view_session(&mut self, plugin_name: &str, persistent: bool) -> u32 {
        let id = next_session_id();
        self.sessions.insert(
            id,
            WidgetSession {
                id,
                plugin_name: plugin_name.to_string(),
                widget_type: WidgetType::TerminalView,
                persistent,
                document: None,
                opens: None,
            },
        );
        id
    }

    /// Get a session by ID
    pub fn get_session(&self, id: u32) -> Option<&WidgetSession> {
        self.sessions.get(&id)
    }

    /// Remove a session
    pub fn remove_session(&mut self, id: u32) -> Option<WidgetSession> {
        self.sessions.remove(&id)
    }

    /// Check if a session exists
    pub fn has_session(&self, id: u32) -> bool {
        self.sessions.contains_key(&id)
    }

    /// Get all active sessions for a plugin
    #[allow(dead_code)]
    pub fn sessions_for_plugin(&self, plugin_name: &str) -> Vec<&WidgetSession> {
        self.sessions
            .values()
            .filter(|s| s.plugin_name == plugin_name)
            .collect()
    }

    /// Remove all sessions for a plugin (called when plugin is disabled/reloaded)
    pub fn clear_plugin_sessions(&mut self, plugin_name: &str) {
        self.sessions.retain(|_, s| s.plugin_name != plugin_name);
    }

    /// Find any active tree view session and return its ID.
    /// Used for toggle behavior (show/hide on repeated menu action).
    pub fn any_tree_view_session(&self) -> Option<u32> {
        self.sessions
            .values()
            .find(|s| s.widget_type == WidgetType::TreeView)
            .map(|s| s.id)
    }

    /// Find a persistent tree view session (e.g., file explorer).
    pub fn persistent_tree_session(&self) -> Option<u32> {
        self.sessions
            .values()
            .find(|s| s.widget_type == WidgetType::TreeView && s.persistent)
            .map(|s| s.id)
    }

    /// Find any active terminal view session and return its ID.
    pub fn any_terminal_view_session(&self) -> Option<u32> {
        self.sessions
            .values()
            .find(|s| s.widget_type == WidgetType::TerminalView)
            .map(|s| s.id)
    }

    /// Find a non-persistent tree view session (e.g., YAML viewer overlay).
    pub fn non_persistent_tree_session(&self) -> Option<u32> {
        self.sessions
            .values()
            .find(|s| s.widget_type == WidgetType::TreeView && !s.persistent)
            .map(|s| s.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_session_id_generation() {
        let id1 = next_session_id();
        let id2 = next_session_id();
        assert!(id2 > id1);
    }

    #[test]
    fn test_widget_manager() {
        let mut manager = WidgetManager::new();

        let split_id = manager.create_split_view_session("test-plugin", None);
        let tree_id = manager.create_tree_view_session("test-plugin", false);

        assert!(manager.has_session(split_id));
        assert!(manager.has_session(tree_id));

        let session = manager.get_session(split_id).unwrap();
        assert_eq!(session.plugin_name, "test-plugin");
        assert_eq!(session.widget_type, WidgetType::SplitView);

        let sessions = manager.sessions_for_plugin("test-plugin");
        assert_eq!(sessions.len(), 2);

        manager.remove_session(split_id);
        assert!(!manager.has_session(split_id));
        assert!(manager.has_session(tree_id));
    }

    #[test]
    fn test_clear_plugin_sessions() {
        let mut manager = WidgetManager::new();

        manager.create_split_view_session("plugin-a", None);
        manager.create_tree_view_session("plugin-a", false);
        manager.create_split_view_session("plugin-b", None);

        manager.clear_plugin_sessions("plugin-a");

        assert_eq!(manager.sessions_for_plugin("plugin-a").len(), 0);
        assert_eq!(manager.sessions_for_plugin("plugin-b").len(), 1);
    }
}
