//! T0224 (a spike): Ctrl + Right Shift lays the editor's paragraphs out
//! right to left, Ctrl + Left Shift goes back to the default (each line in
//! its own direction, from the left), and in a right-to-left
//! paragraph the cursor and clicks follow the visual order computed by the
//! bidi hook (Rust, `unicode-bidi`) in the patched FLTK.
//!
//! Builds the real main window and `AppState` (as `main.rs` does), installs
//! the editor's real event handler, and sends real X key presses to the
//! window. Needs a display: like `tests/line_endings_ui.rs` it is skipped
//! without one unless `FERRISPAD_REQUIRE_UI_TESTS=1` (the gates and CI run
//! it under `xvfb-run`, on a private display). X11 only.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use ferris_pad::app::domain::document::FileText;
use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::build_menu;
use ferris_pad::ui::rtl_toggle::{Direction, direction};
use fltk::prelude::*;
use fltk::text::PositionType;
use support::ui_layout::display_available;
use support::x11;

const XK_SHIFT_L: u64 = 0xffe1;
const XK_SHIFT_R: u64 = 0xffe2;
const XK_Z: u64 = 0x007a;
const XK_LEFT: u64 = 0xff51;

/// Line 1 Arabic (13 characters, 2 bytes each but the space), line 2
/// Latin.
const TEXT: &str = "مرحبا بالعالم\nHello world\n";
const LINE2: i32 = "مرحبا بالعالم\n".len() as i32;

#[test]
fn ctrl_shift_sets_the_reading_order() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function. Keeps
    // AppState (themes, plugins, session, settings) away from the user's
    // real dirs.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if display_available() {
        run();
    }
}

fn run() {
    let settings = AppSettings {
        tabs_enabled: true,
        word_wrap_enabled: false,
        ..AppSettings::default()
    };
    let (sender, receiver) = fltk::app::channel::<Message>();
    let mut w = build_main_window(
        true,
        &sender,
        TreePanelPosition::default(),
        ScreenRect::new(0, 0, 800, 600),
    );
    let registry = ShortcutRegistry::from_settings(&settings.shortcut_overrides);
    build_menu(&mut w.menu, &sender, &settings, false, true, &registry);
    let shared = Rc::new(RefCell::new(settings.clone()));
    let mut state = AppState::new(
        w.editor_container,
        w.wind.clone(),
        w.menu.clone(),
        w.flex.clone(),
        w.update_banner_frame.clone(),
        sender,
        shared.clone(),
        false,
        settings.line_numbers_enabled,
        settings.word_wrap_enabled,
        true,
        w.tab_bar,
        "default".to_string(),
    );
    state.bind_active_buffer();
    ferris_pad::ui::editor_container::install_editor_handler(
        &mut state.editor,
        shared.clone(),
        state.new_line_ending.clone(),
        sender,
    );
    state.apply_settings(settings.clone(), false);
    w.wind.end();
    w.wind.show();
    let pump = || {
        for _ in 0..15 {
            fltk::app::wait_for(0.02).unwrap();
            while receiver.recv().is_some() {}
        }
    };
    pump();
    let xid = w.wind.raw_handle() as u64;
    state
        .tab_manager
        .active_doc_mut()
        .expect("the document")
        .load_text(&FileText::from_file(TEXT.to_string()));
    state.editor.set_insert_position(0);
    let _ = state.editor.take_focus();
    pump();
    let ctrl = x11::CONTROL_MASK;
    let x_of = |state: &AppState, pos: i32| state.editor.position_to_xy(pos).0;
    // The byte position after `chars` characters of line 1.
    let ar = |chars: usize| -> i32 { TEXT.char_indices().nth(chars).map_or(0, |(i, _)| i) as i32 };

    assert_eq!(direction(&state.editor), Direction::Auto);
    let latin_ltr = x_of(&state, LINE2 + 3);
    // Left to right, line 1 is one right-to-left run at the left margin:
    // its logical start at the run's right end.
    assert!(
        x_of(&state, ar(0)) > x_of(&state, ar(3)),
        "LTR: the Arabic run reads right to left"
    );

    // Ctrl + Right Shift, pressed and released: right to left.
    x11::press(xid, XK_SHIFT_R, ctrl);
    x11::release(xid, XK_SHIFT_R, ctrl | x11::SHIFT_MASK);
    pump();
    assert_eq!(
        direction(&state.editor),
        Direction::Rtl,
        "Ctrl + Right Shift"
    );
    let right = state.editor.x() + state.editor.w();
    let start = x_of(&state, ar(0));
    let third = x_of(&state, ar(3));
    let end = x_of(&state, ar(13));
    assert!(
        start > third && third > end,
        "RTL: {start} > {third} > {end}"
    );
    assert!(
        right - start < 40,
        "line 1 starts at the right edge: {start} of {right}"
    );
    // The Latin line is right-aligned and still reads left to right.
    let (h, e) = (x_of(&state, LINE2), x_of(&state, LINE2 + 11));
    assert!(h < e && right - e < 40, "Latin line: {h}..{e} of {right}");
    assert_ne!(
        x_of(&state, LINE2 + 3),
        latin_ltr,
        "the Latin line moved right"
    );

    // A click between two letters lands between them (FLTK's own
    // xy_to_position, through the bidi layout).
    let y = state.editor.position_to_xy(ar(3)).1 + 2;
    assert_eq!(
        state.editor.xy_to_position(third, y, PositionType::Cursor),
        ar(3)
    );
    assert_eq!(
        state
            .editor
            .xy_to_position(end - 30, y, PositionType::Cursor),
        ar(13),
        "left of the line: its end"
    );

    // Left moves on in reading order in a right-to-left paragraph.
    state.editor.set_insert_position(ar(0));
    x11::key(xid, XK_LEFT, 0);
    pump();
    assert_eq!(
        state.editor.insert_position(),
        ar(1),
        "Left: the next character"
    );

    // Ctrl + Left Shift with Z in between (Ctrl+Shift+Z): no change.
    x11::press(xid, XK_SHIFT_L, ctrl);
    x11::press(xid, XK_Z, ctrl | x11::SHIFT_MASK);
    x11::release(xid, XK_Z, ctrl | x11::SHIFT_MASK);
    x11::release(xid, XK_SHIFT_L, ctrl | x11::SHIFT_MASK);
    pump();
    assert_eq!(
        direction(&state.editor),
        Direction::Rtl,
        "Ctrl+Shift+Z does not toggle"
    );

    // Ctrl + Left Shift: the default again, the Latin line where it was.
    x11::press(xid, XK_SHIFT_L, ctrl);
    x11::release(xid, XK_SHIFT_L, ctrl | x11::SHIFT_MASK);
    pump();
    assert_eq!(
        direction(&state.editor),
        Direction::Auto,
        "Ctrl + Left Shift"
    );
    assert_eq!(x_of(&state, LINE2 + 3), latin_ltr);
}
