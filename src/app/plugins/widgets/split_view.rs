//! Split view widget types for plugin API.
//!
//! Allows plugins to display side-by-side content views, useful for:
//! - Git diffs (original vs modified)
//! - AI suggestions (current vs suggested)
//! - File comparisons

use serde::{Deserialize, Serialize};

use crate::app::plugins::Truncated;

/// How the split view is displayed: as a panel below the editor or as a full tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplitDisplayMode {
    /// Panel mode: split panel appears below the editor (default)
    #[default]
    Panel,
    /// Tab mode: split panel fills the entire editor area, accessible via a tab
    Tab,
}

/// A request to show a split view, returned from plugin hooks
#[derive(Debug, Clone, Default)]
pub struct SplitViewRequest {
    /// Title shown in the split view header
    pub title: String,
    /// Left pane content and settings
    pub left: SplitPane,
    /// Right pane content and settings
    pub right: SplitPane,
    /// Action buttons to show (e.g., Accept, Reject)
    pub actions: Vec<SplitViewAction>,
    /// Display mode: panel (below editor) or tab (full editor area)
    pub display_mode: SplitDisplayMode,
}

/// Content and settings for one pane of a split view
#[derive(Debug, Clone, Default)]
pub struct SplitPane {
    /// Text content to display
    pub content: String,
    /// Label shown above the pane
    pub label: String,
    /// Whether to show line numbers
    pub line_numbers: bool,
    /// Whether the pane is read-only (default true)
    pub read_only: bool,
    /// Line highlights (e.g., for diff coloring)
    pub highlights: Vec<LineHighlight>,
}

/// A byte range within a line for intraline emphasis highlighting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntralineSpan {
    /// Start byte offset (0-indexed, inclusive)
    pub start: u32,
    /// End byte offset (0-indexed, exclusive)
    pub end: u32,
}

/// A line highlight for diff visualization
#[derive(Debug, Clone)]
pub struct LineHighlight {
    /// Line number (1-indexed)
    pub line: u32,
    /// Highlight color
    pub color: HighlightColor,
    /// Intraline emphasis spans (byte offsets within the line)
    pub spans: Vec<IntralineSpan>,
}

/// Colors for diff highlighting
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HighlightColor {
    /// Added line (green)
    Added,
    /// Removed line (red)
    Removed,
    /// Modified line (yellow)
    Modified,
    /// Custom RGB color
    Rgb(u8, u8, u8),
}

impl HighlightColor {
    /// Parse from Lua string
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "green" | "added" | "add" => Some(Self::Added),
            "red" | "removed" | "delete" | "deleted" => Some(Self::Removed),
            "yellow" | "modified" | "change" | "changed" => Some(Self::Modified),
            _ => None,
        }
    }
}

/// An action button in the split view
#[derive(Debug, Clone)]
pub struct SplitViewAction {
    /// Button label
    pub label: String,
    /// Action name sent back to plugin on click
    pub action: String,
}

impl SplitViewRequest {
    /// Parse a split view request from a Lua table
    pub fn from_lua_table(table: &mlua::Table) -> Option<Self> {
        let title: String = table.get("title").unwrap_or_default();

        // Parse left pane
        let left = if let Ok(mlua::Value::Table(left_table)) = table.get::<mlua::Value>("left") {
            SplitPane::from_lua_table(&left_table)
        } else {
            SplitPane::default()
        };

        // Parse right pane
        let right = if let Ok(mlua::Value::Table(right_table)) = table.get::<mlua::Value>("right") {
            SplitPane::from_lua_table(&right_table)
        } else {
            SplitPane::default()
        };

        // Parse actions
        let actions =
            if let Ok(mlua::Value::Table(actions_table)) = table.get::<mlua::Value>("actions") {
                actions_table
                    .pairs::<Truncated<i32>, mlua::Table>()
                    .flatten()
                    .filter_map(|(_, action_table)| SplitViewAction::from_lua_table(&action_table))
                    .collect()
            } else {
                Vec::new()
            };

        // Parse display mode
        let display_mode = if let Ok(mode_str) = table.get::<String>("display_mode") {
            match mode_str.as_str() {
                "tab" => SplitDisplayMode::Tab,
                _ => SplitDisplayMode::Panel,
            }
        } else {
            SplitDisplayMode::Panel
        };

        Some(Self {
            title,
            left,
            right,
            actions,
            display_mode,
        })
    }

    /// Check if this is a valid request (has content in at least one pane)
    pub fn is_valid(&self) -> bool {
        !self.left.content.is_empty() || !self.right.content.is_empty()
    }
}

impl SplitPane {
    /// Parse a split pane from a Lua table
    pub fn from_lua_table(table: &mlua::Table) -> Self {
        let content: String = table.get("content").unwrap_or_default();
        let label: String = table.get("label").unwrap_or_default();
        let line_numbers: bool = table.get("line_numbers").unwrap_or(true);
        // An `Option`: mlua reads a missing field as `false` for a `bool`.
        let read_only = table
            .get::<Option<bool>>("read_only")
            .ok()
            .flatten()
            .unwrap_or(true);

        // Parse highlights
        let highlights = if let Ok(mlua::Value::Table(highlights_table)) =
            table.get::<mlua::Value>("highlights")
        {
            highlights_table
                .pairs::<Truncated<i32>, mlua::Table>()
                .flatten()
                .filter_map(|(_, hl_table)| LineHighlight::from_lua_table(&hl_table))
                .collect()
        } else {
            Vec::new()
        };

        Self {
            content,
            label,
            line_numbers,
            read_only,
            highlights,
        }
    }
}

impl LineHighlight {
    /// Parse a line highlight from a Lua table
    pub fn from_lua_table(table: &mlua::Table) -> Option<Self> {
        let Truncated(line): Truncated<u32> = table.get("line").ok()?;

        // Parse color - try string first, then RGB table
        let color = if let Ok(color_str) = table.get::<String>("color") {
            HighlightColor::from_str(&color_str)?
        } else if let Ok(mlua::Value::Table(color_table)) = table.get::<mlua::Value>("color") {
            let Truncated(r): Truncated<u8> = color_table.get("r").unwrap_or(Truncated(0));
            let Truncated(g): Truncated<u8> = color_table.get("g").unwrap_or(Truncated(0));
            let Truncated(b): Truncated<u8> = color_table.get("b").unwrap_or(Truncated(0));
            HighlightColor::Rgb(r, g, b)
        } else {
            return None;
        };

        // Parse optional intraline spans array
        let spans = if let Ok(mlua::Value::Table(spans_table)) = table.get::<mlua::Value>("spans") {
            spans_table
                .pairs::<Truncated<i32>, mlua::Table>()
                .flatten()
                .filter_map(|(_, span_table)| {
                    let Truncated(start): Truncated<u32> = span_table.get("start").ok()?;
                    let Truncated(end): Truncated<u32> = span_table.get("end").ok()?;
                    Some(IntralineSpan { start, end })
                })
                .collect()
        } else {
            Vec::new()
        };

        Some(Self { line, color, spans })
    }
}

impl SplitViewAction {
    /// Parse an action from a Lua table
    pub fn from_lua_table(table: &mlua::Table) -> Option<Self> {
        let label: String = table.get("label").ok()?;
        let action: String = table.get("action").ok()?;
        Some(Self { label, action })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_highlight_color_from_str() {
        assert_eq!(
            HighlightColor::from_str("green"),
            Some(HighlightColor::Added)
        );
        assert_eq!(
            HighlightColor::from_str("added"),
            Some(HighlightColor::Added)
        );
        assert_eq!(
            HighlightColor::from_str("red"),
            Some(HighlightColor::Removed)
        );
        assert_eq!(
            HighlightColor::from_str("yellow"),
            Some(HighlightColor::Modified)
        );
        assert_eq!(HighlightColor::from_str("unknown"), None);
    }

    #[test]
    fn test_split_pane_default() {
        let pane = SplitPane::default();
        assert!(pane.content.is_empty());
        assert!(pane.label.is_empty());
        assert!(!pane.line_numbers);
        assert!(!pane.read_only);
    }

    #[test]
    fn test_split_view_request_validity() {
        let mut request = SplitViewRequest::default();
        assert!(!request.is_valid());

        request.left.content = "some content".to_string();
        assert!(request.is_valid());
    }

    /// T0238: a pane that does not say is read-only, as `read_only` documents.
    #[test]
    fn a_pane_is_read_only_unless_it_says_otherwise() {
        let lua = mlua::Lua::new();
        for (table, read_only) in [
            (r#"{ content = "x" }"#, true),
            (r#"{ content = "x", read_only = true }"#, true),
            (r#"{ content = "x", read_only = false }"#, false),
        ] {
            let pane: mlua::Table = lua.load(table).eval().unwrap();
            assert_eq!(
                SplitPane::from_lua_table(&pane).read_only,
                read_only,
                "{table}"
            );
        }
    }

    /// T0218: numbers with a fraction are truncated toward zero, as with mlua
    /// 0.10, not refused as mlua 0.12.2 would.
    #[test]
    fn a_line_highlight_truncates_numbers_with_a_fraction() {
        let lua = mlua::Lua::new();
        let table: mlua::Table = lua
            .load(
                r#"return {
                    line = 5 / 2,
                    color = { r = 10.5, g = 20.9, b = 30 },
                    spans = { [1.5] = { start = 1.5, ["end"] = 3.5 } },
                }"#,
            )
            .eval()
            .unwrap();

        let highlight = LineHighlight::from_lua_table(&table).unwrap();

        assert_eq!(highlight.line, 2);
        assert_eq!(highlight.color, HighlightColor::Rgb(10, 20, 30));
        assert_eq!(highlight.spans.len(), 1);
        assert_eq!((highlight.spans[0].start, highlight.spans[0].end), (1, 3));
    }

    /// T0218: a split view whose `actions` or pane `highlights` have an index
    /// with a fraction keeps those entries, as with mlua 0.10.
    #[test]
    fn a_split_view_keeps_entries_with_a_fractional_index() {
        let lua = mlua::Lua::new();
        let table: mlua::Table = lua
            .load(
                r#"return {
                    left = { content = "a", highlights = { [1.5] = { line = 1, color = "added" } } },
                    right = { content = "b" },
                    actions = { [1.5] = { label = "Accept", action = "accept" } },
                }"#,
            )
            .eval()
            .unwrap();

        let request = SplitViewRequest::from_lua_table(&table).unwrap();

        assert_eq!(request.actions.len(), 1, "{:?}", request.actions);
        assert_eq!(request.actions[0].action, "accept");
        assert_eq!(request.left.highlights.len(), 1);
        assert_eq!(request.left.highlights[0].line, 1);
    }
}
