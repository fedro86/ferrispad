//! Ctrl + Right Shift and Ctrl + Left Shift: the document's reading order
//! (T0231), as in Windows Notepad.
//!
//! Which Shift it is, is read when it goes down. The order changes when it
//! comes up again, and only if nothing else was pressed in between: neither
//! Ctrl+Shift+S nor Ctrl+Shift+click changes it. Nor does Ctrl+Shift+Esc on
//! Windows, which keeps the press of Esc for itself (T0257).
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
    /// `another_down`: a key that is neither Ctrl nor Shift is down, or has
    /// only just come up.
    ///
    /// Windows gives no press of the keys it keeps for itself (Ctrl+Shift+Esc)
    /// or for a program that registered them, only their release (T0257). So
    /// the release of another key cancels as its press does. When Shift comes
    /// up first, that key is still down.
    fn key_up(&mut self, key: Key, another_down: bool) -> Option<ReadingOrder> {
        let shift = matches!(key, Key::ShiftL | Key::ShiftR);
        if another_down || !(shift || matches!(key, Key::ControlL | Key::ControlR)) {
            self.cancel();
        }
        if !shift {
            return None;
        }
        match std::mem::take(self) {
            Self::Waiting(order, _) => Some(order),
            Self::Up | Self::Cancelled => None,
        }
    }
}

/// Whether the Windows key code `vk` is of another key than Ctrl and Shift.
/// The codes before Backspace are the mouse's buttons. 0xF0 to 0xFD are states
/// of a Japanese keyboard, and one of a pair may always read as down.
#[cfg(any(windows, test))]
fn is_another_key(vk: u16) -> bool {
    matches!(vk, 0x08..=0xFE) && !matches!(vk, 0x10 | 0x11 | 0xA0..=0xA3 | 0xF0..=0xFD)
}

/// Whether a key that is neither Ctrl nor Shift is down, also one whose press
/// Windows kept from FerrisPad. When FerrisPad is late to read the release of
/// Shift, that key can be up again: then its own release is the next message
/// of the keyboard.
///
/// `GetAsyncKeyState`, because `GetKeyState` follows the messages FerrisPad
/// gets, and the press is not among them.
#[cfg(windows)]
fn another_key_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows::Win32::UI::WindowsAndMessaging::{
        MSG, PM_NOREMOVE, PeekMessageW, WM_KEYFIRST, WM_KEYLAST, WM_KEYUP, WM_SYSKEYUP,
    };
    let down = (0..=0xFF)
        .filter(|vk| is_another_key(*vk))
        // SAFETY: takes a key code and only reads the state of the keyboard.
        // The highest bit, the sign, says that the key is down.
        .any(|vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0);
    let mut next = MSG::default();
    down || (
        // SAFETY: `next` is a valid MSG to write to, and the message stays in
        // this thread's queue.
        unsafe { PeekMessageW(&mut next, None, WM_KEYFIRST, WM_KEYLAST, PM_NOREMOVE) }.as_bool()
            && matches!(next.message, WM_KEYUP | WM_SYSKEYUP)
            && u16::try_from(next.wParam.0).is_ok_and(is_another_key)
    )
}

/// Elsewhere no key is known to be kept this way.
#[cfg(not(windows))]
fn another_key_down() -> bool {
    false
}

thread_local! {
    static TOGGLE: Cell<ShiftToggle> = const { Cell::new(ShiftToggle::Up) };
}

/// Follows `event`, which FLTK is about to dispatch: the reading order to
/// set, when it ends a Ctrl + Shift press. `in_text`: the keyboard is in the
/// editor or in a pane of the split view. It is not while another window has
/// it, so leaving FerrisPad cancels the press too.
pub(super) fn order_after(event: c_int, in_text: bool) -> Option<ReadingOrder> {
    follow(event, app::event_key(), in_text, another_key_down)
}

/// `order_after` for `key`. `another_key_down` is asked only when the answer
/// counts, at the release of a waiting Shift: never in ordinary typing.
fn follow(
    event: c_int,
    key: Key,
    in_text: bool,
    another_key_down: impl FnOnce() -> bool,
) -> Option<ReadingOrder> {
    // Windows: a message that FLTK has no event for, as a move of the mouse
    // brings. It comes with no window, so `in_text` says nothing.
    if event == Event::NoEvent.bits() {
        return None;
    }
    let waiting_shift_up = event == Event::KeyUp.bits()
        && in_text
        && matches!(key, Key::ShiftL | Key::ShiftR)
        && matches!(TOGGLE.get(), ShiftToggle::Waiting(..));
    // Asked before the toggle is read: Windows may send a message meanwhile.
    let another_down = waiting_shift_up && another_key_down();
    let mut toggle = TOGGLE.get();
    let mut order = None;
    if event == Event::KeyDown.bits() {
        let shifts = [Key::ShiftL, Key::ShiftR].map(app::event_key_down);
        toggle.key_down(key, shifts, app::event_state());
    } else if event == Event::KeyUp.bits() {
        order = toggle.key_up(key, another_down);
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
        t.key_up(key, false)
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
        assert!(t.key_up(Key::ShiftR, false).is_some());
        assert_eq!(t.key_up(Key::ShiftR, false), None);
    }

    #[test]
    fn another_key_in_between_cancels() {
        for other in [Key::from_char('s'), Key::Tab, Key::Right, Key::AltL] {
            let mut t = ShiftToggle::default();
            t.key_down(Key::ShiftR, RIGHT, CTRL);
            t.key_down(other, RIGHT, CTRL | Shortcut::Shift);
            assert_eq!(t.key_up(other, false), None);
            assert_eq!(t.key_up(Key::ShiftR, false), None, "{other:?}");
        }
    }

    #[test]
    fn shift_can_come_up_after_ctrl() {
        for ctrl in [Key::ControlL, Key::ControlR] {
            let mut t = ShiftToggle::default();
            t.key_down(Key::ShiftR, RIGHT, CTRL);
            assert_eq!(t.key_up(ctrl, false), None);
            assert_eq!(
                t.key_up(Key::ShiftR, false),
                Some(ReadingOrder::RightToLeft),
                "{ctrl:?}"
            );
        }
    }

    #[test]
    fn held_keys_that_repeat_are_one_press() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftR, RIGHT, CTRL);
        t.key_down(Key::ShiftR, RIGHT, CTRL | Shortcut::Shift);
        t.key_down(Key::ControlL, RIGHT, CTRL | Shortcut::Shift);
        assert_eq!(
            t.key_up(Key::ShiftR, false),
            Some(ReadingOrder::RightToLeft)
        );
    }

    /// Windows goes on repeating a held Shift after Ctrl came up, under the
    /// name of the left one.
    #[test]
    fn a_shift_that_repeats_after_ctrl_came_up_is_one_press() {
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftL, RIGHT, CTRL | Shortcut::Shift);
        t.key_down(Key::ShiftL, RIGHT, CTRL | Shortcut::Shift);
        assert_eq!(t.key_up(Key::ControlL, false), None);
        t.key_down(Key::ShiftL, RIGHT, Shortcut::Shift);
        t.key_down(Key::ShiftL, RIGHT, Shortcut::Shift);
        assert_eq!(
            t.key_up(Key::ShiftL, false),
            Some(ReadingOrder::RightToLeft)
        );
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
            assert_eq!(t.key_up(other, false), None, "{first:?} {held:?}");
        }
        // The same Shift again.
        let mut t = ShiftToggle::default();
        t.key_down(Key::ShiftL, RIGHT, CTRL);
        assert!(t.key_up(Key::ShiftL, false).is_some());
        t.key_down(Key::ShiftL, RIGHT, Shortcut::Shift);
        assert_eq!(t.key_up(Key::ShiftL, false), None);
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
            assert_eq!(t.key_up(Key::ShiftL, false), None);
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
        assert_eq!(t.key_up(Key::ShiftR, false), None);
        // The next press counts again.
        t.key_down(Key::ShiftR, RIGHT, CTRL);
        assert_eq!(
            t.key_up(Key::ShiftR, false),
            Some(ReadingOrder::RightToLeft)
        );
    }

    /// Windows keeps the press of Esc in Ctrl + Shift + Esc (Task Manager) for
    /// itself, and of any key that a program registered for the whole system
    /// (T0257). These are the events recorded there, with Shift up last.
    #[test]
    fn a_key_whose_press_windows_kept_cancels() {
        let held = CTRL | Shortcut::Shift;
        for shifts in [RIGHT, LEFT] {
            for taken in [Key::Escape, Key::from_char('k')] {
                let mut t = ShiftToggle::default();
                t.key_down(Key::ControlL, NONE, CTRL);
                t.key_down(Key::ShiftL, shifts, held);
                assert_eq!(t.key_up(taken, false), None);
                // Shift held on repeats: still not a new press.
                t.key_down(Key::ShiftL, shifts, held);
                assert_eq!(t.key_up(Key::ShiftL, false), None, "{taken:?} {shifts:?}");
                // The next press counts again.
                t.key_down(Key::ShiftL, shifts, held);
                assert!(t.key_up(Key::ShiftL, false).is_some());
            }
        }
    }

    /// The same keys with Shift up first: nothing has come of Esc by then, but
    /// Windows says that a key is down.
    #[test]
    fn shift_up_while_a_kept_key_is_down_sets_no_order() {
        for shifts in [RIGHT, LEFT] {
            let mut t = ShiftToggle::default();
            t.key_down(Key::ControlL, NONE, CTRL);
            t.key_down(Key::ShiftL, shifts, CTRL | Shortcut::Shift);
            assert_eq!(t.key_up(Key::ShiftL, true), None, "{shifts:?}");
            assert_eq!(t.key_up(Key::Escape, false), None);
            assert_eq!(t.key_up(Key::ControlL, false), None);
        }
    }

    /// What `follow` says to `event` of `key` with the toggle at `toggle`, and
    /// whether it asked for the other keys, which `another_down` answers.
    fn followed(
        toggle: ShiftToggle,
        event: Event,
        key: Key,
        in_text: bool,
        another_down: bool,
    ) -> (Option<ReadingOrder>, bool) {
        TOGGLE.set(toggle);
        let mut asked = false;
        let order = follow(event.bits(), key, in_text, || {
            asked = true;
            another_down
        });
        TOGGLE.take();
        (order, asked)
    }

    const RTL_WAITS: ShiftToggle =
        ShiftToggle::Waiting(ReadingOrder::RightToLeft, (Key::ShiftL, RIGHT));

    #[test]
    fn a_waiting_shift_asks_for_the_other_keys() {
        for shift in [Key::ShiftL, Key::ShiftR] {
            let up = |down| followed(RTL_WAITS, Event::KeyUp, shift, true, down);
            assert_eq!(up(false), (Some(ReadingOrder::RightToLeft), true));
            assert_eq!(up(true), (None, true));
        }
    }

    /// Ordinary typing, and every release that sets no order anyway.
    #[test]
    fn nothing_else_asks_for_the_other_keys() {
        for (toggle, event, key, in_text) in [
            (ShiftToggle::Up, Event::KeyUp, Key::from_char('a'), true),
            (ShiftToggle::Up, Event::KeyUp, Key::ShiftL, true),
            (ShiftToggle::Cancelled, Event::KeyUp, Key::ShiftL, true),
            (RTL_WAITS, Event::KeyUp, Key::ControlL, true),
            (RTL_WAITS, Event::KeyUp, Key::Escape, true),
            (RTL_WAITS, Event::KeyUp, Key::ShiftL, false),
            (RTL_WAITS, Event::Push, Key::ShiftL, true),
        ] {
            assert_eq!(
                followed(toggle, event, key, in_text, false),
                (None, false),
                "{toggle:?} {event:?} {key:?} {in_text}"
            );
        }
    }

    /// Windows may send FerrisPad a message while it is asked.
    #[test]
    fn a_cancel_while_asking_counts() {
        TOGGLE.set(RTL_WAITS);
        let order = follow(Event::KeyUp.bits(), Key::ShiftL, true, || {
            TOGGLE.set(ShiftToggle::Cancelled);
            false
        });
        TOGGLE.take();
        assert_eq!(order, None);
    }

    #[test]
    fn which_windows_key_codes_are_another_key() {
        // Backspace, Alt, Esc, K, F24 and the last code.
        for vk in [0x08, 0x12, 0x1B, 0x4B, 0x87, 0xFE] {
            assert!(is_another_key(vk), "{vk:#x}");
        }
        // The mouse's buttons, Shift, Ctrl, the Japanese states, no key.
        for vk in [
            0x00, 0x01, 0x06, 0x10, 0x11, 0xA0, 0xA1, 0xA2, 0xA3, 0xF0, 0xF3, 0xF4, 0xFD, 0xFF,
        ] {
            assert!(!is_another_key(vk), "{vk:#x}");
        }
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
        assert_eq!(
            t.key_up(Key::ShiftL, false),
            Some(ReadingOrder::RightToLeft)
        );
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
