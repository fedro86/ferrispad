//! T0248: Undo and Redo of FLTK's text buffer, by the example of the ticket
//! and against a simple model with random edits.
//!
//! The random edits are the same on every run. FERRISPAD_RANDOM_STEPS (how
//! many sequences) and FERRISPAD_RANDOM_SEED (the first one) ask for others; a
//! failure prints both.

use ferris_pad::app::infrastructure::buffer::buffer_text_no_leak;
use fltk::text::TextBuffer;

/// Enough for the gates.
const SEQUENCES: u64 = 3000;

/// Of one to four bytes a character.
const WORDS: &[&str] = &["a", "b", "cd ", "\n", "é", "日本", "😀", "كلمة"];

fn buffer_with(text: &str) -> TextBuffer {
    let mut buffer = TextBuffer::default();
    buffer.set_text(text);
    buffer
}

/// Deletes "hello world" after the "a" typed before it, and brings it back.
fn deleted_and_undone() -> TextBuffer {
    let mut buffer = buffer_with("hello world");
    buffer.insert(0, "a");
    buffer.remove(1, 12);
    buffer.undo().unwrap();
    assert_eq!(buffer_text_no_leak(&buffer), "ahello world");
    assert!(buffer.can_redo());
    buffer
}

pub fn redo_after_undo_and_typing_does_nothing() {
    let mut buffer = deleted_and_undone();
    buffer.insert(1, "b");
    buffer.insert(2, "c");
    let _ = buffer.redo();
    assert_eq!(buffer_text_no_leak(&buffer), "abchello world");
    assert!(!buffer.can_redo());
}

/// What is typed after an Undo or a Redo is a step of its own: one Undo gives
/// back the text from before it.
pub fn typing_after_undo_or_redo_is_a_step_of_its_own() {
    let mut buffer = deleted_and_undone();
    buffer.insert(1, "b");
    buffer.undo().unwrap();
    assert_eq!(buffer_text_no_leak(&buffer), "ahello world", "after Undo");

    let mut buffer = buffer_with("");
    buffer.insert(0, "a");
    buffer.undo().unwrap();
    buffer.redo().unwrap();
    buffer.insert(1, "b");
    buffer.undo().unwrap();
    assert_eq!(buffer_text_no_leak(&buffer), "a", "after Redo");
}

#[derive(Debug)]
enum Edit {
    Insert(usize, &'static str),
    Remove(usize, usize),
    Replace(usize, usize, &'static str),
    Append(&'static str),
    Undo,
    Redo,
}

/// Xorshift: the same numbers everywhere.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn word(&mut self) -> &'static str {
        WORDS[self.below(WORDS.len())]
    }

    /// Where a character of `text` begins, or its end; half the time `last`,
    /// as in typing on.
    fn place(&mut self, text: &str, last: usize) -> usize {
        let at = match self.below(2) {
            0 => last.min(text.len()),
            _ => self.below(text.len() + 1),
        };
        text.floor_char_boundary(at)
    }

    /// Up to three characters before or after a place.
    fn range(&mut self, text: &str, last: usize) -> (usize, usize) {
        let at = self.place(text, last);
        let count = 1 + self.below(3);
        if self.below(2) == 0 {
            let start = text[..at].char_indices().rev().take(count).last();
            (start.map_or(at, |(start, _)| start), at)
        } else {
            let length: usize = text[at..].chars().take(count).map(char::len_utf8).sum();
            (at, at + length)
        }
    }

    fn edit(&mut self, model: &Model) -> Edit {
        let (text, last) = (&model.text, model.last);
        match self.below(12) {
            0..=2 => Edit::Insert(self.place(text, last), self.word()),
            3..=5 => {
                let (start, end) = self.range(text, last);
                Edit::Remove(start, end)
            }
            6 => {
                let (start, end) = self.range(text, last);
                Edit::Replace(start, end, self.word())
            }
            7 => Edit::Append(self.word()),
            8 | 9 => Edit::Undo,
            _ => Edit::Redo,
        }
    }
}

/// The last change, when the next one can still join its step.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    Inserted,
    Removed,
}

/// Every text that Undo and Redo have to give, whole.
struct Model {
    text: String,
    undo: Vec<String>,
    redo: Vec<String>,
    /// Where the last change ended.
    last: usize,
    open: Option<Open>,
}

impl Model {
    fn change(&mut self, joins: bool, start: usize, end: usize, by: &str) {
        if !joins {
            self.undo.push(self.text.clone());
        }
        self.redo.clear();
        self.text.replace_range(start..end, by);
        self.last = start + by.len();
    }

    /// Typing on joins, and typing where something was just removed.
    fn insert(&mut self, at: usize, word: &str) {
        self.change(self.open.is_some() && self.last == at, at, at, word);
        self.open = Some(Open::Inserted);
    }

    /// Backspace after Backspace joins.
    fn remove(&mut self, start: usize, end: usize) {
        if start < end {
            let joins = self.open == Some(Open::Removed) && self.last == end;
            self.change(joins, start, end, "");
            self.open = Some(Open::Removed);
        }
    }

    fn apply(&mut self, edit: &Edit) {
        match *edit {
            Edit::Insert(at, word) => self.insert(at, word),
            Edit::Remove(start, end) => self.remove(start, end),
            Edit::Replace(start, end, word) => {
                self.remove(start, end);
                self.insert(start, word);
            }
            Edit::Append(word) => self.insert(self.text.len(), word),
            Edit::Undo => {
                if let Some(text) = self.undo.pop() {
                    self.redo.push(std::mem::replace(&mut self.text, text));
                    self.open = None;
                }
            }
            Edit::Redo => {
                if let Some(text) = self.redo.pop() {
                    self.undo.push(std::mem::replace(&mut self.text, text));
                    self.open = None;
                }
            }
        }
    }
}

fn apply(buffer: &mut TextBuffer, edit: &Edit) {
    match *edit {
        Edit::Insert(at, word) => buffer.insert(at as i32, word),
        Edit::Remove(start, end) => buffer.remove(start as i32, end as i32),
        Edit::Replace(start, end, word) => buffer.replace(start as i32, end as i32, word),
        Edit::Append(word) => buffer.append(word),
        Edit::Undo => drop(buffer.undo()),
        Edit::Redo => drop(buffer.redo()),
    }
}

/// One sequence of up to 24 edits. Then everything is undone, and redone.
fn sequence(seed: u64) -> Result<(), String> {
    let mut random = Random(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
    let mut model = Model {
        text: "hello é\nworld".to_string(),
        undo: Vec::new(),
        redo: Vec::new(),
        last: 0,
        open: None,
    };
    let mut buffer = buffer_with(&model.text);
    let mut edits = Vec::new();
    let mut step = |model: &mut Model, edit: Edit| {
        let before = model.text.clone();
        apply(&mut buffer, &edit);
        model.apply(&edit);
        edits.push(edit);
        let found = (
            buffer_text_no_leak(&buffer),
            buffer.get_can_undo(),
            buffer.can_redo(),
        );
        let expected = (
            model.text.clone(),
            !model.undo.is_empty(),
            !model.redo.is_empty(),
        );
        if found == expected {
            return Ok(());
        }
        Err(format!(
            "seed {seed}: from {before:?}\n   found {found:?}\n     not {expected:?} \
             (the text, can undo, can redo)\n   after {edits:?}"
        ))
    };
    for _ in 0..2 + random.below(23) {
        let edit = random.edit(&model);
        step(&mut model, edit)?;
    }
    while !model.undo.is_empty() {
        step(&mut model, Edit::Undo)?;
    }
    while !model.redo.is_empty() {
        step(&mut model, Edit::Redo)?;
    }
    Ok(())
}

pub fn undo_and_redo_give_back_every_text() {
    let asked = |name, default| {
        std::env::var(name).map_or(default, |value| value.parse().expect("a number"))
    };
    let first = asked("FERRISPAD_RANDOM_SEED", 1).max(1);
    let sequences = asked("FERRISPAD_RANDOM_STEPS", SEQUENCES);
    let failures: Vec<String> = (first..first + sequences)
        .filter_map(|seed| sequence(seed).err())
        .collect();
    let shortest = failures.iter().min_by_key(|failure| failure.len());
    if let Some(shortest) = shortest {
        panic!(
            "{} of {sequences} sequences fail; the shortest is\n{shortest}\n\
             (again: FERRISPAD_RANDOM_SEED=<seed> FERRISPAD_RANDOM_STEPS=1)",
            failures.len()
        );
    }
}
