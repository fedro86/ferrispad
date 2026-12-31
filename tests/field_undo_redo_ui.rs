//! T0264: Undo and Redo of FLTK's text fields, by the examples of the ticket
//! and against a simple model with random edits. Redo has no call in fltk-rs,
//! so it comes as a real X key, on a private display.
//!
//! The random edits are the same on every run. FERRISPAD_RANDOM_STEPS (how
//! many sequences for each kind of field) and FERRISPAD_RANDOM_SEED (the first
//! one) ask for others; a failure prints the seed.

#![cfg(target_os = "linux")]

mod support;

use fltk::input::{Input, MultilineInput, SecretInput};
use fltk::prelude::*;
use fltk::window::Window;
use support::random::Random;
use support::ui_layout::display_available;
use support::x11::{self, CONTROL_MASK, SHIFT_MASK, XK_LEFT};

const XK_BACKSPACE: u64 = 0xff08;
const XK_END: u64 = 0xff57;

/// Enough for the gates.
const SEQUENCES: u64 = 300;

/// Of one to four bytes a character.
const WORDS: &[&str] = &["a", "b", "cd ", "é", "日本", "😀", "كلمة"];

fn key(window: &Window, keysym: u64, state: u32) {
    x11::key(window.raw_handle() as u64, keysym, state);
    x11::sync();
    while fltk::app::wait_for(0.0).unwrap() {}
}

fn redo(window: &Window) {
    key(window, u64::from('z'), CONTROL_MASK | SHIFT_MASK);
}

/// `hello`, an `X` typed before the last two letters and undone, then
/// `backspaces` at the end, and Redo.
fn redo_after_undo_and_deleting(window: &Window, field: &mut impl InputExt, backspaces: usize) {
    field.set_value("");
    let _ = field.take_focus();
    for c in "hello".chars() {
        key(window, u64::from(c), 0);
    }
    key(window, XK_LEFT, 0);
    key(window, XK_LEFT, 0);
    key(window, u64::from('X'), SHIFT_MASK);
    assert_eq!(field.value(), "helXlo");
    key(window, u64::from('z'), CONTROL_MASK);
    assert_eq!(field.value(), "hello");
    key(window, XK_END, 0);
    for _ in 0..backspaces {
        key(window, XK_BACKSPACE, 0);
    }
    let left = &"hello"[..5 - backspaces];
    assert_eq!(field.value(), left);
    redo(window);
    assert_eq!(field.value(), left, "Redo after {backspaces} Backspace");
}

#[derive(Debug)]
enum Edit {
    /// The text from the first to the second place gives way to the word: typing,
    /// deleting, or typing over a selection.
    Replace(usize, usize, &'static str),
    Undo,
    Redo,
}

/// Every text that Undo and Redo have to give, whole.
#[derive(Default)]
struct Model {
    text: String,
    undo: Vec<String>,
    redo: Vec<String>,
    /// Where the last change ended.
    last: usize,
    /// The bytes typed in the current step, when the next change can still
    /// join it: not after an Undo or a Redo.
    open: Option<usize>,
}

impl Model {
    fn change(&mut self, start: usize, end: usize, word: &str) {
        if start == end && word.is_empty() {
            return;
        }
        // FLTK's rule: a change joins the step when it goes on where the last
        // one ended, and a Backspace while it leaves something typed.
        let removed = end - start;
        let typed = self.open.and_then(|typed| {
            if self.last == start || (removed > 0 && self.last == end && typed == 0) {
                Some(typed)
            } else if self.last == end && removed < typed {
                Some(typed - removed)
            } else {
                None
            }
        });
        if typed.is_none() {
            self.undo.push(self.text.clone());
        }
        self.redo.clear();
        self.text.replace_range(start..end, word);
        self.last = start + word.len();
        self.open = Some(typed.unwrap_or(0) + word.len());
    }

    fn apply(&mut self, edit: &Edit) {
        let (from, to) = match *edit {
            Edit::Replace(start, end, word) => return self.change(start, end, word),
            Edit::Undo => (&mut self.undo, &mut self.redo),
            Edit::Redo => (&mut self.redo, &mut self.undo),
        };
        if let Some(text) = from.pop() {
            to.push(std::mem::replace(&mut self.text, text));
            self.open = None;
        }
    }

    /// Half the time where the last change ended, as in typing on.
    fn random_edit(&self, random: &mut Random) -> Edit {
        let text = &self.text;
        let at = match random.below(2) {
            0 => self.last.min(text.len()),
            _ => random.below(text.len() + 1),
        };
        let at = text.floor_char_boundary(at);
        let count = 1 + random.below(3);
        let before = text[..at].char_indices().rev().take(count).last();
        let before = before.map_or(at, |(start, _)| start);
        let after = at
            + text[at..]
                .chars()
                .take(count)
                .map(char::len_utf8)
                .sum::<usize>();
        let word = WORDS[random.below(WORDS.len())];
        match random.below(12) {
            0..=2 => Edit::Replace(at, at, word),
            3 | 4 => Edit::Replace(before, at, ""),
            5 => Edit::Replace(at, after, ""),
            6 => Edit::Replace(before, at, word),
            7 => Edit::Replace(at, after, word),
            8 | 9 => Edit::Undo,
            _ => Edit::Redo,
        }
    }
}

/// One sequence of up to 24 edits. Then everything is undone, and redone.
fn sequence(window: &Window, field: &mut impl InputExt, seed: u64) -> Result<(), String> {
    let mut random = Random::new(seed);
    let mut model = Model {
        text: "hello é world".to_string(),
        ..Model::default()
    };
    field.set_value(&model.text);
    let mut edits = Vec::new();
    let mut step = |model: &mut Model, edit: Edit| {
        match edit {
            Edit::Replace(start, end, word) => {
                let _ = field.replace(start as i32, end as i32, word);
            }
            Edit::Undo => drop(field.undo()),
            Edit::Redo => redo(window),
        }
        model.apply(&edit);
        edits.push(edit);
        let found = field.value();
        if found == model.text {
            return Ok(());
        }
        Err(format!(
            "seed {seed}: found {found:?}, not {:?}\n   after {edits:?}",
            model.text
        ))
    };
    for _ in 0..2 + random.below(23) {
        let edit = model.random_edit(&mut random);
        step(&mut model, edit)?;
    }
    // Once more than there are steps: the last one changes nothing.
    for _ in 0..=model.undo.len() {
        step(&mut model, Edit::Undo)?;
    }
    for _ in 0..=model.redo.len() {
        step(&mut model, Edit::Redo)?;
    }
    Ok(())
}

fn undo_and_redo_give_back_every_text(window: &Window, field: &mut impl InputExt, kind: &str) {
    let asked = |name, default| {
        std::env::var(name).map_or(default, |value| value.parse().expect("a number"))
    };
    let first = asked("FERRISPAD_RANDOM_SEED", 1).max(1);
    let sequences = asked("FERRISPAD_RANDOM_STEPS", SEQUENCES);
    let _ = field.take_focus();
    let failures: Vec<String> = (first..first + sequences)
        .filter_map(|seed| sequence(window, field, seed).err())
        .collect();
    if let Some(shortest) = failures.iter().min_by_key(|failure| failure.len()) {
        panic!(
            "{kind}: {} of {sequences} sequences fail; the shortest is\n{shortest}\n\
             (again: FERRISPAD_RANDOM_SEED=<seed> FERRISPAD_RANDOM_STEPS=1)",
            failures.len()
        );
    }
}

fn check(window: &Window, field: &mut impl InputExt, kind: &str) {
    // One Backspace: the redo step still fits the text. Four: it is past its end.
    for backspaces in [1, 4] {
        redo_after_undo_and_deleting(window, field, backspaces);
    }
    undo_and_redo_give_back_every_text(window, field, kind);
}

/// One test function: FLTK stays on one thread.
#[test]
fn redo_in_a_field_gives_only_texts_that_were_there() {
    if !display_available() {
        return;
    }
    let mut window = Window::default().with_size(400, 200);
    let mut line = Input::new(10, 10, 380, 30, None);
    let mut secret = SecretInput::new(10, 50, 380, 30, None);
    let mut lines = MultilineInput::new(10, 90, 380, 100, None);
    lines.set_wrap(true);
    window.end();
    window.show();
    window.wait_for_expose();
    check(&window, &mut line, "one line");
    check(&window, &mut secret, "hidden");
    check(&window, &mut lines, "several lines");
}
