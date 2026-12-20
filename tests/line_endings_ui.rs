//! T0220: Enter types the document's own line ending, the status bar names
//! it, Format → Line Endings checks it and converts the text.
//!
//! Builds the real main window, menu and `AppState` (as `main.rs` does),
//! installs the editor's real event handler, and sends real X key presses
//! (Return, KP_Enter) to the window, so FLTK delivers them to the editor as
//! it does for a user. Needs a display: like `tests/zoom_wheel.rs` it is
//! skipped without one unless `FERRISPAD_REQUIRE_UI_TESTS=1` (the gates and
//! CI run it under `xvfb-run`, on a private display). X11 only.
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
use ferris_pad::app::infrastructure::buffer::buffer_text_no_leak;
use ferris_pad::app::services::line_endings::LineEnding;
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::{build_menu, line_ending_path};
use fltk::prelude::*;
use support::ui_layout::display_available;
use support::x11;

const XK_RETURN: u64 = 0xff0d;
const XK_KP_ENTER: u64 = 0xff8d;

#[test]
fn enter_types_the_documents_line_ending() {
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
    for _ in 0..40 {
        fltk::app::wait_for(0.02).unwrap();
    }
    while receiver.recv().is_some() {}
    let xid = w.wind.raw_handle() as u64;

    // Pump FLTK until the X events sent are read.
    let pump = || {
        for _ in 0..15 {
            fltk::app::wait_for(0.02).unwrap();
            while receiver.recv().is_some() {}
        }
    };
    let text = |state: &AppState| buffer_text_no_leak(&state.active_buffer());
    let checked = |state: &AppState| -> Vec<LineEnding> {
        LineEnding::ALL
            .into_iter()
            .filter(|&e| {
                state
                    .menu
                    .find_item(&line_ending_path(e))
                    .is_some_and(|item| item.value())
            })
            .collect()
    };
    // The text loaded as a file's, the cursor at `cursor`, the loop's
    // per-iteration sync run; the status bar's label.
    let load = |state: &mut AppState, content: &str, cursor: i32| {
        state
            .tab_manager
            .active_doc_mut()
            .expect("the document")
            .load_text(&FileText::from_file(content.to_string()));
        state.editor.set_insert_position(cursor);
        let _ = state.editor.take_focus();
        state.line_ending_status()
    };
    // Enter (Return or the keypad's), as the user presses it.
    let enter = |state: &mut AppState, keysym: u64| {
        x11::key(xid, keysym, 0);
        pump();
        state.line_ending_status()
    };

    // A CRLF file: Enter types CRLF, and the file stays Windows (CRLF).
    assert_eq!(
        load(&mut state, "one\r\ntwo\r\n", 3),
        Some("Windows (CRLF)")
    );
    assert_eq!(checked(&state), [LineEnding::Crlf]);
    let label = enter(&mut state, XK_RETURN);
    assert_eq!(text(&state), "one\r\n\r\ntwo\r\n", "Return in a CRLF file");
    assert_eq!(label, Some("Windows (CRLF)"));
    assert_eq!(state.editor.insert_position(), 5, "after the CRLF");
    enter(&mut state, XK_KP_ENTER);
    assert_eq!(text(&state), "one\r\n\r\n\r\ntwo\r\n", "KP_Enter");
    // A selection is replaced, as FLTK's own Enter replaces it.
    let len = state.active_buffer().length();
    state.active_buffer().select(len - 5, len - 2);
    enter(&mut state, XK_RETURN);
    assert_eq!(text(&state), "one\r\n\r\n\r\n\r\n\r\n", "the selection");

    // A CR file types CR; a mixed file its majority, as the status bar
    // shows "Mixed" and the menu checks none.
    load(&mut state, "a\rb\r", 1);
    enter(&mut state, XK_RETURN);
    assert_eq!(text(&state), "a\r\rb\r", "Return in a CR file");
    x11::key(xid, XK_RETURN, x11::SHIFT_MASK);
    pump();
    assert_eq!(text(&state), "a\r\r\rb\r", "Shift+Return");
    // Review of #452: Ctrl and Alt + Enter type it too (no command is
    // bound to Enter), where FLTK's own typed an LF.
    for (mask, what) in [(x11::CONTROL_MASK, "Ctrl"), (x11::ALT_MASK, "Alt")] {
        load(&mut state, "a\rb\r", 1);
        x11::key(xid, XK_RETURN, mask);
        pump();
        assert_eq!(text(&state), "a\r\rb\r", "{what}+Return");
    }
    assert_eq!(checked(&state), [LineEnding::Cr]);
    assert_eq!(load(&mut state, "a\rb\rc\nd", 1), Some("Mixed"));
    assert!(checked(&state).is_empty(), "{:?}", checked(&state));
    enter(&mut state, XK_RETURN);
    assert_eq!(text(&state), "a\r\rb\rc\nd", "the majority, CR");
    load(&mut state, "a\r\nb\nc\n", 1);
    enter(&mut state, XK_RETURN);
    assert_eq!(text(&state), "a\n\r\nb\nc\n", "the majority, LF");

    // An LF file and a new one (one line, no line ending yet): FLTK's own
    // Enter, LF; on Windows a new document's would be CRLF (the platform's,
    // `LineEnding::platform`, unit-tested).
    load(&mut state, "a\nb", 1);
    enter(&mut state, XK_RETURN);
    assert_eq!(text(&state), "a\n\nb");
    assert_eq!(
        load(&mut state, "", 0),
        Some(LineEnding::platform().label())
    );
    assert_eq!(checked(&state), [LineEnding::platform()]);
    enter(&mut state, XK_RETURN);
    assert_eq!(text(&state), LineEnding::platform().as_str());

    // Review of #452: a line ending chosen for a text with no line break
    // yet is kept: the status bar and the menu show it, Enter types it.
    assert_eq!(load(&mut state, "one line", 8), Some("Unix (LF)"));
    state.set_line_ending(LineEnding::Cr);
    assert_eq!(state.line_ending_status(), Some("Macintosh (CR)"));
    assert_eq!(checked(&state), [LineEnding::Cr]);
    let _ = state.editor.take_focus();
    enter(&mut state, XK_RETURN);
    assert_eq!(text(&state), "one line\r", "the chosen CR");
    assert_eq!(state.line_ending_status(), Some("Macintosh (CR)"));

    // Format → Line Endings: the whole text in one edit, the menu checks
    // the new one, the document shows unsaved changes, one Undo restores
    // every byte.
    const CRLF: &str = "one\r\ntwo\r\n\r\nthree";
    load(&mut state, CRLF, 5);
    state.set_line_ending(LineEnding::Lf);
    assert_eq!(text(&state), "one\ntwo\n\nthree");
    assert_eq!(state.editor.insert_position(), 4, "still on the 't'");
    assert_eq!(state.line_ending_status(), Some("Unix (LF)"));
    assert_eq!(checked(&state), [LineEnding::Lf]);
    assert!(state.tab_manager.active_doc().unwrap().is_dirty());
    let _ = state.active_buffer().undo();
    assert_eq!(text(&state), CRLF, "one undo");
    assert_eq!(state.line_ending_status(), Some("Windows (CRLF)"));
    assert_eq!(checked(&state), [LineEnding::Crlf]);

    // Review of #452: with no tab open, a click on an item (FLTK checks
    // it) is undone: no document, no check.
    let ids: Vec<_> = state.tab_manager.documents().iter().map(|d| d.id).collect();
    for id in ids {
        state.tab_manager.remove(id);
    }
    assert_eq!(state.tab_manager.count(), 0);
    if let Some(mut item) = state.menu.find_item(&line_ending_path(LineEnding::Cr)) {
        item.set();
    }
    state.set_line_ending(LineEnding::Cr);
    assert_eq!(state.line_ending_status(), None);
    assert!(checked(&state).is_empty(), "{:?}", checked(&state));
}
