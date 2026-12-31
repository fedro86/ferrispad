//! Real X events for the UI tests (T0219, T0220): a wheel notch and a key
//! press sent to FLTK's own window, so FLTK reads the button, the key and
//! its modifiers from the event as it does for a user.

use std::ffi::{c_int, c_long, c_uint, c_ulong, c_void};
use std::sync::atomic::{AtomicU64, Ordering};

use fltk::prelude::*;
use fltk::text::{TextBuffer, TextEditor};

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
    fn XSync(display: *mut c_void, discard: c_int) -> c_int;
    fn XWarpPointer(
        display: *mut c_void,
        src: c_ulong,
        dest: c_ulong,
        src_x: c_int,
        src_y: c_int,
        src_width: c_uint,
        src_height: c_uint,
        dest_x: c_int,
        dest_y: c_int,
    ) -> c_int;
    fn XDefaultRootWindow(display: *mut c_void) -> c_ulong;
    fn XTranslateCoordinates(
        display: *mut c_void,
        src: c_ulong,
        dest: c_ulong,
        src_x: c_int,
        src_y: c_int,
        dest_x: *mut c_int,
        dest_y: *mut c_int,
        child: *mut c_ulong,
    ) -> c_int;
    fn XKeysymToKeycode(display: *mut c_void, keysym: c_ulong) -> u8;
    fn XFree(data: *mut c_void) -> c_int;
    fn XDisplayKeycodes(display: *mut c_void, min: *mut c_int, max: *mut c_int) -> c_int;
    fn XGetKeyboardMapping(
        display: *mut c_void,
        first: u8,
        count: c_int,
        keysyms_per_keycode: *mut c_int,
    ) -> *mut c_ulong;
    fn XChangeKeyboardMapping(
        display: *mut c_void,
        first: c_int,
        keysyms_per_keycode: c_int,
        keysyms: *const c_ulong,
        count: c_int,
    ) -> c_int;
}

pub const XK_LEFT: u64 = 0xff51;
pub const XK_RIGHT: u64 = 0xff53;
pub const SHIFT_MASK: u32 = 1;
pub const CONTROL_MASK: u32 = 1 << 2;
/// Mod1, Alt.
pub const ALT_MASK: u32 = 1 << 3;
const BUTTON1_MASK: u32 = 1 << 8;
const MOTION_NOTIFY: c_int = 6;
const KEY_PRESS: c_int = 2;
const KEY_RELEASE: c_int = 3;
const BUTTON_PRESS: c_int = 4;
const BUTTON_RELEASE: c_int = 5;
const FOCUS_IN: c_int = 9;
const FOCUS_OUT: c_int = 10;

/// The time of the events sent, in milliseconds.
static CLOCK: AtomicU64 = AtomicU64::new(0);

/// The next click comes two seconds after the last: it is not the second one
/// of a double click.
pub fn pause() {
    CLOCK.fetch_add(2000, Ordering::Relaxed);
}

fn send(window: u64, type_: c_int, x: i32, y: i32, state: u32, detail: u32) {
    let display = fltk::app::display();
    // SAFETY: `display` is FLTK's open X connection and `window` its X
    // window; the event is a plain value Xlib copies.
    unsafe {
        let root = XDefaultRootWindow(display);
        // Where it is on the screen: an open menu reads that (T0250).
        let (mut x_root, mut y_root, mut child) = (x, y, 0);
        XTranslateCoordinates(
            display,
            window as c_ulong,
            root,
            x,
            y,
            &mut x_root,
            &mut y_root,
            &mut child,
        );
        let mut ev = XEvent { pad: [0; 24] };
        ev.input = XInputEvent {
            type_,
            serial: 0,
            send_event: 1,
            display,
            window: window as c_ulong,
            root,
            subwindow: 0,
            time: CLOCK.load(Ordering::Relaxed),
            x,
            y,
            x_root,
            y_root,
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

/// A press and release of the left button at (`x`, `y`) in `window`. FLTK
/// counts one after the other at the same place as a double click.
pub fn click(window: u64, x: i32, y: i32, state: u32) {
    send(window, BUTTON_PRESS, x, y, state, 1);
    send(window, BUTTON_RELEASE, x, y, state | BUTTON1_MASK, 1);
}

/// A press and release of the mouse button `button` (1 left, 2 middle, 3 right;
/// 6 and 7: a touchpad scrolling left and right) at (`x`, `y`) in `window`.
pub fn button(window: u64, x: i32, y: i32, button: u32) {
    send(window, BUTTON_PRESS, x, y, 0, button);
    send(window, BUTTON_RELEASE, x, y, 0, button);
}

/// The left button pressed at `from` in `window` and moved to `to`, still
/// down: [`drop`] releases it.
pub fn drag(window: u64, from: (i32, i32), to: (i32, i32)) {
    send(window, BUTTON_PRESS, from.0, from.1, 0, 1);
    send(window, MOTION_NOTIFY, to.0, to.1, BUTTON1_MASK, 0);
}

/// The left button released at `at` in `window`.
pub fn drop(window: u64, at: (i32, i32)) {
    send(window, BUTTON_RELEASE, at.0, at.1, BUTTON1_MASK, 1);
}

/// The press of button 1 at (`x`, `y`) in `window`; [`drop`] lets it go.
pub fn press(window: u64, at: (i32, i32)) {
    send(window, BUTTON_PRESS, at.0, at.1, 0, 1);
}

/// A whole drag, with the event loop run until the button is up. When it drags
/// text, FLTK stays in a loop of its own until then, and asks the X server where
/// the pointer is: the real pointer goes to `to` first, and a timeout lets the
/// button go. FLTK handles a motion after all the other events that have
/// arrived, so the release is sent a few passes of the event loop later.
pub fn drag_and_drop(window: u64, from: (i32, i32), to: (i32, i32)) {
    // SAFETY: as in `send`. A warp moves the private display's pointer only.
    unsafe {
        let display = fltk::app::display();
        XWarpPointer(display, 0, window as c_ulong, 0, 0, 0, 0, to.0, to.1);
    }
    drag(window, from, to);
    sync();
    let released = std::rc::Rc::new(std::cell::Cell::new(false));
    let done = released.clone();
    let mut passes = 0;
    fltk::app::add_timeout3(0.01, move |timeout| {
        passes += 1;
        if passes < 4 {
            fltk::app::repeat_timeout3(0.01, timeout);
        } else {
            drop(window, to);
            done.set(true);
        }
    });
    while !released.get() {
        let _ = fltk::app::wait_for(0.01);
    }
}

/// Wait until the X server has delivered every event sent so far: they are
/// then in FLTK's queue, and its next `wait_for(0.0)` handles them.
pub fn sync() {
    // SAFETY: as in `send`; 0 keeps the queued events.
    unsafe { XSync(fltk::app::display(), 0) };
}

/// The text a paste would bring.
pub fn clipboard() -> String {
    let mut scratch = TextEditor::default();
    scratch.set_buffer(TextBuffer::default());
    fltk::app::paste_text(&scratch);
    sync();
    fltk::app::check();
    let text = scratch.buffer().unwrap().text();
    fltk::app::delete_widget(scratch);
    text
}

/// The X key symbol that types `c`.
pub fn keysym_of(c: char) -> u64 {
    match c {
        ' '..='~' | '\u{a0}'..='\u{ff}' => u64::from(c),
        _ => 0x0100_0000 + u64::from(c),
    }
}

/// Gives each of `chars` a key of its own, on keys that have no symbol or are
/// for media players and the like (`XF86...`): a test can then type them with
/// [`key`] and [`keysym_of`]. It changes the X server's keyboard, so it refuses
/// any display but the private one of the gates and CI.
pub fn add_keys(chars: &[char]) {
    assert!(
        super::ui_layout::private_display(),
        "only on a private display: run the test with scripts/gates.sh"
    );
    super::ui_layout::assert_private_display_when_required("UI tests");
    let display = fltk::app::display();
    let (mut min, mut max, mut per_key) = (0, 0, 0);
    // SAFETY: FLTK's open X connection. The mapping holds `per_key` symbols
    // for each of the `count` keys asked for, and is freed once.
    let free: Vec<c_int> = unsafe {
        XDisplayKeycodes(display, &mut min, &mut max);
        let count = max - min + 1;
        let map = XGetKeyboardMapping(display, min as u8, count, &mut per_key);
        let symbols = std::slice::from_raw_parts(map, (count * per_key) as usize);
        let free = (min..)
            .zip(symbols.chunks(per_key as usize))
            .filter(|(_, key)| key.iter().all(|&s| s == 0 || s >> 16 == 0x1008))
            .map(|(code, _)| code)
            .collect();
        XFree(map.cast());
        free
    };
    assert!(free.len() >= chars.len(), "{} free keys", free.len());
    for (code, c) in free.into_iter().zip(chars) {
        // SAFETY: as above; one symbol for one key.
        unsafe { XChangeKeyboardMapping(display, code, 1, &(keysym_of(*c) as c_ulong), 1) };
    }
    sync();
}
