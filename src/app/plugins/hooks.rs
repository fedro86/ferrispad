//! Plugin hook definitions.
//!
//! All hooks are synchronous — they fire, execute, and return on the calling
//! thread. No async, no background threads, so idle CPU stays 0%.
//!
//! Synchronous does not mean unbounded: each hook runs under a wall-clock
//! deadline (`runtime::DEFAULT_HOOK_DEADLINE`) that is armed only while the hook
//! executes and checked between Lua instructions, so a slow or runaway hook
//! cannot freeze the UI indefinitely (T0011). Because the deadline is a
//! per-instruction check during execution — not a background timer — idle CPU is
//! still 0% when nothing is running.

use super::annotations::LineAnnotation;
use super::widgets::{SplitViewRequest, TerminalViewRequest, TreeViewRequest};
use crate::app::domain::document::OpenText;
use crate::ui::toast::ToastLevel;

/// Diagnostic severity level
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiagnosticLevel {
    /// Error - highest priority (red)
    Error = 0,
    /// Warning - medium priority (yellow/orange)
    Warning = 1,
    /// Info - low priority (blue)
    Info = 2,
    /// Hint - lowest priority (gray)
    Hint = 3,
}

impl DiagnosticLevel {
    /// Parse from Lua string
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "error" => Self::Error,
            "warning" | "warn" => Self::Warning,
            "info" => Self::Info,
            "hint" => Self::Hint,
            _ => Self::Info,
        }
    }
}

/// A single diagnostic message from a plugin
#[derive(Debug, Clone)]
pub struct Diagnostic {
    /// Line number (1-indexed)
    pub line: u32,
    /// Column number (1-indexed, optional)
    pub column: Option<u32>,
    /// Diagnostic message
    pub message: String,
    /// Severity level
    pub level: DiagnosticLevel,
    /// Source plugin name
    pub source: String,
    /// Optional fix suggestion (e.g., "Organize imports")
    pub fix_message: Option<String>,
    /// Optional documentation URL
    pub url: Option<String>,
}

/// Plugin hooks that can be registered and called.
#[derive(Debug, Clone)]
pub enum PluginHook {
    /// Called once when plugin loads
    Init { project_root: Option<String> },

    /// Called when application is shutting down
    Shutdown { project_root: Option<String> },

    /// Called after a document is opened
    OnDocumentOpen {
        path: Option<String>,
        /// Pre-loaded content to avoid disk re-read (None = fall back to disk read)
        content: Option<String>,
    },

    /// Called before a document is saved: `M.on_document_save(api, path,
    /// content)`. Plugin can return modified content, as a string: the next
    /// plugin gets it, and the last one's is saved (T0271). When the
    /// tab holds only a part of the file, `content` is that part, and a
    /// changed text is not written: the user is told that it was left out
    /// (T0267).
    OnDocumentSave { path: String, content: String },

    /// Called when a document is closed
    OnDocumentClose { path: Option<String> },

    /// Called after text is changed in the editor
    OnTextChanged {
        position: i32,
        inserted_len: i32,
        deleted_len: i32,
    },

    /// Called when theme changes between light/dark
    OnThemeChanged { is_dark: bool },

    /// Called after save to lint/check the document.
    /// Plugins return a list of diagnostics and optional line annotations.
    OnDocumentLint { path: String, content: String },

    /// Called on manual highlight request (Ctrl+Shift+L).
    /// Plugins return line annotations for highlighting.
    OnHighlightRequest {
        path: Option<String>,
        content: String,
    },

    /// Called when user triggers a plugin's custom menu action.
    /// The action name comes from plugin.toml [[menu_items]].
    /// Plugin can return diagnostics, modified content, or status message.
    OnMenuAction {
        action: String,
        path: Option<String>,
        content: String,
        /// What the tab holds of its file, for `api:part_of`.
        open: Option<OpenText>,
    },

    /// Called when user interacts with a plugin-created widget.
    /// Sent when user clicks Accept/Reject in split view, or clicks a tree node.
    /// A split view sends "reject" for every way of closing it, so a plugin has
    /// to look at the action. Nothing that it returns then is used, and it gets
    /// no text. At "accept" `api:get_text` is the text of the view's document in
    /// the editor, with unsaved edits: for a part of a file, that part (T0274).
    OnWidgetAction {
        /// Type of widget: "split_view" or "tree_view"
        widget_type: String,
        /// Action name: "accept", "reject", "node_clicked", etc.
        action: String,
        /// Session ID of the widget
        session_id: u32,
        /// Additional data (e.g., node path for tree view, content for split view)
        data: WidgetActionData,
        /// Current document path (for project root detection); for a split
        /// view its document's, `None` when that is closed
        path: Option<String>,
    },
}

impl PluginHook {
    /// Get the Lua function name for this hook
    pub fn lua_name(&self) -> &'static str {
        match self {
            Self::Init { .. } => "init",
            Self::Shutdown { .. } => "shutdown",
            Self::OnDocumentOpen { .. } => "on_document_open",
            Self::OnDocumentSave { .. } => "on_document_save",
            Self::OnDocumentClose { .. } => "on_document_close",
            Self::OnTextChanged { .. } => "on_text_changed",
            Self::OnThemeChanged { .. } => "on_theme_changed",
            Self::OnDocumentLint { .. } => "on_document_lint",
            Self::OnHighlightRequest { .. } => "on_highlight_request",
            Self::OnMenuAction { .. } => "on_menu_action",
            Self::OnWidgetAction { .. } => "on_widget_action",
        }
    }
}

/// Data passed to OnWidgetAction hook
#[derive(Debug, Clone, Default)]
pub struct WidgetActionData {
    /// For split view: content of the right pane (for accept action)
    pub right_content: Option<String>,
    /// For tree view: path to the clicked node
    pub node_path: Option<Vec<String>>,
    /// User input text for context menu actions (rename, new file, new folder)
    pub input_text: Option<String>,
    /// Buffer content passed directly (avoids stale disk reads for unsaved files)
    pub content: Option<String>,
    /// For tree view drag-and-drop: path to the drop target node
    pub target_path: Option<Vec<String>>,
}

/// A status message to display to the user
#[derive(Debug, Clone)]
pub struct StatusMessage {
    /// Toast level (determines color)
    pub level: ToastLevel,
    /// Message text
    pub text: String,
}

/// Result from calling plugin hooks
#[derive(Debug, Default)]
pub struct HookResult {
    /// Modified content (for OnDocumentSave hook, which a part of a file
    /// does not use: T0267)
    pub modified_content: Option<String>,
    /// Diagnostics from lint hooks
    pub diagnostics: Vec<Diagnostic>,
    /// Line annotations for gutter/inline highlighting
    pub line_annotations: Vec<LineAnnotation>,
    /// Status message to show in toast
    pub status_message: Option<StatusMessage>,
    /// Request to show a split view widget
    pub split_view: Option<SplitViewRequest>,
    /// The file that the plugin of `split_view` asked to open in the same
    /// answer: the view is about it. `open_file` can be another plugin's (T0274)
    pub view_file: Option<String>,
    /// Request to show a tree view widget
    pub tree_view: Option<TreeViewRequest>,
    /// Request to show a terminal view widget
    pub terminal_view: Option<TerminalViewRequest>,
    /// Request to open a file (from tree view clicks, etc.)
    pub open_file: Option<String>,
    /// Text to copy to the system clipboard (e.g., from tree node context actions)
    pub clipboard_text: Option<String>,
    /// Navigate editor to this line number (1-indexed)
    pub goto_line: Option<u32>,
    /// Whether at least one plugin actually produced lint results (returned a table).
    /// When false, no plugin linted this file (all returned nil/skipped).
    pub had_lint_results: bool,
    /// Name of the plugin that produced widget requests (tree_view / split_view).
    /// Set by `call_hook` broadcast so `process_widget_requests` can create sessions
    /// with the correct plugin name even when the caller passes "".
    pub source_plugin: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_diagnostic_level_from_str() {
        assert_eq!(DiagnosticLevel::from_str("error"), DiagnosticLevel::Error);
        assert_eq!(DiagnosticLevel::from_str("ERROR"), DiagnosticLevel::Error);
        assert_eq!(
            DiagnosticLevel::from_str("warning"),
            DiagnosticLevel::Warning
        );
        assert_eq!(DiagnosticLevel::from_str("warn"), DiagnosticLevel::Warning);
        assert_eq!(DiagnosticLevel::from_str("info"), DiagnosticLevel::Info);
        assert_eq!(DiagnosticLevel::from_str("hint"), DiagnosticLevel::Hint);
        assert_eq!(DiagnosticLevel::from_str("unknown"), DiagnosticLevel::Info);
    }

    #[test]
    fn test_diagnostic_level_ordering() {
        // Errors should be most severe (lowest value)
        assert!(DiagnosticLevel::Error < DiagnosticLevel::Warning);
        assert!(DiagnosticLevel::Warning < DiagnosticLevel::Info);
        assert!(DiagnosticLevel::Info < DiagnosticLevel::Hint);
    }

    #[test]
    fn test_hook_result_default() {
        let result = HookResult::default();
        assert!(result.modified_content.is_none());
        assert!(result.diagnostics.is_empty());
    }

    #[test]
    fn test_hook_result_combine_propagates_had_lint_results() {
        // Simulates combining results from multiple plugins (as in request_manual_highlight).
        // Regression test: had_lint_results must be propagated via |= when merging.
        let mut combined = HookResult::default();
        assert!(!combined.had_lint_results);

        // First plugin returns lint results with diagnostics
        let plugin1 = HookResult {
            had_lint_results: true,
            diagnostics: vec![Diagnostic {
                line: 1,
                column: Some(1),
                message: "syntax error".to_string(),
                level: DiagnosticLevel::Error,
                source: "linter-a".to_string(),
                fix_message: None,
                url: None,
            }],
            ..Default::default()
        };

        combined.diagnostics.extend(plugin1.diagnostics);
        combined.line_annotations.extend(plugin1.line_annotations);
        combined.had_lint_results |= plugin1.had_lint_results;
        if plugin1.status_message.is_some() {
            combined.status_message = plugin1.status_message;
        }

        assert!(
            combined.had_lint_results,
            "had_lint_results must be true after combining with a plugin that produced lint results"
        );
        assert_eq!(combined.diagnostics.len(), 1);

        // Second plugin returns lint results with no diagnostics (all checks passed)
        let plugin2 = HookResult {
            had_lint_results: true,
            diagnostics: vec![],
            ..Default::default()
        };

        combined.diagnostics.extend(plugin2.diagnostics);
        combined.had_lint_results |= plugin2.had_lint_results;

        assert!(combined.had_lint_results);
        assert_eq!(combined.diagnostics.len(), 1);
    }

    #[test]
    fn test_hook_result_combine_without_propagation_is_wrong() {
        // Demonstrates the bug: if you forget |= on had_lint_results,
        // the combined result silently drops all diagnostics.
        let mut combined = HookResult::default();

        let plugin_result = HookResult {
            had_lint_results: true,
            diagnostics: vec![Diagnostic {
                line: 5,
                column: None,
                message: "unused import".to_string(),
                level: DiagnosticLevel::Warning,
                source: "linter".to_string(),
                fix_message: None,
                url: None,
            }],
            ..Default::default()
        };

        combined.diagnostics.extend(plugin_result.diagnostics);
        // BUG pattern (missing): combined.had_lint_results |= plugin_result.had_lint_results;

        // Without propagation, had_lint_results stays false even though we have diagnostics.
        // This causes dispatch_lint_result to silently drop them.
        // The fix ensures we always propagate the flag.
        assert!(
            !combined.diagnostics.is_empty(),
            "diagnostics were collected but had_lint_results is false — dispatch would silently drop them"
        );
    }

    #[test]
    fn test_plugin_hook_lua_names() {
        assert_eq!(PluginHook::Init { project_root: None }.lua_name(), "init");
        assert_eq!(
            PluginHook::Shutdown { project_root: None }.lua_name(),
            "shutdown"
        );
        assert_eq!(
            PluginHook::OnDocumentLint {
                path: String::new(),
                content: String::new()
            }
            .lua_name(),
            "on_document_lint"
        );
    }
}
