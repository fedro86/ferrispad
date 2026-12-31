//! T0242, T0250, T0256: Undo, Redo, Cut, Copy, Paste and Select All of the Edit menu.
//! Real X events, on a private display.

#![cfg(target_os = "linux")]

#[allow(dead_code)] // the handlers of the messages this test never sends
#[path = "../src/dispatch.rs"]
mod dispatch;
mod support;

// `dispatch.rs` finds them at the root of its crate, as in `main.rs`.
use ferris_pad::{app, ui};

use app::domain::messages::Message;
use app::plugins::widgets::{SplitPane, SplitViewRequest};
use dispatch::handle_edit;
use fltk::group::Flex;
use fltk::prelude::*;
use fltk::text::{TextBuffer, TextDisplay, TextEditor};
use support::draw_timing::{Rig, rig};
use support::ui_layout::display_available;
use support::x11::{self, CONTROL_MASK, SHIFT_MASK, XK_RIGHT};
use ui::menu::menu_bar_label_widths;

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
            handle_edit(message, &rig.state, &rig.split_panel);
        } else {
            key(rig, 'z', state);
        }
        shown(rig)
    })
}

/// One test function: FLTK stays on one thread.
#[test]
fn edit_menu_commands() {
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
    menu_undo_and_redo_go_to_the_change(&mut rig);
    menu_undo_and_redo_drop_the_selection(&mut rig);
    menu_acts_on_the_text_with_the_focus(&mut rig);
}

/// T0242: Undo and Redo of the menu leave the text, the cursor and the
/// view that Ctrl+Z and Ctrl+Shift+Z leave.
fn menu_undo_and_redo_go_to_the_change(rig: &mut Rig) {
    let _ = rig.state.editor.take_focus();
    let long: String = (1..=400).map(|n| format!("line {n}\n")).collect();
    let end = long.len() as i32 - 1;
    // The end of the Latin word: one position, two places (T0229).
    for (text, at) in [(long.as_str(), end), ("هذا FerrisPad الإصدار", 16)] {
        let [undo, redo, nothing] = undo_and_redo(rig, text, at, true);
        assert!(undo.0 == text, "undo: the text is as before");
        assert_eq!(undo.1, at, "undo: the cursor is at the change");
        assert_ne!(undo.2, (0, 0), "undo: the change is in view");
        assert_eq!(redo.1, at + 1, "redo: the cursor is at the change");
        assert_ne!(redo.2, (0, 0), "redo: the change is in view");
        assert_eq!(nothing.1, 0, "nothing to redo");
        let keys = undo_and_redo(rig, text, at, false);
        assert!([undo, redo, nothing] == keys, "the menu is as the keys");
    }
}

const XK_DOWN: u64 = 0xff54;
const XK_RETURN: u64 = 0xff0d;

/// The middle of the title "Edit" in the menu bar: 16 px around each label.
fn edit_title(rig: &Rig) -> i32 {
    let labels = menu_bar_label_widths(&rig.state.menu);
    labels[0] + 16 + (labels[1] + 16) / 2
}

/// T0256: Undo and Redo with text selected before, after or across the change
/// leave no selection, from the menu as with the keys, so the next letter
/// typed replaces nothing.
fn menu_undo_and_redo_drop_the_selection(rig: &mut Rig) {
    const SHORT: &str = "one three";
    const LONG: &str = "one two three";
    let title = edit_title(rig);
    let mut failures = Vec::new();
    // The change is "two ", from 4 to 8. The selections are of the text before
    // the command.
    for (n, state, before, after, selections) in [
        (0, CONTROL_MASK, LONG, SHORT, [(0, 3), (8, 13), (2, 10)]),
        (
            1,
            CONTROL_MASK | SHIFT_MASK,
            SHORT,
            LONG,
            [(0, 3), (4, 9), (2, 6)],
        ),
    ] {
        for (from, to) in selections {
            let results = [true, false].map(|from_menu| {
                rig.load("selected.txt", SHORT);
                let _ = rig.state.editor.take_focus();
                let mut buffer = rig.state.active_buffer();
                buffer.insert(4, "two ");
                if before == SHORT {
                    buffer.undo().unwrap();
                }
                assert_eq!(buffer.text(), before);
                buffer.select(from, to);
                let command = COMMANDS[n].0;
                if from_menu {
                    choose(rig, title, n, command);
                } else {
                    key(rig, 'z', state);
                }
                let left = (buffer.text(), buffer.selection_position());
                key(rig, 'q', 0);
                let what = format!("{command}, {from}..{to} selected, menu: {from_menu}");
                if left != (after.into(), None) {
                    failures.push(format!("{what}: {left:?}"));
                }
                if buffer.text().replacen('q', "", 1) != after {
                    failures.push(format!("{what}, then q: {:?}", buffer.text()));
                }
                (left, buffer.text())
            });
            if results[0] != results[1] {
                failures.push(format!("the menu is not as the key: {results:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Edit's first six items, in the menu's order, and what each leaves of
/// [`prepare`]'s text where it may change it: the text, the selection.
const COMMANDS: [(&str, &str, &str); 6] = [
    ("Undo", "one", ""),
    ("Redo", "zero one two", ""),
    ("Cut", " two", ""),
    ("Copy", "one two", "one"),
    ("Paste", "clip two", ""),
    ("Select All", "one two", "one two"),
];

/// "one two", a step to undo and a step to redo.
fn prepare(buffer: &mut TextBuffer) {
    buffer.set_text("one");
    buffer.insert(3, " two");
    buffer.insert(0, "zero ");
    buffer.undo().unwrap();
}

fn text_and_selection(buffer: &TextBuffer) -> (String, String) {
    (buffer.text(), buffer.selection_text())
}

/// The text after one undo, and after two redos: the whole undo list.
fn undo_list(buffer: &mut TextBuffer) -> [String; 2] {
    let _ = buffer.undo();
    let undone = buffer.text();
    let _ = buffer.redo();
    let _ = buffer.redo();
    [undone, buffer.text()]
}

/// Handles the events sent so far, and the Edit messages they bring, as
/// the main loop does: after the menu has closed. Their number.
fn main_loop(rig: &mut Rig) -> usize {
    let (_, receiver) = fltk::app::channel::<Message>();
    let mut handled = 0;
    x11::sync();
    for _ in 0..3 {
        fltk::app::check();
        while let Some(message) = receiver.recv() {
            if matches!(
                message,
                Message::EditUndo
                    | Message::EditRedo
                    | Message::EditCut
                    | Message::EditCopy
                    | Message::EditPaste
                    | Message::SelectAll
            ) {
                assert!(fltk::app::grab().is_none(), "the menu is closed");
                handle_edit(message, &rig.state, &rig.split_panel);
                handled += 1;
            }
        }
        x11::sync();
    }
    handled
}

/// Picks Edit's item `n`, from 0: a click on the title, at `edit_title`, then
/// down to the item.
fn choose(rig: &mut Rig, edit_title: i32, n: usize, what: &str) {
    let xid = rig.state.window.raw_handle() as u64;
    x11::button(xid, edit_title, 12, 1);
    for _ in 0..=n {
        x11::key(xid, XK_DOWN, 0);
    }
    x11::key(xid, XK_RETURN, 0);
    assert_eq!(main_loop(rig), 1, "{what}: one message");
}

/// Opens a split view over the whole editor, as a diff tab does. Its
/// left and its right pane.
fn open_split(rig: &mut Rig, read_only: bool) -> (TextDisplay, TextEditor) {
    let request = SplitViewRequest {
        right: SplitPane {
            read_only,
            ..SplitPane::default()
        },
        ..SplitViewRequest::default()
    };
    rig.split_panel.show_request_with_syntax(
        1,
        &request,
        None,
        None,
        &[],
        (30, 30, 30),
        (220, 220, 220),
        fltk::enums::Font::Courier,
        14,
    );
    let panel = rig.split_panel.widget();
    // SAFETY: `build_main_window` puts the panel in a `Flex` column.
    let mut column = unsafe { Flex::from_widget_ptr(panel.parent().unwrap().as_widget_ptr()) };
    column.fixed(panel, column.h());
    column.recalc();
    let row = panel.child(panel.children() - 1).unwrap();
    let row = row.as_group().unwrap();
    let pane = |back| row.child(row.children() - back).unwrap().as_widget_ptr();
    // SAFETY: `SplitPanel::new` builds the panes as these widgets.
    unsafe {
        (
            TextDisplay::from_widget_ptr(pane(2)),
            TextEditor::from_widget_ptr(pane(1)),
        )
    }
}

/// T0250: the six commands, chosen in the menu with the mouse and the
/// keyboard, act on the text that has the focus. The document behind a
/// split view keeps its text, its undo list and its modified mark.
fn menu_acts_on_the_text_with_the_focus(rig: &mut Rig) {
    let xid = rig.state.window.raw_handle() as u64;
    let edit_title = edit_title(rig);
    let mut failures = Vec::new();
    for place in ["editor", "left pane", "read-only pane", "editable pane"] {
        let mut document = rig.state.active_buffer();
        let mut target = document.clone();
        let mut at = (rig.state.editor.x() + 100, rig.state.editor.y() + 50);
        if place != "editor" {
            let (left, right) = open_split(rig, place == "read-only pane");
            rig.pump();
            let (pane, buffer) = if place == "left pane" {
                (left.as_base_widget(), left.buffer())
            } else {
                (right.as_base_widget(), right.buffer())
            };
            target = buffer.unwrap();
            at = (pane.x() + 100, pane.y() + 50);
        }
        let read_only = matches!(place, "left pane" | "read-only pane");
        x11::button(xid, at.0, at.1, 1);
        rig.wait();
        for (n, (command, text, selection)) in COMMANDS.into_iter().enumerate() {
            let what = format!("{place}, {command}");
            prepare(&mut document);
            document.select(4, 7);
            if place != "editor" {
                prepare(&mut target);
            }
            target.select(0, 3);
            let doc = rig.state.tab_manager.active_doc_mut().unwrap();
            doc.mark_clean();
            fltk::app::copy("clip");

            choose(rig, edit_title, n, &what);

            let mut check = |name: &str, got: String, want: String| {
                if got != want {
                    failures.push(format!("{what}: {name}: {got:?}, not {want:?}"));
                }
            };
            let changes = !matches!(command, "Copy" | "Select All");
            let expected = if read_only && changes {
                ("one two", "one")
            } else {
                (text, selection)
            };
            check(
                "the text with the focus",
                format!("{:?}", text_and_selection(&target)),
                format!("{expected:?}"),
            );
            let copies = command == "Copy" || (command == "Cut" && !read_only);
            let copied = if copies { "one" } else { "clip" };
            check("the clipboard", x11::clipboard(), copied.into());
            let modified = rig.state.tab_manager.active_doc().unwrap().is_dirty();
            if place == "editor" {
                check("modified", modified.to_string(), changes.to_string());
            } else {
                check(
                    "the document modified",
                    modified.to_string(),
                    "false".into(),
                );
                check(
                    "the document",
                    format!("{:?}", text_and_selection(&document)),
                    format!("{:?}", ("one two", "two")),
                );
                check(
                    "the document's undo list",
                    undo_list(&mut document).join(", "),
                    "one, zero one two".into(),
                );
            }
        }
        if read_only {
            target.unselect();
            fltk::app::copy("clip");
            let what = format!("{place}, Copy with nothing selected");
            let copy = COMMANDS.iter().position(|c| c.0 == "Copy").unwrap();
            choose(rig, edit_title, copy, &what);
            let got = x11::clipboard();
            if got != "clip" {
                failures.push(format!("{what}: the clipboard: {got:?}"));
            }
        }
    }

    // The left pane has no undo, cut or paste key of its own: the menu
    // takes the shortcut.
    let (left, _) = open_split(rig, false);
    left.buffer().unwrap().set_text("a pane's text");
    rig.pump();
    x11::button(xid, left.x() + 100, left.y() + 50, 1);
    rig.wait();
    let mut document = rig.state.active_buffer();
    for (name, key, mask) in [
        ("Ctrl+Z", 'z', CONTROL_MASK),
        ("Ctrl+Shift+Z", 'z', CONTROL_MASK | SHIFT_MASK),
        ("Ctrl+X", 'x', CONTROL_MASK),
        ("Ctrl+V", 'v', CONTROL_MASK),
    ] {
        prepare(&mut document);
        document.select(4, 7);
        x11::key(xid, key.into(), mask);
        assert_eq!(main_loop(rig), 1, "{name}: one message");
        let got = text_and_selection(&document);
        if got != ("one two".into(), "two".into()) {
            failures.push(format!("left pane, {name}: the document: {got:?}"));
        }
    }
    // With the view still open, the editor gets them back.
    let _ = rig.state.editor.take_focus();
    handle_edit(Message::SelectAll, &rig.state, &rig.split_panel);
    assert_eq!(document.selection_text(), document.text(), "the editor");
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));

    // With no document open only a pane has a text.
    let id = rig.state.tab_manager.active_id().unwrap();
    rig.state.tab_manager.remove(id);
    handle_edit(Message::EditCut, &rig.state, &rig.split_panel);
    x11::button(xid, left.x() + 100, left.y() + 50, 1);
    rig.wait();
    let pane = left.buffer().unwrap();
    handle_edit(Message::SelectAll, &rig.state, &rig.split_panel);
    assert_eq!(pane.selection_text(), "a pane's text");
}
