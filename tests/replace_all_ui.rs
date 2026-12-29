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
use app::infrastructure::buffer::{Change, ChangeLimits, buffer_text_no_leak};
use fltk::prelude::*;
use support::draw_timing::{Rig, ltr_code, rig};
use support::ui_layout::display_available;
use ui::dialogs::find::{SearchOptions, replace_all};

/// The part of `main.rs`'s loop for the messages of an edit: the colours of
/// all the edits so far come after one wait of 50 ms.
fn settle(rig: &mut Rig) {
    // fltk-rs channels share one queue.
    let (_, receiver) = fltk::app::channel::<Message>();
    let mut edited = false;
    loop {
        match receiver.recv() {
            Some(msg) => {
                rig.state.note_dequeued(&msg);
                edited |= matches!(msg, Message::BufferModified { .. });
                if matches!(
                    msg,
                    Message::BufferModified { .. } | Message::ContinueHighlight
                ) {
                    dispatch::handle_highlight(msg, &mut rig.state);
                }
            }
            None if edited => {
                edited = false;
                dispatch::handle_highlight(Message::DoRehighlight, &mut rig.state);
            }
            None => break,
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

/// Loads `text`, makes `edit`, and looks whether the text and its styles are
/// those of the same text just loaded.
fn check_colours(rig: &mut Rig, what: &str, text: &str, edit: impl FnOnce(&mut Rig)) {
    rig.load("code.rs", text);
    edit(rig);
    settle(rig);
    let found = styled(rig);
    rig.load("code.rs", &found.0);
    assert!(found == styled(rig), "the colours after {what}");
}

fn replace_cats(rig: &mut Rig, limits: ChangeLimits) -> Change {
    let opts = SearchOptions {
        case_sensitive: false,
        use_regex: false,
    };
    let mut buffer = rig.state.active_buffer();
    let editor = &mut rig.state.editor;
    let (count, change) = replace_all(&mut buffer, editor, "cat", "horse", opts, limits).unwrap();
    assert!(count > 0);
    change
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
    let (editor, limits) = (&mut rig.state.editor, ChangeLimits::default());
    let done = replace_all(&mut buffer, editor, "line", "sentence", opts, limits);
    assert_eq!(done, Ok((250, Change::CanUndo)));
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

    // The highlighter's checkpoints are 128 lines apart: the change ends in
    // the line of one.
    let cats = |lines: [usize; 2]| {
        let mut text = ltr_code(1000);
        for line in lines {
            text = text.replace(&format!("fn f{line}("), &format!("fn cat{line}("));
        }
        text
    };
    for last in [128, 256, 252, 260] {
        let what = format!("a Replace All to the line {last}");
        check_colours(&mut rig, &what, &cats([100, last]), |rig| {
            let _ = replace_cats(rig, ChangeLimits::default());
        });
    }
    for lines in [[100, 600], [600, 100]] {
        let what = format!("two edits before the wait ends, at the lines {lines:?}");
        check_colours(&mut rig, &what, &ltr_code(1000), |rig| {
            let mut buffer = rig.state.active_buffer();
            for line in lines {
                let at = buffer.text().find(&format!("fn f{line}(")).unwrap();
                buffer.insert(at as i32, "fn new() {}\n");
            }
        });
    }

    // The view, with a change that Undo keeps and one that is too large.
    for (undo, expected) in [(usize::MAX, Change::CanUndo), (1, Change::CannotUndo)] {
        let limits = ChangeLimits {
            undo,
            ..Default::default()
        };
        for scrolled_away in [false, true] {
            rig.load("code.rs", &cats([100, 900]));
            let at = place(&rig.state.active_buffer().text());
            rig.state.editor.set_insert_position(at);
            rig.state.editor.show_insert_position();
            rig.wait();
            let mut row = rig.state.editor.scroll_row();
            if scrolled_away {
                rig.state.editor.scroll(1, 0);
                rig.wait();
                assert_eq!(rig.state.editor.scroll_row(), 1);
            }
            assert_eq!(replace_cats(&mut rig, limits), expected);
            settle(&mut rig);
            rig.wait();
            let editor = &rig.state.editor;
            let cursor = editor.insert_position();
            assert_eq!(cursor, place(&editor.buffer().unwrap().text()));
            let what = format!("{expected:?}, scrolled away {scrolled_away}");
            assert!(editor.position_to_xy(cursor) != (0, 0), "in view, {what}");
            if scrolled_away {
                row = editor.scroll_row();
            }
            assert_eq!(editor.scroll_row(), row, "the row, {what}");
        }
    }
}
