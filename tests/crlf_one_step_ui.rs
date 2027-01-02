//! T0278: in a text with Windows line endings the cursor never stands between
//! the CR and the LF, and no edit takes the two apart: they are one step for
//! the keys and the mouse, and one thing to delete.
//!
//! Builds the real main window and `AppState`, and sends real X events to the
//! editor and to an editable pane of a split view (see `line_endings_ui.rs`:
//! X11 only, one test function, a private display). The same steps go through
//! left-to-right and right-to-left text and paragraphs, wrapped or not.

#![cfg(target_os = "linux")]

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::plugins::widgets::{SplitDisplayMode, SplitPane, SplitViewRequest};
use ferris_pad::app::services::bidi::set_paragraph_rtl;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::split_panel::SplitPanel;
use fltk::prelude::*;
use fltk::text::{TextEditor, WrapMode};
use support::ui_layout::display_available;
use support::x11::{self, CONTROL_MASK, SHIFT_MASK, XK_LEFT, XK_RIGHT};

/// What a step does. `Next` and `Back` are the arrow keys that go on and back
/// in the text, each to the side that it reads to.
#[derive(Clone, Copy, Debug)]
enum Do {
    Key(u64, u32),
    Next(u32),
    Back(u32),
    /// `Next` over the first word.
    Over,
    /// The text put on the clipboard, then Ctrl+V.
    Paste(&'static str),
    /// So many clicks beside the end of the first line.
    ClickEnd(usize),
    /// A drag from the start of the first line to beside its end.
    DragLine,
    /// What is selected, which is in the second line, dropped there.
    DropAtEnd,
}
use Do::{Back, ClickEnd, DragLine, DropAtEnd, Key, Next, Over, Paste};

const X: Do = Key(b'x' as u64, 0);
const ENTER: Do = Key(0xff0d, 0);
const BACKSPACE: Do = Key(0xff08, 0);
const DELETE: Do = Key(0xffff, 0);
const INSERT: Do = Key(0xff63, 0);
const END: Do = Key(0xff57, 0);
const UP: Do = Key(0xff52, 0);
const DOWN: Do = Key(0xff54, 0);
const UNDO: Do = Key(b'z' as u64, CONTROL_MASK);

/// The text before, the steps, and the text after. A and B are words, `⏎` is
/// CR LF, `|` is the cursor and `[` and `]` are the ends of the selection.
const CASES: &[(&str, &[Do], &str)] = &[
    // The table of the ticket.
    ("|A⏎B⏎", &[END, X], "Ax|⏎B⏎"),
    ("|A⏎B⏎", &[ClickEnd(1), X], "Ax|⏎B⏎"),
    ("|A⏎B⏎", &[Over, Next(0), X], "A⏎x|B⏎"),
    ("|A⏎B⏎", &[END, ENTER, X], "A⏎x|⏎B⏎"),
    ("A⏎|B⏎", &[BACKSPACE], "A|B⏎"),
    ("A|⏎B⏎", &[DELETE], "A|B⏎"),
    // One step, both ways, and at empty lines.
    ("A|⏎B⏎", &[Next(0)], "A⏎|B⏎"),
    ("A⏎|B⏎", &[Back(0)], "A|⏎B⏎"),
    ("A|⏎⏎B⏎", &[Next(0)], "A⏎|⏎B⏎"),
    ("A⏎|⏎B⏎", &[Next(0)], "A⏎⏎|B⏎"),
    ("A⏎|⏎B⏎", &[Back(0)], "A|⏎⏎B⏎"),
    ("A⏎|⏎B⏎", &[DELETE], "A⏎|B⏎"),
    ("A⏎⏎|B⏎", &[BACKSPACE], "A⏎|B⏎"),
    ("A|⏎B⏎", &[DELETE, UNDO], "A⏎|B⏎"),
    ("A⏎|B⏎", &[BACKSPACE, UNDO], "A⏎|B⏎"),
    ("A|⏎B⏎", &[X, DELETE, UNDO], "Ax⏎|B⏎"),
    // By words, and up and down from the end of a longer line.
    ("A|⏎B⏎", &[Next(CONTROL_MASK)], "A⏎|B⏎"),
    ("A⏎|B⏎", &[Back(CONTROL_MASK)], "|A⏎B⏎"),
    ("AB|⏎A⏎", &[DOWN], "AB⏎A|⏎"),
    ("A⏎AB|⏎", &[UP], "A|⏎AB⏎"),
    // Selections.
    ("|A⏎B⏎", &[Key(0xff57, SHIFT_MASK)], "[A]|⏎B⏎"),
    ("A|⏎B⏎", &[Next(SHIFT_MASK)], "A[⏎]|B⏎"),
    ("A⏎|B⏎", &[Back(SHIFT_MASK)], "A|[⏎]B⏎"),
    ("|A⏎B⏎", &[DragLine], "[A]|⏎B⏎"),
    ("|A⏎B⏎", &[DragLine, X], "x|⏎B⏎"),
    ("|A⏎B⏎", &[ClickEnd(2)], "A[⏎]|B⏎"),
    // The application's own selection, of a match of Find for "\n", made longer.
    ("A\r[\n]|xB⏎", &[Next(SHIFT_MASK)], "A[⏎x]|B⏎"),
    // What is put at the end of a line.
    ("|A⏎B⏎", &[END, Paste("B")], "AB|⏎B⏎"),
    ("A⏎[B]|⏎", &[DropAtEnd], "AB|⏎⏎"),
    ("A|⏎B⏎", &[INSERT, X, X, INSERT], "Axx|⏎B⏎"),
    // A lone CR is a character of its own, as it was, and so is a lone LF.
    ("A|\rB\n", &[Next(0)], "A\r|B\n"),
    ("A|\rB\n", &[DELETE], "A|B\n"),
    ("A\r|B\n", &[BACKSPACE], "A|B\n"),
    ("A|\r\r⏎B", &[DELETE], "A|\r⏎B"),
    ("A|\nB\n", &[Next(0)], "A\n|B\n"),
    ("A|\nB\n", &[DELETE], "A|B\n"),
    ("|A\nB\n", &[ClickEnd(2)], "A[\n]|B\n"),
    // An edit that puts a CR before an LF.
    ("A\rx|\nB", &[BACKSPACE], "A|⏎B"),
];

/// The text of `marked` with the two words, the cursor and the selection.
fn unmark(marked: &str, (a, b): (&str, &str)) -> (String, i32, Option<(i32, i32)>) {
    let mut text = String::new();
    let (mut cursor, mut start, mut selection) = (0, 0, None);
    for c in marked.chars() {
        let at = text.len() as i32;
        match c {
            'A' => text.push_str(a),
            'B' => text.push_str(b),
            '⏎' => text.push_str("\r\n"),
            '|' => cursor = at,
            '[' => start = at,
            ']' => selection = Some((start, at)),
            _ => text.push(c),
        }
    }
    (text, cursor, selection)
}

struct Place<'a> {
    name: String,
    editor: TextEditor,
    words: (&'a str, &'a str),
    /// The text reads to the left.
    left: bool,
    /// The paragraphs start at the right.
    rtl: bool,
}

#[test]
fn the_cursor_never_stands_inside_a_line_ending() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
        // No input method of the caller's desktop: the keys type by themselves.
        std::env::set_var("XMODIFIERS", "@im=none");
    }
    if display_available() {
        run();
    }
}

fn run() {
    let settings = AppSettings::default();
    let (sender, receiver) = fltk::app::channel::<Message>();
    let mut w = build_main_window(
        true,
        &sender,
        TreePanelPosition::default(),
        ScreenRect::new(0, 0, 900, 700),
    );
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
        shared,
        state.new_line_ending.clone(),
        sender,
    );
    state.apply_settings(settings, false);
    w.wind.end();
    w.wind.show();
    for _ in 0..40 {
        fltk::app::wait_for(0.02).unwrap(); // until the window is drawn
    }
    let window = w.wind.raw_handle() as u64;
    let mut failures = Vec::new();

    for (script, words, left) in [
        ("Latin", ("hello", "world"), false),
        ("Hebrew", ("שלום", "עולם"), true),
    ] {
        for (rtl, wrap) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut place = Place {
                name: format!("{script}, right to left {rtl}, wrap {wrap}"),
                editor: state.editor.clone(),
                words,
                left,
                rtl,
            };
            set_paragraph_rtl(&mut place.editor, rtl);
            let mode = [WrapMode::None, WrapMode::AtBounds][usize::from(wrap)];
            place.editor.wrap_mode(mode, 0);
            for case in CASES {
                if place.has_these_steps(case) {
                    place.check(case, window, &mut failures, || {
                        while receiver.recv().is_some() {}
                        state.line_ending_status();
                    });
                }
            }
            place.ends_share_a_place(&mut failures);
        }
    }
    set_paragraph_rtl(&mut state.editor, false);

    // An editable pane. Its Enter is FLTK's own, an LF.
    show_pane(&mut state, &mut w.split_panel);
    let mut parent = w.right_col.clone().unwrap_or_else(|| w.flex.clone());
    parent.fixed(w.split_panel.widget(), w.split_panel.current_height());
    parent.recalc();
    let pane = Place {
        name: "a pane".to_string(),
        editor: right_pane(&w.split_panel),
        words: ("hello", "world"),
        left: false,
        rtl: false,
    };
    for &(before, steps, after) in CASES {
        let after = if steps.iter().any(|d| matches!(d, Key(0xff0d, _))) {
            "A\nx|⏎B⏎"
        } else {
            after
        };
        pane.check(&(before, steps, after), window, &mut failures, || {
            while receiver.recv().is_some() {}
        });
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

impl Place<'_> {
    /// In a line that reads against its paragraph a click beside it finds its
    /// start. There, and in Hebrew around a lone CR, the arrow keys go another way
    /// (`rtl_cursor_ui.rs`).
    fn has_these_steps(&self, (before, steps, _): &(&str, &[Do], &str)) -> bool {
        let mouse = |d: &Do| matches!(d, ClickEnd(_) | DragLine | DropAtEnd);
        let arrow = |d: &Do| matches!(d, Next(_) | Back(_) | Over);
        if self.left != self.rtl && steps.iter().any(mouse) {
            return false;
        }
        !(steps.iter().any(arrow) && (self.rtl && !self.left || self.left && before.contains('\r')))
    }

    fn check(
        &self,
        &(before, steps, after): &(&str, &[Do], &str),
        window: u64,
        failures: &mut Vec<String>,
        mut handle: impl FnMut(),
    ) {
        let mut editor = self.editor.clone();
        let mut buffer = editor.buffer().unwrap();
        let mut settle = || {
            for _ in 0..3 {
                x11::sync();
                fltk::app::check();
                handle();
            }
        };
        let (text, cursor, selection) = unmark(before, self.words);
        buffer.set_text(&text);
        buffer.unselect();
        editor.set_insert_position(cursor);
        if let Some((start, end)) = selection {
            buffer.select(start, end);
        }
        let _ = editor.take_focus();
        settle();
        for &step in steps {
            self.act(step, window);
            settle();
        }
        let found = (
            buffer.text(),
            editor.insert_position(),
            buffer.selection_position().filter(|(s, e)| s != e),
        );
        let expected = unmark(after, self.words);
        if found != expected {
            failures.push(format!(
                "{}: {before:?} {steps:?}: {found:?}, not {expected:?}",
                self.name
            ));
        }
    }

    fn act(&self, step: Do, window: u64) {
        x11::pause();
        let editor = &self.editor;
        let y = editor.y() + 12;
        let left = editor.x() + editor.linenumber_width() + 8;
        let right = editor.x() + editor.w() - 30;
        let end = if self.rtl { left } else { right };
        let (next, back) = if self.left {
            (XK_LEFT, XK_RIGHT)
        } else {
            (XK_RIGHT, XK_LEFT)
        };
        match step {
            Key(key, state) => x11::key(window, key, state),
            Next(state) => x11::key(window, next, state),
            Back(state) => x11::key(window, back, state),
            Over => (0..self.words.0.chars().count()).for_each(|_| x11::key(window, next, 0)),
            Paste(text) => {
                let (a, b) = self.words;
                fltk::app::copy(&text.replace('A', a).replace('B', b));
                x11::key(window, u64::from(b'v'), CONTROL_MASK);
            }
            ClickEnd(times) => (0..times).for_each(|_| x11::click(window, end, y, 0)),
            DragLine => {
                // Inside the text area, which begins at that place.
                let start = editor.position_to_xy(0).0 + if self.rtl { -3 } else { 3 };
                x11::drag_and_drop(window, (start, y), (end, y));
            }
            DropAtEnd => {
                let buffer = editor.buffer().unwrap();
                let (from, to) = buffer.selection_position().unwrap();
                let ((a, row), (b, _)) = (editor.position_to_xy(from), editor.position_to_xy(to));
                x11::drag_and_drop(window, ((a + b) / 2, row + 8), (end, y));
            }
        }
    }

    /// The place before a CR LF is the one between the two, where End and a click
    /// left the cursor before T0278: it does not move on screen. And a position
    /// that is set from outside is never between them.
    fn ends_share_a_place(&self, failures: &mut Vec<String>) {
        let mut editor = self.editor.clone();
        let (a, b) = self.words;
        for text in [format!("{a}\r\n{b}"), format!("{a} 12 {b} ab\r\n{b}")] {
            editor.buffer().unwrap().set_text(&text);
            let end = text.find('\r').unwrap() as i32;
            editor.set_insert_position(end + 1);
            let at = editor.insert_position();
            let (before, inside) = (editor.position_to_xy(end), editor.position_to_xy(end + 1));
            if at != end || before != inside {
                failures.push(format!(
                    "{}: {text:?}: the cursor set to {} is at {at}; the places are {before:?} and {inside:?}",
                    self.name,
                    end + 1
                ));
            }
        }
    }
}

fn show_pane(state: &mut AppState, panel: &mut SplitPanel) {
    let request = SplitViewRequest {
        left: SplitPane::default(),
        right: SplitPane {
            content: "a\r\n".to_string(),
            read_only: false,
            ..SplitPane::default()
        },
        display_mode: SplitDisplayMode::Panel,
        ..SplitViewRequest::default()
    };
    let session = state
        .widget
        .widget_manager
        .create_split_view_session("test", None);
    let settings = state.settings.borrow().clone();
    state.widget.show_split_view(
        session,
        "test",
        &request,
        panel,
        &mut state.highlight,
        &mut state.view,
        &state.tab_manager,
        &settings,
    );
}

/// The right pane's widget: the last child of the panel's content row.
fn right_pane(panel: &SplitPanel) -> TextEditor {
    let rows = panel.widget();
    let row = rows.child(rows.children() - 1).unwrap();
    let row = row.as_group().unwrap();
    let pane = row.child(row.children() - 1).unwrap();
    // SAFETY: `SplitPanel::new` builds the right pane as a `TextEditor`.
    unsafe { TextEditor::from_widget_ptr(pane.as_widget_ptr()) }
}
