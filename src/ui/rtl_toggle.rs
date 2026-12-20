//! Ctrl + Right Shift and Ctrl + Left Shift: the editor's reading order
//! (T0224, a spike for #446).
//!
//! As in Windows Notepad, Ctrl + Right Shift lays the document's
//! paragraphs out right to left, and Ctrl + Left Shift goes back to the
//! default: each line in its own direction (its first strong letter), laid
//! out from the left, the order FerrisPad showed before (T0222). Notepad's
//! Ctrl + Left Shift is a strict left-to-right paragraph instead; which one
//! FerrisPad keeps is the user's call (T0224's open questions). The
//! side of the Shift key is read at its key press (T0222 Notes §3:
//! `event_key()` is wrong on Windows, `event_key_down()` on macOS, so
//! either one saying "right" counts), and the order changes when it is
//! released, only if no other key went down in between: Ctrl+Shift+S or
//! Ctrl+Shift+Z do not change it.

use fltk::enums::{Event, Key, Shortcut};
use fltk::prelude::*;
use fltk::text::TextEditor;

/// The editor's paragraph mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Each line in its own direction, laid out from the left (default).
    Auto,
    /// Every line a right-to-left paragraph, right-aligned.
    Rtl,
}

/// What a Ctrl + Shift press is waiting for: the release of its Shift.
#[derive(Debug, Default)]
pub struct ShiftToggle {
    pending: Option<Direction>,
}

impl ShiftToggle {
    /// A key went down. `right_shift` is true when FLTK says the right
    /// Shift is the one (`event_key() == ShiftR || event_key_down(ShiftR)`).
    pub fn key_down(&mut self, key: Key, right_shift: bool, state: Shortcut) {
        let ctrl_only =
            state.contains(Shortcut::Ctrl) && !state.intersects(Shortcut::Alt | Shortcut::Meta);
        self.pending = match key {
            Key::ShiftL | Key::ShiftR if ctrl_only => Some(if key == Key::ShiftR || right_shift {
                Direction::Rtl
            } else {
                Direction::Auto
            }),
            // Shift auto-repeat, or Ctrl itself: still the same press.
            Key::ControlL | Key::ControlR => self.pending,
            _ => None,
        };
    }

    /// A key went up: the direction to set when it is the waiting Shift.
    /// FLTK hands one release to the editor several times; only the first
    /// one acts.
    pub fn key_up(&mut self, key: Key) -> Option<Direction> {
        match key {
            Key::ShiftL | Key::ShiftR => self.pending.take(),
            _ => None,
        }
    }
}

/// Sets the editor's paragraph direction (the patched FLTK's
/// `Fl_Text_Display::paragraph_rtl`); it redraws itself.
pub fn set_direction(editor: &mut TextEditor, direction: Direction) {
    let rtl = i32::from(direction == Direction::Rtl);
    // SAFETY: the editor's widget pointer is an `Fl_Text_Editor` (fltk-rs
    // casts it the same way), alive while `editor` is.
    unsafe {
        fltk_sys::text::Fl_Text_Editor_set_paragraph_rtl(
            editor
                .as_widget_ptr()
                .cast::<fltk_sys::text::Fl_Text_Editor>(),
            rtl,
        );
    }
}

/// The editor's paragraph direction.
pub fn direction(editor: &TextEditor) -> Direction {
    // SAFETY: as in `set_direction`; a read.
    let rtl = unsafe {
        fltk_sys::text::Fl_Text_Editor_paragraph_rtl(
            editor
                .as_widget_ptr()
                .cast::<fltk_sys::text::Fl_Text_Editor>(),
        )
    };
    if rtl != 0 {
        Direction::Rtl
    } else {
        Direction::Auto
    }
}

/// Feeds one editor event to `toggle`; sets the direction on a toggle.
/// Returns whether the event changed the direction (it is not consumed
/// either way: Shift and Ctrl mean nothing else to the editor).
pub fn handle_event(toggle: &mut ShiftToggle, editor: &mut TextEditor, event: Event) -> bool {
    match event {
        Event::KeyDown => {
            let key = fltk::app::event_key();
            let right = key == Key::ShiftR || fltk::app::event_key_down(Key::ShiftR);
            toggle.key_down(key, right, fltk::app::event_state());
            false
        }
        Event::KeyUp => match toggle.key_up(fltk::app::event_key()) {
            Some(direction) => {
                set_direction(editor, direction);
                true
            }
            None => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: Shortcut = Shortcut::Ctrl;

    #[test]
    fn ctrl_right_shift_sets_rtl_on_release() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, true, CTRL);
        assert_eq!(t.key_up(Key::ShiftR), Some(Direction::Rtl));
        assert_eq!(t.key_up(Key::ShiftR), None, "a repeated release acts once");
    }

    #[test]
    fn ctrl_left_shift_sets_the_default() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftL, false, CTRL);
        assert_eq!(t.key_up(Key::ShiftL), Some(Direction::Auto));
    }

    /// Windows reports both Shifts as ShiftL; `event_key_down(ShiftR)`
    /// tells the right one (T0222 Notes §3).
    #[test]
    fn right_shift_reported_as_left_counts_as_right() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftL, true, CTRL);
        assert_eq!(t.key_up(Key::ShiftL), Some(Direction::Rtl));
    }

    #[test]
    fn another_key_in_between_cancels() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, true, CTRL);
        t.key_down(Key::from_char('s'), true, CTRL | Shortcut::Shift);
        assert_eq!(t.key_up(Key::ShiftR), None);
    }

    #[test]
    fn shift_without_ctrl_or_with_alt_does_nothing() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, true, Shortcut::None);
        assert_eq!(t.key_up(Key::ShiftR), None);
        t.key_down(Key::ShiftR, true, CTRL | Shortcut::Alt);
        assert_eq!(t.key_up(Key::ShiftR), None);
    }

    #[test]
    fn auto_repeat_and_ctrl_keep_the_press() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, true, CTRL);
        t.key_down(Key::ShiftR, true, CTRL | Shortcut::Shift);
        t.key_down(Key::ControlL, true, CTRL | Shortcut::Shift);
        assert_eq!(t.key_up(Key::ShiftR), Some(Direction::Rtl));
    }
}
