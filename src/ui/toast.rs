//! Toast notification widget for transient messages.
//!
//! Shows brief messages at the top of the editor that auto-hide after a few seconds.
//! Used for plugin status, errors, and other transient feedback.

use crate::ui::color::{ThemeRgb, fill_under_white, fltk_rgb, push_to_contrast};
use fltk::{
    app::Sender,
    enums::{Align, Color, Font, FrameType},
    frame::Frame,
    prelude::*,
};

use super::theme::{PanelTheme, Themeable};
use crate::app::Message;
use crate::app::infrastructure::defer::HideTimer;

/// Toast notification levels with associated colors
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastLevel {
    /// Success - green background
    Success,
    /// Info - blue background
    Info,
    /// Warning - orange background
    Warning,
    /// Error - red background
    Error,
}

impl ToastLevel {
    /// Get background color for this level (dark mode): under white text,
    /// so a color too light for white (the orange) is darkened just enough
    /// (T0179).
    fn bg_color_dark(&self) -> Color {
        let (r, g, b) = match self {
            ToastLevel::Success => (46, 125, 50), // Green
            ToastLevel::Info => (25, 118, 210),   // Blue
            ToastLevel::Warning => (245, 124, 0), // Orange
            ToastLevel::Error => (198, 40, 40),   // Red
        };
        fill_under_white(ThemeRgb::new(r, g, b), 4.5).to_fltk()
    }

    /// Get background color for this level (light mode)
    fn bg_color_light(&self) -> Color {
        match self {
            ToastLevel::Success => fltk_rgb(200, 230, 201), // Light green
            ToastLevel::Info => fltk_rgb(187, 222, 251),    // Light blue
            ToastLevel::Warning => fltk_rgb(255, 224, 178), // Light orange
            ToastLevel::Error => fltk_rgb(255, 205, 210),   // Light red
        }
    }

    /// Get text color for this level. In light mode it is the level's deep
    /// color, darkened just enough to read (4.5:1) on its pale background
    /// (T0179).
    fn text_color(&self, is_dark: bool) -> Color {
        if is_dark {
            Color::White
        } else {
            let (r, g, b) = match self {
                ToastLevel::Success => (27, 94, 32),
                ToastLevel::Info => (13, 71, 161),
                ToastLevel::Warning => (230, 81, 0),
                ToastLevel::Error => (183, 28, 28),
            };
            push_to_contrast(
                ThemeRgb::new(r, g, b),
                ThemeRgb::from_fltk(self.bg_color_light()),
                4.5,
                false,
            )
            .to_fltk()
        }
    }
}

/// Height of the toast notification bar
pub const TOAST_HEIGHT: i32 = 28;

/// Size of the toast's text
pub(crate) const TEXT_SIZE: i32 = 12;

/// Toast notification widget
pub struct Toast {
    /// The frame widget
    frame: Frame,
    /// Whether currently visible
    visible: bool,
    /// Current dark mode state
    is_dark: bool,
    /// Message sender for auto-hide timer
    sender: Sender<Message>,
    /// Hides the notice when its time is over
    pub hide_timer: HideTimer,
}

impl Toast {
    /// Create a new toast notification widget
    pub fn new(sender: Sender<Message>) -> Self {
        let mut frame = Frame::default().with_size(0, TOAST_HEIGHT);
        frame.set_frame(FrameType::FlatBox);
        frame.set_label_font(Font::Helvetica);
        frame.set_label_size(TEXT_SIZE);
        frame.set_align(Align::Left | Align::Inside);
        frame.hide();

        Self {
            frame,
            visible: false,
            is_dark: true,
            sender,
            hide_timer: HideTimer::default(),
        }
    }

    /// Get reference to the frame widget for layout
    pub fn widget(&self) -> &Frame {
        &self.frame
    }

    /// Show a toast message
    pub fn show(&mut self, level: ToastLevel, message: &str) {
        // Set colors based on level and theme
        let bg = if self.is_dark {
            level.bg_color_dark()
        } else {
            level.bg_color_light()
        };
        let fg = level.text_color(self.is_dark);

        self.frame.set_color(bg);
        self.frame.set_label_color(fg);
        self.frame.set_label(&toast_label(message));
        self.frame.show();
        self.frame.redraw();
        self.visible = true;

        // Schedule auto-hide after 4 seconds
        self.hide_timer.start(self.sender, 4.0, Message::ToastHide);
    }

    /// Hide the toast
    pub fn hide(&mut self) {
        self.hide_timer.stop();
        self.frame.hide();
        self.visible = false;
    }

    /// Get current height (0 if hidden)
    pub fn current_height(&self) -> i32 {
        if self.visible { TOAST_HEIGHT } else { 0 }
    }
}

impl Themeable for Toast {
    fn apply_theme(&mut self, theme: PanelTheme) {
        self.is_dark = theme.is_dark;
    }
}

/// The toast frame's label for `message`: one line ('\n', other control
/// and invisible characters become spaces) and every character as written
/// ('@' doubled). A toast often carries a plugin's text (T0173).
fn toast_label(message: &str) -> String {
    crate::ui::dialogs::escape_symbols(&line(message))
}

/// `message` as the toast draws it, before '@' is doubled for the label: what
/// to measure to know whether it fits.
pub(crate) fn line(message: &str) -> String {
    format!("  {}", crate::ui::dialogs::one_line(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A label as FLTK draws it: "@@" is '@' and an undoubled '@' followed
    /// by another character ends the drawn text; in a button, "&&" is '&'
    /// and a single '&' is hidden (it underlines the next character).
    fn as_drawn(label: &str, button: bool) -> String {
        let mut out = String::new();
        let mut chars = label.chars().peekable();
        while let Some(c) = chars.next() {
            match (c, chars.peek()) {
                ('@', Some('@')) => {
                    chars.next();
                    out.push('@');
                }
                ('@', Some(_)) => break,
                ('&', Some('&')) if button => {
                    chars.next();
                    out.push('&');
                }
                ('&', _) if button => {}
                _ => out.push(c),
            }
        }
        out
    }

    /// T0173: a toast often carries a plugin's text. It shows whole,
    /// on one line, so it cannot hide a notice ("terminal blocked") or draw
    /// a second line over the editor.
    #[test]
    fn toast_text_is_drawn_whole_on_one_line() {
        let label = toast_label("Plugin 'X@': terminal blocked (not approved)");
        let drawn = as_drawn(&label, false);
        assert!(drawn.contains("terminal blocked"), "{drawn:?}");
        let label = toast_label("Saved\nFerrisPad: update ready");
        assert!(!label.contains('\n'), "{label:?}");
    }
}
