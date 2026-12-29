//! T0242: Undo and Redo of the Edit menu leave the text, the cursor and the view
//! that Ctrl+Z and Ctrl+Shift+Z leave. Real X events, on a private display.

#![cfg(target_os = "linux")]

#[allow(dead_code)] // the handlers of the messages this test never sends
#[path = "../src/dispatch.rs"]
mod dispatch;
mod support;

// `dispatch.rs` finds them at the root of its crate, as in `main.rs`.
use ferris_pad::{app, ui};

use app::domain::messages::Message;
use dispatch::handle_edit;
use fltk::prelude::*;
use support::draw_timing::{Rig, rig};
use support::ui_layout::display_available;
use support::x11::{self, CONTROL_MASK, SHIFT_MASK, XK_RIGHT};

/// The text, the cursor's position, its place on screen ((0, 0) when out
/// of view) and the first line shown.
type Shown = (String, i32, (i32, i32), i32);

fn shown(rig: &mut Rig) -> Shown {
    rig.wait();
    let editor = &rig.state.editor;
    let pos = editor.insert_position();
    (
        editor.buffer().unwrap().text(),
        pos,
        editor.position_to_xy(pos),
        editor.scroll_row(),
    )
}

fn key(rig: &mut Rig, key: char, state: u32) {
    x11::key(rig.state.window.raw_handle() as u64, key.into(), state);
    rig.wait();
}

/// Types "q" after the character before `at`, then undoes and redoes it
/// from the start of the text, and once more with nothing left to redo.
fn undo_and_redo(rig: &mut Rig, text: &str, at: i32, from_menu: bool) -> [Shown; 3] {
    rig.load("undo.txt", text);
    rig.state.editor.set_insert_position(at - 1);
    x11::key(rig.state.window.raw_handle() as u64, XK_RIGHT, 0);
    rig.wait();
    key(rig, 'q', 0);
    let typed = shown(rig);
    assert_eq!((typed.0.len(), typed.1), (text.len() + 1, at + 1), "typed");
    [
        (Message::EditUndo, CONTROL_MASK),
        (Message::EditRedo, CONTROL_MASK | SHIFT_MASK),
        (Message::EditRedo, CONTROL_MASK | SHIFT_MASK),
    ]
    .map(|(message, state)| {
        rig.state.editor.set_insert_position(0);
        rig.state.editor.show_insert_position();
        rig.wait();
        if from_menu {
            handle_edit(message, &mut rig.state);
        } else {
            key(rig, 'z', state);
        }
        shown(rig)
    })
}

#[test]
fn menu_undo_and_redo_go_to_the_change() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: the other tests of this binary only read source text: no
    // other thread reads the environment. Keeps AppState away from the
    // user's real folders.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if !display_available() {
        return;
    }
    let mut rig = rig();
    let _ = rig.state.editor.take_focus();
    let long: String = (1..=400).map(|n| format!("line {n}\n")).collect();
    let end = long.len() as i32 - 1;
    // The end of the Latin word: one position, two places (T0229).
    for (text, at) in [(long.as_str(), end), ("هذا FerrisPad الإصدار", 16)] {
        let [undo, redo, nothing] = undo_and_redo(&mut rig, text, at, true);
        assert!(undo.0 == text, "undo: the text is as before");
        assert_eq!(undo.1, at, "undo: the cursor is at the change");
        assert_ne!(undo.2, (0, 0), "undo: the change is in view");
        assert_eq!(redo.1, at + 1, "redo: the cursor is at the change");
        assert_ne!(redo.2, (0, 0), "redo: the change is in view");
        assert_eq!(nothing.1, 0, "nothing to redo");
        let keys = undo_and_redo(&mut rig, text, at, false);
        assert!([undo, redo, nothing] == keys, "the menu is as the keys");
    }
}
