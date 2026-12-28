//! T0227: a random check of the bidi layouts that FLTK keeps
//! (`Fl_Text_Display_bidi.cxx` in our fork). The same random session runs
//! twice: once with the cache as it is, once with the cache emptied before
//! every question. Every answer (the cursor's place, the letter under a click,
//! the pixels drawn) has to be the same.
//!
//! Two editors take turns, because they share the cache. Between the
//! questions, by chance: edits, undo, other styles and style tables, fonts,
//! sizes, widths, word wrap, tab stops, the paragraph's direction, a scroll.
//! `tests/bidi_cache_ui.rs` checks each of these events by itself, in the main
//! window.
//!
//! The session is the same on every run. FERRISPAD_RANDOM_STEPS and
//! FERRISPAD_RANDOM_SEED ask for a longer or another one. Needs a display, as
//! `tests/rtl_layout_ui.rs`; X11 only. One test function on purpose: fltk-rs
//! pins its "UI thread" to the first thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::hash::{DefaultHasher, Hash, Hasher};

use ferris_pad::app::services::bidi;
use fltk::enums::{Color, Font};
use fltk::prelude::*;
use fltk::text::{PositionType, StyleTableEntry, TextBuffer, TextEditor, WrapMode};
use fltk::window::Window;
use support::ui_layout::display_available;

/// Enough for the gates.
const STEPS: usize = 100;

const WORDS: &[&str] = &[
    "كلمة",
    "word",
    "שלום",
    "a",
    "ب",
    "12",
    "هذا",
    "//",
    "\"محمد\"",
    "(x)",
    "x\t",
    "مرحبا بك",
    "é",
    "日本",
    "א\u{5B8}",
];

/// Repeated, they make long lines on both sides of the limit on the changes
/// of direction.
const UNITS: &[&str] = &[
    "a ب ",
    "كلمة word ",
    "\"مدينة\": 12, ",
    "{\"name\": \"محمد\", \"age\": 42}, ",
    "هذا نص في FerrisPad كل يوم. ",
];

/// Xorshift: the same session everywhere.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }

    fn line(&mut self) -> String {
        if self.below(4) == 0 {
            let unit = self.one_of(UNITS);
            return unit.repeat(1 + self.below(1800 / unit.len()));
        }
        let mut line = String::new();
        for _ in 0..self.below(14) {
            line.push_str(self.one_of(WORDS));
            if self.below(4) > 0 {
                line.push(' ');
            }
        }
        line
    }

    fn text(&mut self) -> String {
        (0..3 + self.below(8)).map(|_| self.line() + "\n").collect()
    }

    /// A style for each byte of `text`: one for all, or one that changes every
    /// few letters, down to every letter.
    fn styles(&mut self, text: &str) -> String {
        let often = self.one_of(&[0, 1, 2, 5, 30]);
        let mut style = 'A';
        let mut styles = String::new();
        for c in text.chars() {
            if often > 0 && self.below(often) == 0 {
                style = self.one_of(&['A', 'B', 'C']);
            }
            styles.extend(std::iter::repeat_n(style, c.len_utf8()));
        }
        styles
    }

    /// A character's first byte in `text`, or its end.
    fn place(&mut self, text: &str) -> usize {
        let at = self.below(text.len() + 1);
        (0..=at).rev().find(|i| text.is_char_boundary(*i)).unwrap()
    }
}

struct Pane {
    editor: TextEditor,
    styles: TextBuffer,
}

impl Pane {
    fn text(&self) -> String {
        self.editor.buffer().unwrap().text()
    }

    /// Other styles for the same text, but for one time in three, and one of
    /// four style tables.
    fn restyle(&mut self, random: &mut Random) {
        let text = self.text();
        if random.below(3) > 0 || self.styles.length() != text.len() as i32 {
            self.styles.set_text(&random.styles(&text));
        }
        let entry = |color, font, size| StyleTableEntry { color, font, size };
        let second = random.one_of(&[
            entry(Color::Blue, Font::Courier, 14),
            entry(Color::Blue, Font::Courier, 18),
            entry(Color::Blue, Font::HelveticaBold, 18),
            entry(Color::Blue, Font::Helvetica, 18),
        ]);
        let table = vec![
            entry(Color::Red, Font::Courier, 14),
            second,
            entry(Color::Green, Font::Times, 11),
        ];
        self.editor.set_highlight_data(self.styles.clone(), table);
    }

    /// One random change. Returns its name.
    fn change(&mut self, random: &mut Random) -> &'static str {
        let mut buffer = self.editor.buffer().unwrap();
        let text = buffer.text();
        match random.below(12) {
            0 | 1 => {
                let (at, word) = (random.place(&text) as i32, random.one_of(WORDS));
                buffer.insert(at, word);
                self.styles.insert(at, &"A".repeat(word.len()));
                "insert"
            }
            2 => {
                let (a, b) = (random.place(&text), random.place(&text));
                let b = b.clamp(a.saturating_sub(20), a + 20);
                let b = (0..=b).rev().find(|i| text.is_char_boundary(*i)).unwrap();
                buffer.remove(a.min(b) as i32, a.max(b) as i32);
                self.styles.remove(a.min(b) as i32, a.max(b) as i32);
                "remove"
            }
            3..=5 => {
                self.restyle(random);
                "styles"
            }
            6 => {
                buffer.set_text(&random.text());
                self.restyle(random);
                "another text"
            }
            7 => {
                let _ = buffer.undo();
                self.restyle(random);
                "undo"
            }
            8 => {
                let (y, w) = (self.editor.y(), 60 + random.below(390) as i32);
                self.editor.resize(self.editor.x(), y, w, self.editor.h());
                "width"
            }
            9 => {
                let wrap = random.one_of(&[WrapMode::None, WrapMode::AtBounds]);
                self.editor.wrap_mode(wrap, 0);
                "word wrap"
            }
            10 => {
                bidi::set_paragraph_rtl(&mut self.editor, random.below(2) == 0);
                "direction"
            }
            _ => {
                buffer.set_tab_distance(1 + random.below(12) as i32);
                "tab stops"
            }
        }
    }
}

/// Every answer of one session, with what was asked.
fn session(window: &mut Window, seed: u64, steps: usize, emptied: bool) -> Vec<(String, u64)> {
    let mut random = Random(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
    let ask = || {
        if emptied {
            bidi::install(); // empties the cache
        }
    };
    window.clear();
    window.begin();
    let mut panes = [0, 450].map(|x| {
        let mut editor = TextEditor::new(x, 0, 450, 300, "");
        editor.set_buffer(TextBuffer::default());
        editor.show_cursor(false);
        editor.set_text_font(Font::Courier);
        editor.buffer().unwrap().set_text(&random.text());
        let styles = TextBuffer::default();
        Pane { editor, styles }
    });
    window.end();
    bidi::install();
    for pane in &mut panes {
        pane.restyle(&mut random);
    }
    let mut answers = Vec::new();
    for step in 0..steps {
        let i = random.below(2);
        let pane = &mut panes[i];
        let change = pane.change(&mut random);
        if random.below(3) == 0 {
            let across = random.one_of(&[0, 0, 300]);
            pane.editor.scroll(1 + random.below(6) as i32, across);
        }
        let what = format!("step {step}, {change} in editor {i}");
        ask();
        window.redraw();
        fltk::app::flush();
        window.make_current();
        let image = fltk::draw::capture_window(window).expect("the window's pixels");
        let mut pixels = DefaultHasher::new();
        image.to_rgb_data().hash(&mut pixels);
        answers.push((format!("{what}: pixels"), pixels.finish()));
        for question in 0..24 {
            let pane = question % 2;
            let editor = &panes[pane].editor;
            let at = random.place(&panes[pane].text()) as i32;
            ask();
            let (x, y) = editor.position_to_xy(at);
            let place = (i64::from(x) << 32 | i64::from(y)) as u64;
            answers.push((format!("{what}: {at} in editor {pane}, x {x}"), place));
            let (x, y) = (random.below(450) as i32, random.below(300) as i32);
            let kind = random.one_of(&[PositionType::Cursor, PositionType::Character]);
            ask();
            let found = editor.xy_to_position(editor.x() + x, y, kind);
            let click = format!("{what}: click at {x}, {y} in editor {pane}, {found}");
            answers.push((click, found as u64));
        }
    }
    answers
}

#[test]
fn kept_layouts_answer_as_new_ones() {
    if !display_available() {
        return;
    }
    let number = |name: &str, default: u64| {
        std::env::var(name).map_or(default, |n| n.parse().expect("a number"))
    };
    let steps = number("FERRISPAD_RANDOM_STEPS", STEPS as u64) as usize;
    let seed = number("FERRISPAD_RANDOM_SEED", 1);
    let mut window = Window::new(0, 0, 900, 300, "kept layouts");
    window.end();
    window.show();
    for _ in 0..20 {
        fltk::app::wait_for(0.01).unwrap(); // until the window is drawn
    }
    let kept = session(&mut window, seed, steps, false);
    let new = session(&mut window, seed, steps, true);
    assert_eq!(kept.len(), new.len());
    let differ: Vec<_> = kept.iter().zip(&new).filter(|(a, b)| a.1 != b.1).collect();
    eprintln!("RANDOM {} answers, {} differ", kept.len(), differ.len());
    assert!(
        differ.is_empty(),
        "{} of {} answers come from an old layout, the first ones (kept, new):\n{:#?}",
        differ.len(),
        kept.len(),
        &differ[..differ.len().min(5)]
    );
}
