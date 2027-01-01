//! Diagnostic panel UI for displaying lint errors and warnings.
//!
//! Shows a collapsible panel below the editor with colored diagnostics
//! sorted by severity (errors first, then warnings, then info).

use crate::ui::dialogs::DialogTheme;
use crate::ui::dialogs::widgets::Status;
use fltk::{
    app::Sender,
    browser::HoldBrowser,
    enums::{Align, Event, Font, FrameType},
    frame::Frame,
    group::Flex,
    misc::Tooltip,
    prelude::*,
};
use std::cell::RefCell;
use std::rc::Rc;

use super::theme::{PanelTheme, Themeable};
use crate::app::Message;
use crate::app::infrastructure::defer::HideTimer;
use crate::app::plugins::{Diagnostic, DiagnosticLevel};

/// Height of the diagnostic panel when visible
pub const DIAGNOSTIC_PANEL_HEIGHT: i32 = 120;

/// Height of just the header bar
const HEADER_HEIGHT: i32 = 24;

/// Diagnostic panel widget
pub struct DiagnosticPanel {
    /// The outer container (Flex column)
    pub container: Flex,
    /// Header frame showing summary
    header: Frame,
    /// Browser widget listing diagnostics
    browser: HoldBrowser,
    /// Current diagnostics
    diagnostics: Vec<Diagnostic>,
    /// Whether panel is expanded
    expanded: bool,
    /// Message sender
    sender: Sender<Message>,
    /// Hides the green "All checks passed" bar when its time is over
    pub hide_timer: HideTimer,
    /// Shared diagnostics for hover handler
    shared_diagnostics: Option<Rc<RefCell<Vec<Diagnostic>>>>,
    /// The current theme: the header's status colors and the entries'
    /// colors come from it (T0179).
    theme: DialogTheme,
}

impl DiagnosticPanel {
    /// Create a new diagnostic panel
    pub fn new(sender: Sender<Message>) -> Self {
        let mut container = Flex::default().column();
        container.set_frame(FrameType::FlatBox);

        // Header bar with summary
        let mut header = Frame::default().with_size(0, HEADER_HEIGHT);
        header.set_frame(FrameType::FlatBox);
        header.set_label_font(Font::HelveticaBold);
        header.set_label_size(12);
        header.set_align(Align::Left | Align::Inside);
        header.set_label("  \u{2714} All checks passed");
        container.fixed(&header, HEADER_HEIGHT);

        // Browser for listing diagnostics
        let mut browser = HoldBrowser::default();
        browser.set_text_size(12);
        browser.hide();

        container.end();
        container.hide();

        let mut panel = Self {
            container,
            header,
            browser,
            diagnostics: Vec::new(),
            expanded: false,
            sender,
            hide_timer: HideTimer::default(),
            shared_diagnostics: None,
            theme: DialogTheme::from_theme_bg(PanelTheme::default().bg),
        };
        // Every color from a theme, until the app's own reaches the panel.
        panel.apply_theme(PanelTheme::default());
        panel
    }

    /// Get a reference to the container widget for layout
    pub fn widget(&self) -> &Flex {
        &self.container
    }

    /// Update the font size used to render diagnostic entries.
    /// `font` is currently ignored: fltk-rs `HoldBrowser` exposes `set_text_size`
    /// but not `set_text_font`. The header label keeps its bold UI-chrome font.
    #[allow(unused_variables)]
    pub fn set_code_font(&mut self, font: Font, size: i32) {
        let size = size.clamp(6, 96);
        self.browser.set_text_size(size);
        self.browser.redraw();
    }

    /// Update the panel with new diagnostics
    pub fn update_diagnostics(&mut self, diagnostics: Vec<Diagnostic>) {
        self.diagnostics = diagnostics;
        self.sync_shared_diagnostics();
        self.refresh_display();
    }

    /// Clear all diagnostics and hide the panel (for documents not yet linted)
    pub fn clear(&mut self) {
        self.diagnostics.clear();
        self.browser.clear();
        self.hide();
        self.expanded = false;
    }

    /// Refresh the visual display based on current diagnostics
    fn refresh_display(&mut self) {
        self.browser.clear();

        if self.diagnostics.is_empty() {
            // All good - show green success state
            self.color_header();
            self.header.set_label("  \u{2714} All checks passed");
            self.browser.hide();
            self.expanded = false;
            self.container.show();
            self.hide_timer
                .start(self.sender, 5.0, Message::DiagnosticsAutoDismiss);
        } else {
            self.hide_timer.stop();
            // Count by severity
            let error_count = self
                .diagnostics
                .iter()
                .filter(|d| d.level == DiagnosticLevel::Error)
                .count();
            let warning_count = self
                .diagnostics
                .iter()
                .filter(|d| d.level == DiagnosticLevel::Warning)
                .count();
            let info_count = self
                .diagnostics
                .iter()
                .filter(|d| d.level == DiagnosticLevel::Info || d.level == DiagnosticLevel::Hint)
                .count();

            // Header color from the most severe
            self.color_header();

            // Build header label
            let mut parts = Vec::new();
            if error_count > 0 {
                parts.push(format!(
                    "{} error{}",
                    error_count,
                    if error_count == 1 { "" } else { "s" }
                ));
            }
            if warning_count > 0 {
                parts.push(format!(
                    "{} warning{}",
                    warning_count,
                    if warning_count == 1 { "" } else { "s" }
                ));
            }
            if info_count > 0 {
                parts.push(format!("{} info", info_count));
            }
            self.header
                .set_label(&format!("  \u{26A0} {}", parts.join(", ")));

            self.fill_browser();

            self.browser.show();
            self.expanded = true;
            self.container.show();
        }

        self.container.redraw();
    }

    /// The status the header shows: the most severe diagnostic's, or
    /// success when there is none.
    fn header_status(&self) -> Status {
        let has = |level: DiagnosticLevel| self.diagnostics.iter().any(|d| d.level == level);
        if self.diagnostics.is_empty() {
            Status::Success
        } else if has(DiagnosticLevel::Error) {
            Status::Error
        } else if has(DiagnosticLevel::Warning) {
            Status::Warning
        } else {
            Status::Info
        }
    }

    /// The header in its status's colors.
    fn color_header(&mut self) {
        let (bg, text) = self.theme.status_bar(self.header_status());
        self.header.set_color(bg);
        self.header.set_label_color(text);
    }

    /// One browser line per diagnostic, in its level's color for the
    /// current theme (`@C` takes a full FLTK color). The selected line stays
    /// selected.
    fn fill_browser(&mut self) {
        let selected = self.browser.value();
        self.browser.clear();
        for diag in &self.diagnostics {
            let status = match diag.level {
                DiagnosticLevel::Error => Status::Error,
                DiagnosticLevel::Warning => Status::Warning,
                DiagnosticLevel::Info => Status::Info,
                DiagnosticLevel::Hint => Status::Hint,
            };
            let color = self.theme.status_text(status, self.browser.color()).bits();
            self.browser.add(&diagnostic_row(diag, color));
        }
        if selected > 0 && selected <= self.browser.size() {
            self.browser.select(selected);
        }
    }

    /// Show the panel
    pub fn show(&mut self) {
        self.container.show();
    }

    /// Hide the panel
    pub fn hide(&mut self) {
        self.hide_timer.stop();
        self.container.hide();
    }

    /// Check if panel is currently visible
    pub fn visible(&self) -> bool {
        self.container.visible()
    }

    /// Get the selected diagnostic's line number (for goto)
    pub fn selected_line(&self) -> Option<u32> {
        let idx = self.browser.value();
        if idx > 0 && (idx as usize) <= self.diagnostics.len() {
            Some(self.diagnostics[idx as usize - 1].line)
        } else {
            None
        }
    }

    /// Get the selected diagnostic's documentation URL (for double-click)
    pub fn selected_url(&self) -> Option<String> {
        let idx = self.browser.value();
        if idx > 0 && (idx as usize) <= self.diagnostics.len() {
            self.diagnostics[idx as usize - 1].url.clone()
        } else {
            None
        }
    }

    /// Set up click and hover handlers for browser
    /// Single click = go to line, Double click = open docs URL, Hover = tooltip
    pub fn setup_click_handler(&mut self) {
        // Header click to toggle expand/collapse
        let mut browser = self.browser.clone();
        self.header.set_callback(move |_| {
            if browser.visible() {
                browser.hide();
            } else {
                browser.show();
            }
        });
    }

    /// Set up hover handler for dynamic tooltips AND click handlers
    /// Must be called after setup_click_handler (combines all browser event handling)
    pub fn setup_hover_handler(&mut self) {
        // Enable tooltips and set a short delay
        Tooltip::enable(true);
        Tooltip::set_delay(0.5); // 500ms delay before showing

        // Share diagnostics with the event handler
        let diagnostics: Rc<RefCell<Vec<Diagnostic>>> = Rc::new(RefCell::new(Vec::new()));
        self.shared_diagnostics = Some(Rc::clone(&diagnostics));

        // Track last item to avoid resetting tooltip unnecessarily
        let last_item: Rc<RefCell<i32>> = Rc::new(RefCell::new(-1));

        let diags = Rc::clone(&diagnostics);
        let last = Rc::clone(&last_item);
        let sender = self.sender;

        // Helper to update tooltip for a given item index
        let update_tooltip =
            |b: &mut HoldBrowser, diags: &Rc<RefCell<Vec<Diagnostic>>>, item_idx: i32| {
                let borrowed = diags.borrow();
                if item_idx >= 0 && (item_idx as usize) < borrowed.len() {
                    let diag = &borrowed[item_idx as usize];
                    let mut tooltip = format!(
                        "Line {}: {}\nSource: {}",
                        diag.line, diag.message, diag.source
                    );
                    if let Some(ref fix) = diag.fix_message {
                        tooltip.push_str(&format!("\n\nFix: {}", fix));
                    }
                    if let Some(ref url) = diag.url {
                        tooltip.push_str(&format!("\nDocs: {}  (double-click to open)", url));
                    }
                    b.set_tooltip(&tooltip);
                } else {
                    b.set_tooltip("");
                }
            };

        // Combined handler for hover (tooltip) and click (goto/open docs)
        self.browser.handle(move |b, ev| {
            match ev {
                Event::Enter | Event::Move => {
                    // Hover: update tooltip based on mouse position
                    let y = fltk::app::event_y();
                    let browser_y = b.y();
                    let item_height = b.text_size() + 6;
                    let scroll_pixels = b.position();

                    if y >= browser_y {
                        let relative_y = y - browser_y + scroll_pixels;
                        let item_idx = relative_y / item_height;

                        let mut last_val = last.borrow_mut();
                        if item_idx != *last_val {
                            *last_val = item_idx;
                            update_tooltip(b, &diags, item_idx);
                        }
                    }
                    false
                }
                Event::Leave => {
                    *last.borrow_mut() = -1;
                    b.set_tooltip("");
                    false
                }
                Event::Released => {
                    // Single click - go to line
                    let idx = b.value();
                    if idx > 0 {
                        sender.send(Message::DiagnosticGoto(idx as u32));
                        // Update tooltip for clicked item (0-indexed)
                        *last.borrow_mut() = idx - 1;
                        update_tooltip(b, &diags, idx - 1);
                    }
                    false // Don't consume - let FLTK handle selection
                }
                Event::Push
                    // Double click - open docs
                    if fltk::app::event_clicks() => {
                        let idx = b.value();
                        if idx > 0 {
                            sender.send(Message::DiagnosticOpenDocs(idx as u32));
                        }
                        true
                    }
                _ => false,
            }
        });
    }

    /// Update shared diagnostics for hover handler
    pub fn sync_shared_diagnostics(&mut self) {
        if let Some(ref shared) = self.shared_diagnostics {
            *shared.borrow_mut() = self.diagnostics.clone();
        }
    }

    /// Returns true if showing the green "All checks passed" success bar
    pub fn is_showing_success(&self) -> bool {
        self.container.visible() && self.diagnostics.is_empty()
    }

    /// Get current panel height for flex layout
    pub fn current_height(&self) -> i32 {
        if !self.container.visible() {
            0
        } else if self.expanded && !self.diagnostics.is_empty() {
            DIAGNOSTIC_PANEL_HEIGHT
        } else {
            HEADER_HEIGHT
        }
    }
}

impl Themeable for DiagnosticPanel {
    /// The list as a dialog list (frame, the shared selection) on the
    /// editor's background, as the tree panel's: it lists code positions in
    /// the editor's font. The header and the entries in the theme's status
    /// colors (T0179). What is shown, and whether, stays as it is.
    fn apply_theme(&mut self, theme: PanelTheme) {
        self.theme = DialogTheme::from_theme_bg(theme.bg);
        self.theme.style_framed_list(&mut self.browser);
        self.browser
            .set_color(crate::ui::color::ThemeRgb::from_tuple(theme.bg).to_fltk());
        self.color_header();
        if self.browser.size() > 0 {
            self.fill_browser();
        }
        self.container.redraw();
    }
}

/// One browser row for `diag`, in the FLTK color `color`:
/// `@C<color> icon Line N:col: message [source]`.
/// The message and source come from a plugin: each is put on one line
/// (T0176), so one diagnostic is one row and a row's index is its
/// diagnostic's. ('@' needs no escape: a browser line's format codes are
/// only read at its start, before the fixed color code's space.)
fn diagnostic_row(diag: &Diagnostic, color: u32) -> String {
    let icon = match diag.level {
        DiagnosticLevel::Error => "\u{2718}",   // X
        DiagnosticLevel::Warning => "\u{26A0}", // warning sign
        DiagnosticLevel::Info => "\u{2139}",    // info
        DiagnosticLevel::Hint => "\u{2022}",    // dot
    };
    let col_info = diag.column.map(|col| format!(":{col}")).unwrap_or_default();
    format!(
        "@C{} {} Line {}{}: {} [{}]",
        color,
        icon,
        diag.line,
        col_info,
        crate::ui::dialogs::one_line(&diag.message),
        crate::ui::dialogs::one_line(&diag.source)
    )
}

#[cfg(test)]
mod plugin_text_tests {
    use super::*;

    /// T0176: each diagnostic is one row. A '\n' in a plugin's message made
    /// more rows than diagnostics, so the rows below drew over each other
    /// and a row's index (go to line, open docs) pointed at another one.
    #[test]
    fn diagnostic_row_is_one_line() {
        let diag = Diagnostic {
            line: 3,
            column: Some(9),
            message: "first\nLine 1:1: fake\tcolumn\u{202e}x".to_string(),
            level: DiagnosticLevel::Warning,
            source: "lint\n@C1 me".to_string(),
            fix_message: None,
            url: None,
        };
        let row = diagnostic_row(&diag, 94);
        assert!(
            !row.chars()
                .any(|c| c.is_control() || crate::app::plugins::security::is_invisible_char(c)),
            "{row:?} is more than one plain line"
        );
        assert!(
            row.starts_with("@C94 \u{26A0} Line 3:9: first Line 1:1: fake column x"),
            "{row:?}"
        );
    }
}
