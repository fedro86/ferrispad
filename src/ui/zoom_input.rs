//! The mouse and keys that zoom the editor (T0219).
//!
//! View → Zoom's menu shortcuts are Ctrl+= (Zoom In), Ctrl+- (Zoom Out)
//! and Ctrl+0 (Reset Zoom), rebindable like every built-in shortcut. Two
//! more inputs are read here, as in Notepad and the browsers:
//! - Ctrl + the mouse wheel over an editor pane (the main editor, the split
//!   view's panes): up zooms in, down zooms out;
//! - Ctrl and "+" (Shift+= on a US keyboard, its own key on many others)
//!   and the keypad's "+", "-" and "0".
//!
//! Ctrl is the Control key on every system, as for FerrisPad's other
//! shortcuts: on macOS FLTK reports Command as Meta, not Ctrl.

use fltk::app::MouseWheel;
use fltk::enums::{Key, Shortcut};

use crate::app::domain::zoom::ZoomStep;

/// Ctrl held, and neither Alt nor Meta (Cmd). Shift does not matter: it
/// gives "+" on a US keyboard.
fn ctrl_only(state: Shortcut) -> bool {
    state.contains(Shortcut::Ctrl) && !state.intersects(Shortcut::Alt | Shortcut::Meta)
}

/// The zoom step of a wheel turn `dy` with the modifiers `state`: Ctrl +
/// wheel up zooms in, down zooms out. Without Ctrl the wheel scrolls.
pub fn wheel_zoom_step(state: Shortcut, dy: MouseWheel) -> Option<ZoomStep> {
    if !ctrl_only(state) {
        return None;
    }
    match dy {
        MouseWheel::Up => Some(ZoomStep::In),
        MouseWheel::Down => Some(ZoomStep::Out),
        _ => None,
    }
}

/// FLTK's keypad keys are the ASCII key plus `FL_KP` (0xff80).
const KP: i32 = 0xff80;

/// The zoom step of a key press the menu's shortcuts do not take: Ctrl and
/// "+" (the key `key`, or the text `text` it types) or the keypad's "+",
/// "-" and "0". The main keys "=", "-" and "0" are left to the menu, so a
/// rebound shortcut is never fired twice.
pub fn key_zoom_alias(state: Shortcut, key: Key, text: &str) -> Option<ZoomStep> {
    if !ctrl_only(state) {
        return None;
    }
    let bits = key.bits();
    if bits == KP + i32::from(b'+') {
        Some(ZoomStep::In)
    } else if bits == KP + i32::from(b'-') {
        Some(ZoomStep::Out)
    } else if bits == KP + i32::from(b'0') {
        Some(ZoomStep::Reset)
    } else if bits == i32::from(b'+') || text == "+" {
        Some(ZoomStep::In)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_wheel_needs_ctrl() {
        assert_eq!(
            wheel_zoom_step(Shortcut::Ctrl, MouseWheel::Up),
            Some(ZoomStep::In)
        );
        assert_eq!(
            wheel_zoom_step(Shortcut::Ctrl, MouseWheel::Down),
            Some(ZoomStep::Out)
        );
        assert_eq!(
            wheel_zoom_step(Shortcut::Ctrl | Shortcut::Shift, MouseWheel::Up),
            Some(ZoomStep::In)
        );
        assert_eq!(wheel_zoom_step(Shortcut::None, MouseWheel::Up), None);
        assert_eq!(wheel_zoom_step(Shortcut::Shift, MouseWheel::Down), None);
        assert_eq!(wheel_zoom_step(Shortcut::Meta, MouseWheel::Up), None);
        assert_eq!(
            wheel_zoom_step(Shortcut::Ctrl | Shortcut::Alt, MouseWheel::Up),
            None
        );
        assert_eq!(wheel_zoom_step(Shortcut::Ctrl, MouseWheel::Left), None);
        assert_eq!(wheel_zoom_step(Shortcut::Ctrl, MouseWheel::None), None);
    }

    #[test]
    fn zoom_key_aliases() {
        let kp = |c: u8| Key::from_i32(KP + i32::from(c));
        let ctrl = Shortcut::Ctrl;
        let shift = Shortcut::Ctrl | Shortcut::Shift;
        assert_eq!(key_zoom_alias(ctrl, kp(b'+'), "+"), Some(ZoomStep::In));
        assert_eq!(key_zoom_alias(ctrl, kp(b'-'), "-"), Some(ZoomStep::Out));
        assert_eq!(key_zoom_alias(ctrl, kp(b'0'), "0"), Some(ZoomStep::Reset));
        // US keyboard: Shift+= types "+".
        assert_eq!(
            key_zoom_alias(shift, Key::from_char('='), "+"),
            Some(ZoomStep::In)
        );
        // Its own "+" key (Italian, German).
        assert_eq!(
            key_zoom_alias(ctrl, Key::from_char('+'), ""),
            Some(ZoomStep::In)
        );
        // The menu's own shortcuts are not aliases.
        assert_eq!(key_zoom_alias(ctrl, Key::from_char('='), "="), None);
        assert_eq!(key_zoom_alias(ctrl, Key::from_char('-'), "-"), None);
        assert_eq!(key_zoom_alias(ctrl, Key::from_char('0'), "0"), None);
        // Without Ctrl, or with Cmd, "+" is just a key.
        assert_eq!(key_zoom_alias(Shortcut::None, kp(b'+'), "+"), None);
        assert_eq!(
            key_zoom_alias(Shortcut::Meta, Key::from_char('+'), "+"),
            None
        );
    }
}
