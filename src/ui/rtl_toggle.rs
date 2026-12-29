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

/// A Shift key's press: the key as FLTK names it, and whether the left and the
/// right Shift are down. A held key's repeat has the same three; a press of the
/// other Shift has not. Both parts are needed: `event_key()` names the left
/// Shift for both on Windows, and `event_key_down()` does not know them on
/// macOS (T0222).
type Press = (Key, [bool; 2]);

/// What the Shift key is doing.
#[derive(Debug, Clone, Copy, Default)]
enum ShiftToggle {
    #[default]
    Up,
    /// Down with Ctrl held, and nothing else happened: the order to set when
    /// it comes up.
    Waiting(ReadingOrder, Press),
    /// Down, and it will not set an order. Kept until it comes up: Windows
    /// repeats a held Shift, and a repeat is not a new press.
    Cancelled,
}

impl ShiftToggle {
    /// A key went down with the modifiers `state` held. `shifts`: whether FLTK
    /// says the left and the right Shift key are down.
    fn key_down(&mut self, key: Key, shifts: [bool; 2], state: Shortcut) {
        let ctrl_only =
            state.contains(Shortcut::Ctrl) && !state.intersects(Shortcut::Alt | Shortcut::Meta);
        match key {
            Key::ShiftL | Key::ShiftR => {
                let press = (key, shifts);
                let repeat = match self {
                    Self::Up => false,
                    // Windows goes on repeating it when Ctrl has come up.
                    Self::Waiting(_, held) => *held == press,
                    Self::Cancelled => true,
                };
                if repeat {
                    return;
                }
                *self = if !ctrl_only {
                    Self::Cancelled
                } else if key == Key::ShiftR || shifts[1] {
                    Self::Waiting(ReadingOrder::RightToLeft, press)
                } else {
                    Self::Waiting(ReadingOrder::LeftToRight, press)
                };
            }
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
            Self::Waiting(order, _) => Some(order),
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
    // Windows: a message that FLTK has no event for, as a move of the mouse
    // brings. It comes with no window, so `in_text` says nothing.
    if event == Event::NoEvent.bits() {
        return None;
    }
    let mut toggle = TOGGLE.get();
    let mut order = None;
    if event == Event::KeyDown.bits() {
        let shifts = [Key::ShiftL, Key::ShiftR].map(app::event_key_down);
        toggle.key_down(app::event_key(), shifts, app::event_state());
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
    /// Which Shift keys are down.
    const NONE: [bool; 2] = [false, false];
    const LEFT: [bool; 2] = [true, false];
    const RIGHT: [bool; 2] = [false, true];
    const BOTH: [bool; 2] = [true, true];

    /// The order after `key` goes down with `state` held and comes up.
    fn press(key: Key, shifts: [bool; 2], state: Shortcut) -> Option<ReadingOrder> {
        let mut t = ShiftToggle::default();
        t.key_down(key, shifts, state);
        t.key_up(key)
    }

    #[test]
    fn each_shift_sets_its_order() {
        assert_eq!(
            press(Key::ShiftR, RIGHT, CTRL),
            Some(ReadingOrder::RightToLeft)
        );
        assert_eq!(
            press(Key::ShiftL, LEFT, CTRL),
            Some(ReadingOrder::LeftToRight)
        );
        // Windows: ShiftL for both, and `event_key_down` knows the right one.
        assert_eq!(
            press(Key::ShiftL, RIGHT, CTRL),
            Some(ReadingOrder::RightToLeft)
        );
        // macOS: `event_key` only.
        assert_eq!(
            press(Key::ShiftR, NONE, CTRL),
            Some(ReadingOrder::RightToLeft)
        );
    }

    #[test]
    fn a_repeated_release_acts_once() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, RIGHT, CTRL);
        assert!(t.key_up(Key::ShiftR).is_some());
        assert_eq!(t.key_up(Key::ShiftR), None);
    }

    #[test]
    fn another_key_in_between_cancels() {
        for other in [Key::from_char('s'), Key::Tab, Key::Right, Key::AltL] {
            let mut t = ShiftToggle::default();
            t.key_down(Key::ShiftR, RIGHT, CTRL);
            t.key_down(other, RIGHT, CTRL | Shortcut::Shift);
            assert_eq!(t.key_up(other), None);
            assert_eq!(t.key_up(Key::ShiftR), None, "{other:?}");
        }
    }

    #[test]
    fn shift_can_come_up_after_ctrl() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, RIGHT, CTRL);
        assert_eq!(t.key_up(Key::ControlL), None);
        assert_eq!(t.key_up(Key::ShiftR), Some(ReadingOrder::RightToLeft));
    }

    #[test]
    fn held_keys_that_repeat_are_one_press() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, RIGHT, CTRL);
        t.key_down(Key::ShiftR, RIGHT, CTRL | Shortcut::Shift);
        t.key_down(Key::ControlL, RIGHT, CTRL | Shortcut::Shift);
        assert_eq!(t.key_up(Key::ShiftR), Some(ReadingOrder::RightToLeft));
    }

    /// Windows goes on repeating a held Shift after Ctrl came up, under the
    /// name of the left one.
    #[test]
    fn a_shift_that_repeats_after_ctrl_came_up_is_one_press() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftL, RIGHT, CTRL | Shortcut::Shift);
        t.key_down(Key::ShiftL, RIGHT, CTRL | Shortcut::Shift);
        assert_eq!(t.key_up(Key::ControlL), None);
        t.key_down(Key::ShiftL, RIGHT, Shortcut::Shift);
        t.key_down(Key::ShiftL, RIGHT, Shortcut::Shift);
        assert_eq!(t.key_up(Key::ShiftL), Some(ReadingOrder::RightToLeft));
    }

    /// With Ctrl up, only the repeats of the Shift that is held are its press.
    #[test]
    fn a_new_shift_press_after_ctrl_came_up_sets_no_order() {
        // The other Shift: on Windows, on Linux and on macOS.
        for (first, held, other, both) in [
            (Key::ShiftL, RIGHT, Key::ShiftL, BOTH),
            (Key::ShiftL, LEFT, Key::ShiftL, BOTH),
            (Key::ShiftR, RIGHT, Key::ShiftL, BOTH),
            (Key::ShiftR, NONE, Key::ShiftL, NONE),
        ] {
            let mut t = ShiftToggle::default();
            t.key_down(first, held, CTRL);
            t.key_down(other, both, Shortcut::Shift);
            assert_eq!(t.key_up(other), None, "{first:?} {held:?}");
        }
        // The same Shift again.
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftL, RIGHT, CTRL);
        assert!(t.key_up(Key::ShiftL).is_some());
        t.key_down(Key::ShiftL, RIGHT, Shortcut::Shift);
        assert_eq!(t.key_up(Key::ShiftL), None);
    }

    /// Something else between the repeats, before or after Ctrl came up.
    #[test]
    fn a_click_among_the_repeats_cancels() {
        for ctrl_up_first in [false, true] {
            let mut t = ShiftToggle::default();
            t.key_down(Key::ShiftL, RIGHT, CTRL);
            if ctrl_up_first {
                t.key_down(Key::ShiftL, RIGHT, Shortcut::Shift);
            }
            t.cancel();
            t.key_down(Key::ShiftL, RIGHT, Shortcut::Shift);
            assert_eq!(t.key_up(Key::ShiftL), None);
        }
    }

    /// Windows repeats the key that is held: the repeat after a click must
    /// not count as a new press.
    #[test]
    fn a_cancelled_press_stays_cancelled_while_shift_is_held() {
        let held = CTRL | Shortcut::Shift;
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, RIGHT, CTRL);
        t.cancel();
        t.key_down(Key::ShiftR, RIGHT, held);
        assert_eq!(t.key_up(Key::ShiftR), None);
        // The next press counts again.
        t.key_down(Key::ShiftR, RIGHT, CTRL);
        assert_eq!(t.key_up(Key::ShiftR), Some(ReadingOrder::RightToLeft));
    }

    /// Windows: moving the mouse brings messages that FLTK has no event for,
    /// and it passes each on as "no event", with no window.
    #[test]
    fn no_event_does_not_cancel() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftL, RIGHT, CTRL);
        TOGGLE.set(t);
        assert_eq!(order_after(Event::NoEvent.bits(), false), None);
        let mut t = TOGGLE.take();
        assert_eq!(t.key_up(Key::ShiftL), Some(ReadingOrder::RightToLeft));
    }

    #[test]
    fn only_ctrl_may_be_held() {
        for state in [
            Shortcut::None,
            Shortcut::Alt,
            CTRL | Shortcut::Alt,
            CTRL | Shortcut::Meta,
        ] {
            assert_eq!(press(Key::ShiftR, RIGHT, state), None, "{state:?}");
        }
    }
}
