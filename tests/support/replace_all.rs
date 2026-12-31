//! T0249: Undo and Redo over a Replace All, in an editor of its own.

use ferris_pad::app::Message;
use ferris_pad::app::controllers::hook_dispatch::{HookContext, dispatch_hook_result};
use ferris_pad::app::controllers::tabs::TabManager;
use ferris_pad::app::controllers::view::ViewController;
use ferris_pad::app::infrastructure::buffer::{
    Change, ChangeLimits, buffer_text_no_leak, change_text,
};
use ferris_pad::app::plugins::hooks::StatusMessage;
use ferris_pad::app::plugins::{HookResult, WidgetManager};
use ferris_pad::app::services::text_ops::ReplaceError;
use ferris_pad::ui::dialogs::find::{SearchOptions, replace_all};
use ferris_pad::ui::toast::ToastLevel;
use fltk::prelude::*;
use fltk::text::{TextBuffer, TextEditor};
use fltk::window::Window;

const PLAIN: SearchOptions = SearchOptions {
    case_sensitive: false,
    use_regex: false,
};
const REGEX: SearchOptions = SearchOptions {
    case_sensitive: false,
    use_regex: true,
};

fn editor_with(text: &str) -> (Window, TextEditor, TextBuffer) {
    let window = Window::new(0, 0, 400, 300, None);
    let mut editor = TextEditor::new(0, 0, 400, 300, None);
    window.end();
    let mut buffer = TextBuffer::default();
    buffer.set_text(text);
    editor.set_buffer(buffer.clone());
    (window, editor, buffer)
}

/// Undoes everything, then redoes it: `texts` are all the texts, the
/// first one first.
fn walk(buffer: &mut TextBuffer, texts: &[&str], what: &str) {
    let last = texts.len() - 1;
    let undone = (0..last).rev().map(|i| (i, true));
    for (i, undo) in undone.chain((1..=last).map(|i| (i, false))) {
        let _ = if undo {
            buffer.undo()
        } else {
            buffer.redo().map(drop)
        };
        assert_eq!(
            buffer_text_no_leak(buffer),
            texts[i],
            "{what}: text {i}, undo {undo}"
        );
    }
}

/// T0249: one Undo takes back a whole Replace All, the edits before it
/// can still be undone, and Redo does them all again.
pub fn undo_goes_back_over_replace_all() {
    for (opts, query, by, replaced) in [
        (PLAIN, "cat", "dog", "a dog, two dogs, no dog"),
        (PLAIN, "CAT", "", "a , two s, no "),
        (REGEX, "c(a)t", "[$1]", "a [a], two [a]s, no [a]"),
    ] {
        let (_window, mut editor, mut buffer) = editor_with("a cat");
        buffer.insert(5, ", two cats");
        buffer.insert(0, " ");
        buffer.remove(0, 1);
        buffer.insert(15, ", no cat");
        let done = replace_all(
            &mut buffer,
            &mut editor,
            query,
            by,
            opts,
            ChangeLimits::default(),
        )
        .unwrap();
        assert_eq!(done, (3, Change::CanUndo));
        walk(
            &mut buffer,
            &[
                "a cat",
                "a cat, two cats",
                " a cat, two cats",
                "a cat, two cats",
                "a cat, two cats, no cat",
                replaced,
            ],
            query,
        );
    }
}

/// T0249: an edit that FLTK would join to the step before, right before
/// and right after a Replace All.
pub fn replace_all_joins_no_other_step() {
    let (_window, mut editor, mut buffer) = editor_with("a cat end");
    buffer.remove(5, 9);
    let _ = replace_all(
        &mut buffer,
        &mut editor,
        "cat",
        "dog",
        PLAIN,
        ChangeLimits::default(),
    )
    .unwrap();
    buffer.insert(5, "s");
    let texts = ["a cat end", "a cat", "a dog", "a dogs"];
    walk(&mut buffer, &texts, "typed on");

    let (_window, mut editor, mut buffer) = editor_with("a cat");
    let _ = replace_all(
        &mut buffer,
        &mut editor,
        "cat",
        "",
        PLAIN,
        ChangeLimits::default(),
    )
    .unwrap();
    buffer.remove(1, 2);
    walk(&mut buffer, &["a cat", "a ", "a"], "deleted on");
}

/// T0249: a text from a plugin is one undo step too. The cursor stays on its
/// character, or as far into the changed part.
pub fn a_whole_new_text_is_one_undo_step() {
    for (old, new, cursor, expected) in [
        ("a cat, x", "a horse, x", 7, 9),
        ("a cat, x", "a horse, x", 1, 1),
        ("a cat, x", "a horse, x", 4, 4),
        ("a cat, x", "a horse, x", 5, 7),
        ("a cat, x", "a é, x", 3, 2),
        ("a cat, x", "a cat, x", 4, 4),
    ] {
        let (_window, mut editor, mut buffer) = editor_with(old);
        editor.set_insert_position(cursor);
        buffer.select(0, 5);
        let change = change_text(
            &mut buffer,
            &mut editor,
            old.into(),
            new,
            None,
            ChangeLimits::default(),
        );
        assert_eq!(change, Change::CanUndo);
        assert_eq!(buffer_text_no_leak(&buffer), new);
        assert_eq!(editor.insert_position(), expected, "{new:?} from {cursor}");
        if old != new {
            // It could end inside a character of the new text.
            assert_eq!(buffer.selection_position(), None, "{new:?}: selected");
            walk(&mut buffer, &[old, new], new);
        }
    }
}

/// T0249: a new text that the editor cannot hold is refused. The document,
/// its undo steps, the selection and the cursor stay.
pub fn a_text_over_the_limit_is_refused() {
    let limits = |text| ChangeLimits { text, undo: 100 };
    for (opts, by) in [(PLAIN, "horse"), (REGEX, "horse"), (REGEX, "$0$0")] {
        let (_window, mut editor, mut buffer) = editor_with("a cat");
        buffer.insert(5, ", 2 cats");
        editor.set_insert_position(4);
        buffer.select(1, 3);
        let mut replace = |text| {
            let cat = "cat";
            replace_all(&mut buffer, &mut editor, cat, by, opts, limits(text))
        };
        let new_len = "a , 2 s".len() + 2 * by.replace("$0", "cat").len();
        assert_eq!(replace(new_len - 1), Err(ReplaceError::TooLong), "{by}");
        assert_eq!(buffer.selection_position(), Some((1, 3)));
        assert_eq!(editor.insert_position(), 4);
        walk(&mut buffer, &["a cat", "a cat, 2 cats"], "refused");
        let done = replace_all(&mut buffer, &mut editor, "cat", by, opts, limits(new_len));
        assert_eq!(done, Ok((2, Change::CanUndo)), "{by} at the limit");
    }

    let (_window, mut editor, mut buffer) = editor_with("a");
    buffer.insert(1, "b");
    let (old, new) = ("ab".to_string(), "abc");
    let change = change_text(&mut buffer, &mut editor, old, new, None, limits(2));
    assert_eq!(change, Change::Refused);
    walk(&mut buffer, &["a", "ab"], "a text from a plugin");
    let old = "ab".to_string();
    let change = change_text(&mut buffer, &mut editor, old, new, None, limits(3));
    assert_eq!(change, Change::CanUndo);
}

/// T0249: Undo keeps what a change takes out and what it puts in, each up to
/// a limit. Over it there is nothing to undo, and the caller is told.
pub fn a_change_over_the_undo_limit_is_not_kept() {
    for (by, undo, expected) in [
        ("birds", 5, Change::CanUndo),
        ("birds", 4, Change::CannotUndo),
        ("x", 3, Change::CanUndo),
        ("x", 2, Change::CannotUndo),
    ] {
        let (_window, mut editor, mut buffer) = editor_with("a ");
        buffer.insert(2, "cat");
        let limits = ChangeLimits { text: 100, undo };
        let done = replace_all(&mut buffer, &mut editor, "cat", by, PLAIN, limits);
        assert_eq!(done, Ok((1, expected)), "{by:?}, at most {undo}");
        let new = format!("a {by}");
        assert_eq!(buffer_text_no_leak(&buffer), new);
        assert_eq!(editor.insert_position(), 0);
        if expected == Change::CanUndo {
            walk(&mut buffer, &["a ", "a cat", &new], by);
        } else {
            walk(&mut buffer, &[&new, &new], "nothing to undo");
        }
    }
}

/// T0249: there is one toast, and the last message stays on it. A plugin does
/// not say "Formatted" of a text that was refused, nor in the place of the
/// notice that nothing can be undone.
pub fn a_plugin_message_does_not_hide_the_notice() {
    let plugins = "Tidy: Formatted".to_string();
    let notice = |change: Change| change.warning().unwrap();
    for (text, undo, new_text, expected) in [
        (100, 100, "abc", vec![plugins.clone()]),
        (100, 2, "abc", vec![plugins, notice(Change::CannotUndo)]),
        (2, 100, "", vec![notice(Change::Refused)]),
    ] {
        let (sender, receiver) = fltk::app::channel::<Message>();
        let mut tab_manager = TabManager::new(sender);
        tab_manager.add_untitled();
        let buffer = tab_manager.active_doc().unwrap().buffer.clone();
        let (_window, mut editor, _) = editor_with("");
        editor.set_buffer(buffer.clone());
        let mut context = HookContext {
            tab_manager: &mut tab_manager,
            view: &mut ViewController::new(editor, false, false, false),
            widget_manager: &mut WidgetManager::new(),
            sender,
            approved_commands: Vec::new(),
        };
        let result = HookResult {
            modified_content: Some("abc".to_string()),
            status_message: Some(StatusMessage {
                level: ToastLevel::Success,
                text: "Formatted".to_string(),
            }),
            ..Default::default()
        };
        let limits = ChangeLimits { text, undo };
        dispatch_hook_result(result, "tidy", &mut context, limits);
        assert_eq!(buffer_text_no_leak(&buffer), new_text);
        let mut toasts = Vec::new();
        while let Some(message) = receiver.recv() {
            if let Message::ToastShow(_, text) = message {
                toasts.push(text);
            }
        }
        assert_eq!(toasts, expected, "{limits:?}");
    }
}
