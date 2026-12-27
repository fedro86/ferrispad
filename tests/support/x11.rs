//! Real X events for the UI tests (T0219, T0220): a wheel notch and a key
//! press sent to FLTK's own window, so FLTK reads the button, the key and
//! its modifiers from the event as it does for a user.

use std::ffi::{c_int, c_long, c_uint, c_ulong, c_void};

/// `XButtonEvent` and `XKeyEvent` share this layout; `detail` is the
/// button or the keycode.
#[repr(C)]
#[derive(Clone, Copy)]
struct XInputEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut c_void,
    window: c_ulong,
    root: c_ulong,
    subwindow: c_ulong,
    time: c_ulong,
    x: c_int,
    y: c_int,
    x_root: c_int,
    y_root: c_int,
    state: c_uint,
    detail: c_uint,
    same_screen: c_int,
}

/// Xlib's `XFocusChangeEvent`.
#[repr(C)]
#[derive(Clone, Copy)]
struct XFocusEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut c_void,
    window: c_ulong,
    mode: c_int,
    detail: c_int,
}

/// Xlib's `XEvent`: 24 longs.
#[repr(C)]
union XEvent {
    input: XInputEvent,
    focus: XFocusEvent,
    pad: [c_long; 24],
}

unsafe extern "C" {
    fn XSendEvent(
        display: *mut c_void,
        window: c_ulong,
        propagate: c_int,
        mask: c_long,
        event: *mut XEvent,
    ) -> c_int;
    fn XFlush(display: *mut c_void) -> c_int;
    fn XDefaultRootWindow(display: *mut c_void) -> c_ulong;
    fn XKeysymToKeycode(display: *mut c_void, keysym: c_ulong) -> u8;
}

pub const SHIFT_MASK: u32 = 1;
pub const CONTROL_MASK: u32 = 1 << 2;
/// Mod1, Alt.
pub const ALT_MASK: u32 = 1 << 3;
const KEY_PRESS: c_int = 2;
const KEY_RELEASE: c_int = 3;
const BUTTON_PRESS: c_int = 4;
const BUTTON_RELEASE: c_int = 5;
const FOCUS_IN: c_int = 9;
const FOCUS_OUT: c_int = 10;

fn send(window: u64, type_: c_int, x: i32, y: i32, state: u32, detail: u32) {
    let display = fltk::app::display();
    // SAFETY: `display` is FLTK's open X connection and `window` its X
    // window; the event is a plain value Xlib copies.
    unsafe {
        let mut ev = XEvent { pad: [0; 24] };
        ev.input = XInputEvent {
            type_,
            serial: 0,
            send_event: 1,
            display,
            window: window as c_ulong,
            root: XDefaultRootWindow(display),
            subwindow: 0,
            time: 0,
            x,
            y,
            x_root: x,
            y_root: y,
            state,
            detail,
            same_screen: 1,
        };
        // Mask 0: delivered to the window's owner, whatever it selects.
        XSendEvent(display, window as c_ulong, 0, 0, &mut ev);
        XFlush(display);
    }
}

/// A wheel notch at (`x`, `y`) in `window`: button 4 is up, 5 down.
pub fn wheel(window: u64, x: i32, y: i32, up: bool, state: u32) {
    let button = if up { 4 } else { 5 };
    send(window, BUTTON_PRESS, x, y, state, button);
    send(window, BUTTON_RELEASE, x, y, state, button);
}

/// A click of the left button at (`x`, `y`) in `window`.
pub fn click(window: u64, x: i32, y: i32) {
    send(window, BUTTON_PRESS, x, y, 0, 1);
    send(window, BUTTON_RELEASE, x, y, 0, 1);
}

/// A press and release of the key `keysym` with `state` held.
pub fn key(window: u64, keysym: u64, state: u32) {
    key_event(window, keysym, state, true);
    key_event(window, keysym, state, false);
}

/// The key `keysym` going down (`press`) or coming up, with `state` held
/// before it.
pub fn key_event(window: u64, keysym: u64, state: u32, press: bool) {
    let display = fltk::app::display();
    // SAFETY: as in `send`.
    let code = unsafe { XKeysymToKeycode(display, keysym as c_ulong) };
    assert_ne!(code, 0, "no keycode for keysym {keysym:#x}");
    let type_ = if press { KEY_PRESS } else { KEY_RELEASE };
    send(window, type_, 10, 10, state, u32::from(code));
}

/// `window` gets the keyboard, or loses it.
pub fn focus(window: u64, gets_it: bool) {
    let display = fltk::app::display();
    // SAFETY: as in `send`.
    unsafe {
        let mut ev = XEvent { pad: [0; 24] };
        ev.focus = XFocusEvent {
            type_: if gets_it { FOCUS_IN } else { FOCUS_OUT },
            serial: 0,
            send_event: 1,
            display,
            window: window as c_ulong,
            mode: 0,
            detail: 0,
        };
        XSendEvent(display, window as c_ulong, 0, 0, &mut ev);
        XFlush(display);
    }
}
