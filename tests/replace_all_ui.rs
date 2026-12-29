//! T0249: Replace All, its Undo and its Redo in the real main window: the
//! colours are those of the new text, the cursor stays at its place and in
//! view, and the document shows unsaved changes.

#![cfg(target_os = "linux")]

#[allow(dead_code)] // the handlers of the messages this test never sends
#[path = "../src/dispatch.rs"]
mod dispatch;
mod support;

// `dispatch.rs` finds them at the root of its crate, as in `main.rs`.
use ferris_pad::{app, ui};

use app::domain::messages::Message;
use app::infrastructure::buffer::buffer_text_no_leak;
use fltk::prelude::*;
use support::draw_timing::{Rig, ltr_code, rig};
use support::ui_layout::display_available;
use ui::dialogs::find::{SearchOptions, replace_all};

/// The part of `main.rs`'s loop for the messages of an edit.
fn settle(rig: &mut Rig) {
    // fltk-rs channels share one queue.
    let (_, receiver) = fltk::app::channel::<Message>();
    while let Some(msg) = receiver.recv() {
        rig.state.note_dequeued(&msg);
        let edited = matches!(msg, Message::BufferModified { .. });
        if edited || matches!(msg, Message::ContinueHighlight) {
            dispatch::handle_highlight(msg, &mut rig.state);
        }
        if edited {
            // The app waits 50 ms.
            dispatch::handle_highlight(Message::DoRehighlight, &mut rig.state);
        }
        fltk::app::check();
    }
}

/// The text and its styles.
fn styled(rig: &Rig) -> (String, String) {
    let doc = rig.state.tab_manager.active_doc().unwrap();
    [&doc.buffer, &doc.style_buffer]
        .map(buffer_text_no_leak)
        .into()
}

#[test]
fn replace_all_keeps_the_colours_and_the_place() {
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
    // Long enough for several of the highlighter's checkpoints.
    let before = ltr_code(1000);
    let after = before.replace("line", "sentence");
    rig.load("code.rs", &after);
    let expected = styled(&rig);
    rig.load("code.rs", &before);
    let first = styled(&rig);
    let doc = rig.state.tab_manager.active_doc().unwrap();
    doc.mark_clean();

    let place = |text: &str| text.find("// note 601").unwrap() as i32;
    rig.state.editor.set_insert_position(place(&before));
    rig.state.editor.show_insert_position();
    rig.wait();
    let row = rig.state.editor.scroll_row();
    assert!(row > 400, "scrolled down, to {row}");

    let mut buffer = rig.state.active_buffer();
    let opts = SearchOptions {
        case_sensitive: false,
        use_regex: false,
    };
    let done = replace_all(&mut buffer, &mut rig.state.editor, "line", "sentence", opts);
    assert_eq!(done.unwrap().count, 250);
    settle(&mut rig);
    let editor = &rig.state.editor;
    assert_eq!(editor.insert_position(), place(&after), "the cursor");
    assert_eq!(editor.scroll_row(), row, "the view");
    assert!(rig.state.tab_manager.active_doc().unwrap().is_dirty());
    assert!(styled(&rig) == expected, "the text and colours");

    rig.state.active_buffer().undo().unwrap();
    settle(&mut rig);
    assert!(styled(&rig) == first, "the text and colours after Undo");
    rig.state.active_buffer().redo().unwrap();
    settle(&mut rig);
    assert!(styled(&rig) == expected, "the text and colours after Redo");
}
