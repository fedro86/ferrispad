//! T0278: in a text with Windows line endings the cursor never stands between
//! the CR and the LF, and no edit takes the two apart: they are one step for
//! the keys and the mouse, and one thing to delete.
//!
//! Builds the real main window and `AppState`, and sends real X events to the
//! editor and to an editable pane of a split view (see `line_endings_ui.rs`:
//! X11 only, one test function, a private display). The same steps go through
//! left-to-right and right-to-left text and paragraphs, wrapped or not.
//!
//! Then random steps, in a text with LF and in the same one with CR LF: the two
//! have to stay the same text, with the cursor and the selection at the same
//! places. `CRLF_TWINS=2000` runs so many pairs.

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
use support::random::Random;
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
    /// So many clicks, with this state.
    Click(Spot, usize, u32),
    /// A drag from one to the other.
    Drag(Spot, Spot),
    /// The right button, then the item of its menu.
    Menu(Spot, Item),
}
use Do::{Back, Click, ClickEnd, Drag, DragLine, DropAtEnd, Key, Menu, Next, Over, Paste};

/// A place in the text area.
#[derive(Clone, Copy, Debug)]
enum Spot {
    /// Beside the end of the first line.
    End,
    /// In the first word.
    Word,
    /// Beside the second line, an empty one.
    Empty,
    /// So many thousandths of the width, in this row.
    At(i32, i32),
}

/// What is chosen in the menu of the right button: so many times Down, then
/// Enter, or Escape.
#[derive(Clone, Copy, Debug)]
enum Item {
    Escape,
    Cut,
    Copy,
    Paste,
}

const X: Do = Key(b'x' as u64, 0);
const ENTER: Do = Key(0xff0d, 0);
const BACKSPACE: Do = Key(0xff08, 0);
const DELETE: Do = Key(0xffff, 0);
const INSERT: Do = Key(0xff63, 0);
const END: Do = Key(0xff57, 0);
const UP: Do = Key(0xff52, 0);
const DOWN: Do = Key(0xff54, 0);
const UNDO: Do = Key(b'z' as u64, CONTROL_MASK);
const PASTE: Do = Key(b'v' as u64, CONTROL_MASK);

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
    ("A|\nB", &[Paste("x\r")], "Ax|⏎B"),
    // The right button beside a line selects nothing, and its menu acts at the
    // cursor, as in a text with LF.
    ("A⏎|B⏎", &[Menu(Spot::End, Item::Escape)], "A⏎|B⏎"),
    ("A⏎|B⏎", &[Menu(Spot::End, Item::Cut)], "A⏎|B⏎"),
    (
        "A⏎|B⏎",
        &[Paste("x"), Menu(Spot::End, Item::Copy), PASTE],
        "A⏎xx|B⏎",
    ),
    (
        "A⏎|B⏎",
        &[Paste("x"), Menu(Spot::End, Item::Paste)],
        "A⏎xx|B⏎",
    ),
    ("[A]|⏎B⏎", &[Menu(Spot::End, Item::Escape)], "A|⏎B⏎"),
    ("A⏎⏎|B⏎", &[Menu(Spot::Empty, Item::Escape)], "A⏎⏎|B⏎"),
    ("A⏎⏎|B⏎", &[Menu(Spot::Empty, Item::Cut)], "A⏎⏎|B⏎"),
    (
        "A⏎⏎|B⏎",
        &[Paste("x"), Menu(Spot::Empty, Item::Copy), PASTE],
        "A⏎⏎xx|B⏎",
    ),
    (
        "A⏎⏎|B⏎",
        &[Paste("x"), Menu(Spot::Empty, Item::Paste)],
        "A⏎⏎xx|B⏎",
    ),
    // On a word it selects the word, and not its line ending.
    ("A⏎|B⏎", &[Menu(Spot::Word, Item::Escape)], "[A]⏎|B⏎"),
    ("A⏎|B⏎", &[Menu(Spot::Word, Item::Cut)], "|⏎B⏎"),
    (
        "A⏎|B⏎",
        &[Menu(Spot::Word, Item::Copy), END, PASTE],
        "A⏎BA|⏎",
    ),
    (
        "A⏎|B⏎",
        &[Paste("x"), Menu(Spot::Word, Item::Paste)],
        "x|⏎xB⏎",
    ),
    // A pasted line ending takes the place of one character in overstrike mode.
    ("A⏎|xyz", &[INSERT, Paste("⏎"), INSERT], "A⏎⏎|yz"),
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
    /// What `⏎` stands for in a pasted text.
    ending: &'static str,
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
                ending: "\r\n",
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

    let pairs = std::env::var("CRLF_TWINS").map_or(40, |n| n.parse().unwrap());
    for seed in 1..=pairs {
        let (rtl, wrap) = (seed % 4 >= 2, seed % 2 == 1);
        let mut place = Place {
            name: format!("right to left {rtl}, wrap {wrap}"),
            editor: state.editor.clone(),
            words: ("", ""),
            left: false,
            rtl,
            ending: "\n",
        };
        set_paragraph_rtl(&mut place.editor, rtl);
        let mode = [WrapMode::None, WrapMode::AtBounds][usize::from(wrap)];
        place.editor.wrap_mode(mode, 0);
        failures.extend(place.twins(seed, window, || {
            while receiver.recv().is_some() {}
            state.line_ending_status();
        }));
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
        ending: "\r\n",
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
        let mouse = |d: &Do| matches!(d, ClickEnd(_) | DragLine | DropAtEnd | Menu(..));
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
                let text = text.replace('A', a).replace('B', b);
                fltk::app::copy(&text.replace('⏎', self.ending));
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
            Click(spot, times, state) => {
                let (x, y) = self.place(spot);
                (0..times).for_each(|_| x11::click(window, x, y, state));
            }
            Drag(from, to) => x11::drag_and_drop(window, self.place(from), self.place(to)),
            Menu(spot, item) => {
                let (x, y) = self.place(spot);
                x11::button(window, x, y, 3);
                // The menu takes the keys that wait, in an event loop of its own.
                (0..item as usize).for_each(|_| x11::key(window, 0xff54, 0));
                let choose = [0xff0d, 0xff1b][usize::from(matches!(item, Item::Escape))];
                x11::key(window, choose, 0);
            }
        }
    }

    fn place(&self, spot: Spot) -> (i32, i32) {
        let editor = &self.editor;
        fltk::draw::set_font(editor.text_font(), editor.text_size());
        let row = |n| editor.y() + 12 + n * fltk::draw::height();
        let left = editor.x() + editor.linenumber_width() + 8;
        let right = editor.x() + editor.w() - 30;
        let end = if self.rtl { left } else { right };
        match spot {
            Spot::End => (end, row(0)),
            Spot::Empty => (end, row(1)),
            Spot::Word => {
                let word = self.words.0.len() as i32;
                let (from, to) = (editor.position_to_xy(0).0, editor.position_to_xy(word).0);
                ((from + to) / 2, row(0))
            }
            Spot::At(x, n) => (left + (right - left) * x / 1000, row(n)),
        }
    }

    /// Random steps in a text with LF, then in the same one with CR LF. Returns
    /// the first step after which the two differ.
    fn twins(&mut self, seed: u64, window: u64, mut handle: impl FnMut()) -> Option<String> {
        let mut random = Random::new(seed);
        let text = twin_text(&mut random);
        let steps: Vec<Do> = (0..25).map(|_| twin_step(&mut random)).collect();
        let mut runs: Vec<Vec<Seen>> = Vec::new();
        for ending in ["\n", "\r\n"] {
            self.ending = ending;
            let mut editor = self.editor.clone();
            let mut buffer = editor.buffer().unwrap();
            buffer.set_text(&text.replace('\n', ending));
            editor.set_insert_position(0);
            editor.scroll(0, 0);
            let _ = editor.take_focus();
            fltk::app::copy(&format!("p{ending}q"));
            let mut settle = || {
                for _ in 0..3 {
                    x11::sync();
                    fltk::app::check();
                    handle();
                }
            };
            settle();
            let mut run = vec![Seen::of(&editor)];
            for &step in &steps {
                self.act(step, window);
                settle();
                run.push(Seen::of(&editor));
            }
            // Back from overstrike mode.
            if steps.iter().filter(|s| matches!(s, Key(0xff63, _))).count() % 2 == 1 {
                x11::key(window, 0xff63, 0);
                settle();
            }
            runs.push(run);
        }
        for (i, step) in steps.iter().enumerate() {
            let (before, lf, crlf) = (&runs[0][i], &runs[0][i + 1], &runs[1][i + 1]);
            // Without a line ending the two are one text, and Enter types an LF.
            // And FLTK's Ctrl+Left from an empty first line goes past its end.
            let word_back = matches!(step, Key(XK_LEFT, s) if s & CONTROL_MASK != 0);
            if !before.text.contains('\n') || before.text.starts_with('\n') && word_back {
                return None;
            }
            if lf != crlf {
                return Some(format!(
                    "{}, twins {seed}: step {i}, {step:?}:\n  before  {before:?}\n  LF      {lf:?}\n  CR LF   {crlf:?}",
                    self.name
                ));
            }
        }
        None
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

/// What an editor shows, with positions that count a CR LF as an LF.
#[derive(Debug, PartialEq)]
struct Seen {
    text: String,
    cursor: usize,
    selection: Option<(usize, usize)>,
    /// A CR or LF on its own, or a position between the two, in a CR LF text.
    broken: bool,
}

impl Seen {
    fn of(editor: &TextEditor) -> Self {
        let buffer = editor.buffer().unwrap();
        let text = buffer.text();
        let at = |pos: i32| text[..pos as usize].replace("\r\n", "\n").len();
        let inside = |pos: i32| {
            text[..pos as usize].ends_with('\r') && text[pos as usize..].starts_with('\n')
        };
        let cursor = editor.insert_position();
        let selection = buffer.selection_position().filter(|(s, e)| s != e);
        let broken = text.contains('\r') && text.replace("\r\n", "").contains(['\r', '\n'])
            || inside(cursor)
            || selection.is_some_and(|(s, e)| inside(s) || inside(e));
        Self {
            cursor: at(cursor),
            selection: selection.map(|(s, e)| (at(s), at(e))),
            broken,
            text: text.replace("\r\n", "\n"),
        }
    }
}

/// A few lines, some empty and some longer than a row, in the two directions.
fn twin_text(random: &mut Random) -> String {
    const PARTS: &[&str] = &[
        "hello",
        "world",
        "a",
        "foo bar",
        "שלום",
        "עולם 12",
        "مرحبا",
        " ",
        "\t",
        "1.5",
    ];
    let latin = random.below(3) == 0;
    let mut text = String::from("q");
    for _ in 0..1 + random.below(7) {
        for _ in 0..random.below(4) {
            let part = PARTS[random.below(PARTS.len())];
            text.push_str(if latin && !part.is_ascii() { "x" } else { part });
        }
        if random.below(3) == 0 {
            for _ in 0..random.below(260) {
                text.push(if random.below(9) == 0 { ' ' } else { 'm' });
            }
        }
        text.push('\n');
    }
    if random.below(2) == 0 {
        text.push_str("end");
    }
    text
}

fn twin_step(random: &mut Random) -> Do {
    const KEYS: &[u64] = &[
        XK_LEFT, XK_RIGHT, 0xff52, 0xff54, 0xff50, 0xff57, 0xff55, 0xff56,
    ];
    let spot = |random: &mut Random| Spot::At(random.below(1000) as i32, random.below(8) as i32);
    match random.below(20) {
        // Arrows, Home, End and the page keys, with Shift and Ctrl.
        0..=7 => {
            let state = [0, 0, SHIFT_MASK, CONTROL_MASK, SHIFT_MASK | CONTROL_MASK];
            Key(KEYS[random.below(KEYS.len())], state[random.below(5)])
        }
        8 => Key(BACK_OR_DELETE[random.below(2)], CONTROL_MASK),
        9 | 10 => Key(BACK_OR_DELETE[random.below(2)], 0),
        11 => X,
        12 => ENTER,
        13 => [PASTE, Paste("p⏎q"), Key(b'x' as u64, CONTROL_MASK)][random.below(3)],
        14 => [UNDO, UNDO, Key(b'z' as u64, CONTROL_MASK | SHIFT_MASK)][random.below(3)],
        15 => INSERT,
        16 => Click(spot(random), 1 + random.below(3), 0),
        17 => Click(spot(random), 1, SHIFT_MASK),
        18 => Drag(spot(random), spot(random)),
        _ => {
            let items = [Item::Escape, Item::Cut, Item::Copy, Item::Paste];
            Menu(spot(random), items[random.below(4)])
        }
    }
}

const BACK_OR_DELETE: [u64; 2] = [0xff08, 0xffff];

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
