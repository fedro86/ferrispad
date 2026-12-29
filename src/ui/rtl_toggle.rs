//! Ctrl + Right Shift and Ctrl + Left Shift: the document's reading order
//! (T0231), as in Windows Notepad.
//!
//! Which Shift it is, is read when it goes down. The order changes when it
//! comes up again, and only if nothing else was pressed in between: neither
//! Ctrl+Shift+S nor Ctrl+Shift+click changes it.
//!
//! The events come from FLTK's dispatch hook (`layout_shortcut`), which sees
//! each one once and before any widget. A widget's `handle` would not do: a
//! Ctrl+Shift+letter that hook takes for itself never gets to the editor,
//! which would then take the Shift for one pressed alone.

use std::cell::Cell;
use std::ffi::c_int;

use fltk::app;
use fltk::enums::{Event, Key, Shortcut};

use crate::app::domain::reading_order::ReadingOrder;

/// What the Shift key is doing.
#[derive(Debug, Clone, Copy, Default)]
enum ShiftToggle {
    #[default]
    Up,
    /// Down with Ctrl held, and nothing else happened: the order to set when
    /// it comes up.
    Waiting(ReadingOrder),
    /// Down, and it will not set an order. Kept until it comes up: Windows
    /// repeats a held Shift, and a repeat is not a new press.
    Cancelled,
}

impl ShiftToggle {
    /// A key went down with the modifiers `state` held. `right_shift`: FLTK
    /// says the right Shift key is down.
    fn key_down(&mut self, key: Key, right_shift: bool, state: Shortcut) {
        let ctrl_only =
            state.contains(Shortcut::Ctrl) && !state.intersects(Shortcut::Alt | Shortcut::Meta);
        match key {
            Key::ShiftL | Key::ShiftR if matches!(self, Self::Cancelled) => {}
            Key::ShiftL | Key::ShiftR if ctrl_only => {
                *self = Self::Waiting(if key == Key::ShiftR || right_shift {
                    ReadingOrder::RightToLeft
                } else {
                    ReadingOrder::LeftToRight
                });
            }
            Key::ShiftL | Key::ShiftR => *self = Self::Cancelled,
            // Ctrl repeating while it is held: still the same press. With no
            // Shift held, Shift came up in another window.
            Key::ControlL | Key::ControlR => {
                if !state.contains(Shortcut::Shift) {
                    *self = Self::Up;
                }
            }
            _ => self.cancel(),
        }
    }

    /// Something else happened: a Shift that is down sets no order.
    fn cancel(&mut self) {
        if !matches!(self, Self::Up) {
            *self = Self::Cancelled;
        }
    }

    /// A key came up: the order to set, when it is the waiting Shift.
    fn key_up(&mut self, key: Key) -> Option<ReadingOrder> {
        if !matches!(key, Key::ShiftL | Key::ShiftR) {
            return None;
        }
        match std::mem::take(self) {
            Self::Waiting(order) => Some(order),
            Self::Up | Self::Cancelled => None,
        }
    }
}

thread_local! {
    static TOGGLE: Cell<ShiftToggle> = const { Cell::new(ShiftToggle::Up) };
}

/// Follows `event`, which FLTK is about to dispatch: the reading order to
/// set, when it ends a Ctrl + Shift press. `in_text`: the keyboard is in the
/// editor or in a pane of the split view. It is not while another window has
/// it, so leaving FerrisPad cancels the press too.
pub(super) fn order_after(event: c_int, in_text: bool) -> Option<ReadingOrder> {
    let mut toggle = TOGGLE.get();
    let mut order = None;
    if event == Event::KeyDown.bits() {
        let key = app::event_key();
        // `event_key()` names the left Shift for both on Windows, and
        // `event_key_down()` does not know them on macOS (T0222).
        toggle.key_down(key, app::event_key_down(Key::ShiftR), app::event_state());
    } else if event == Event::KeyUp.bits() {
        order = toggle.key_up(app::event_key());
    } else if event == Event::Push.bits() || event == Event::MouseWheel.bits() {
        toggle.cancel();
    }
    if !in_text {
        toggle.cancel();
        order = None;
    }
    TOGGLE.set(toggle);
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: Shortcut = Shortcut::Ctrl;

    /// The order after `key` goes down with `state` held and comes up.
    fn press(key: Key, right_shift: bool, state: Shortcut) -> Option<ReadingOrder> {
        let mut t = ShiftToggle::default();
        t.key_down(key, right_shift, state);
        t.key_up(key)
    }

    #[test]
    fn each_shift_sets_its_order() {
        assert_eq!(
            press(Key::ShiftR, true, CTRL),
            Some(ReadingOrder::RightToLeft)
        );
        assert_eq!(
            press(Key::ShiftL, false, CTRL),
            Some(ReadingOrder::LeftToRight)
        );
        // Windows: ShiftL for both, and `event_key_down` knows the right one.
        assert_eq!(
            press(Key::ShiftL, true, CTRL),
            Some(ReadingOrder::RightToLeft)
        );
        // macOS: `event_key` only.
        assert_eq!(
            press(Key::ShiftR, false, CTRL),
            Some(ReadingOrder::RightToLeft)
        );
    }

    #[test]
    fn a_repeated_release_acts_once() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, true, CTRL);
        assert!(t.key_up(Key::ShiftR).is_some());
        assert_eq!(t.key_up(Key::ShiftR), None);
    }

    #[test]
    fn another_key_in_between_cancels() {
        for other in [Key::from_char('s'), Key::Tab, Key::Right, Key::AltL] {
            let mut t = ShiftToggle::default();
            t.key_down(Key::ShiftR, true, CTRL);
            t.key_down(other, true, CTRL | Shortcut::Shift);
            assert_eq!(t.key_up(other), None);
            assert_eq!(t.key_up(Key::ShiftR), None, "{other:?}");
        }
    }

    #[test]
    fn shift_can_come_up_after_ctrl() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, true, CTRL);
        assert_eq!(t.key_up(Key::ControlL), None);
        assert_eq!(t.key_up(Key::ShiftR), Some(ReadingOrder::RightToLeft));
    }

    #[test]
    fn held_keys_that_repeat_are_one_press() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, true, CTRL);
        t.key_down(Key::ShiftR, true, CTRL | Shortcut::Shift);
        t.key_down(Key::ControlL, true, CTRL | Shortcut::Shift);
        assert_eq!(t.key_up(Key::ShiftR), Some(ReadingOrder::RightToLeft));
    }

    /// Windows repeats the key that is held: the repeat after a click must
    /// not count as a new press.
    #[test]
    fn a_cancelled_press_stays_cancelled_while_shift_is_held() {
        let held = CTRL | Shortcut::Shift;
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, true, CTRL);
        t.cancel();
        t.key_down(Key::ShiftR, true, held);
        assert_eq!(t.key_up(Key::ShiftR), None);
        // The next press counts again.
        t.key_down(Key::ShiftR, true, CTRL);
        assert_eq!(t.key_up(Key::ShiftR), Some(ReadingOrder::RightToLeft));
    }

    #[test]
    fn only_ctrl_may_be_held() {
        for state in [
            Shortcut::None,
            Shortcut::Alt,
            CTRL | Shortcut::Alt,
            CTRL | Shortcut::Meta,
        ] {
            assert_eq!(press(Key::ShiftR, true, state), None, "{state:?}");
        }
    }
}
