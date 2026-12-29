//! T0249: Undo and Redo over a Replace All, in an editor of its own.

use ferris_pad::app::infrastructure::buffer::{buffer_text_no_leak, change_text};
use ferris_pad::ui::dialogs::find::{SearchOptions, replace_all};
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
        let done = replace_all(&mut buffer, &mut editor, query, by, opts).unwrap();
        assert_eq!((done.count, done.can_undo), (3, true));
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
    replace_all(&mut buffer, &mut editor, "cat", "dog", PLAIN).unwrap();
    buffer.insert(5, "s");
    let texts = ["a cat end", "a cat", "a dog", "a dogs"];
    walk(&mut buffer, &texts, "typed on");

    let (_window, mut editor, mut buffer) = editor_with("a cat");
    replace_all(&mut buffer, &mut editor, "cat", "", PLAIN).unwrap();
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
        ("a cat, x", "a é, x", 3, 2),
        ("a cat, x", "a cat, x", 4, 4),
    ] {
        let (_window, mut editor, mut buffer) = editor_with(old);
        editor.set_insert_position(cursor);
        buffer.select(0, 5);
        assert!(change_text(&mut buffer, &mut editor, old.into(), new, None));
        assert_eq!(buffer_text_no_leak(&buffer), new);
        assert_eq!(editor.insert_position(), expected, "{new:?} from {cursor}");
        if old != new {
            // It could end inside a character of the new text.
            assert_eq!(buffer.selection_position(), None, "{new:?}: selected");
            walk(&mut buffer, &[old, new], new);
        }
    }
}
