//! T0226: a random check of the bidi layout in our fork of FLTK
//! (`Fl_Text_Display_bidi.cxx`), on many lines that mix scripts, digits,
//! signs, brackets, marks, tabs and bidi controls, whole and wrapped, with
//! the fonts of the machine it runs on. On every line:
//! - along a run of one direction, the cursor's x only goes one way;
//! - a click on a letter gives that letter;
//! - the cursor put back where a click left it does not move;
//! - the widths of the letters add up to the width of the text as drawn, and
//!   a space's place on screen has no ink in it;
//! - word wrap off, in both paragraph modes, scrolling sideways moves every
//!   cursor place and every click by the offset, all of the line can be
//!   scrolled to, and the view follows the cursor (T0230).
//!
//! The lines are the same on every run. Needs a display, as
//! `tests/rtl_layout_ui.rs`; X11 only.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::ffi::{CString, c_char};

use ferris_pad::app::services::bidi::{self, LevelRun, level_runs};
use fltk::draw;
use fltk::enums::{ColorDepth, Font};
use fltk::prelude::*;
use fltk::text::{PositionType, TextBuffer, TextEditor, WrapMode};
use fltk::window::Window;
use support::ui_layout::display_available;

/// Enough for the gates; FERRISPAD_RANDOM_LINES asks for another number.
const LINES: usize = 150;

/// What a line is made of. Runs of signs come before, between and after the
/// letters by chance.
const PARTS: &[&str] = &[
    "abc",
    "Wx",
    "12",
    "3.5",
    "1.",
    "//",
    "#",
    "(",
    ")",
    "[",
    "]",
    "-",
    ",",
    "\"",
    ":",
    "!",
    "…",
    "\u{2014}",
    "\t",
    "אבג",
    "דה",
    "מַר",
    "مرح",
    "با",
    "لا",
    "الله",
    "مُحَمَّد",
    "ـمـ",
    "،",
    "؟",
    "سلام",
    "پژ",
    "۱۲",
    "٣٤",
    "日本",
    "Ελ",
    "é",
    "e\u{301}",
    "ﺍﻟ",
    "──",
    "😀",
    "👍🏽",
    "🇮🇹",
    "👨\u{200d}👩\u{200d}👧",
    "\u{200c}",
    "\u{200d}",
    "\u{200e}",
    "\u{200f}",
    "\u{202b}",
    "\u{202e}",
    "\u{202c}",
    "\u{2067}",
    "\u{2069}",
];

/// Xorshift: the same lines everywhere.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn line(&mut self) -> String {
        let mut line = String::new();
        // One line in four has a few long runs, in which a click is found by
        // halving: only the parts from the Hebrew ones to the Persian ones.
        let place = |part| PARTS.iter().position(|p| *p == part).unwrap();
        let (first, last) = (place("אבג"), place("پژ"));
        let parts = match self.below(4) {
            0 => &PARTS[first..=last],
            _ => PARTS,
        };
        for _ in 0..2 + self.below(24) {
            line.push_str(parts[self.below(parts.len())]);
            if self.below(2) == 0 {
                line.push(' ');
            }
        }
        line
    }
}

#[derive(Default, Debug)]
struct Seen {
    rows: usize,
    letters: usize,
    clicked: usize,
    /// Letters with no pixel column of their own: marks, controls, the rest
    /// of a ligature.
    narrow: usize,
    spaces: usize,
    /// Positions at the edge of a run, where the cursor's place and a click
    /// there are not inverse: two positions share that place, or one position
    /// has two places (T0229).
    not_inverse_at_an_edge: usize,
    /// Lines wider than the text area, scrolled, in either paragraph mode.
    scrolled: usize,
    problems: Vec<String>,
}

#[test]
fn cursor_clicks_and_widths_agree_on_random_lines() {
    if !display_available() {
        return;
    }
    let (w, h) = (1500, 200);
    let mut window = Window::new(0, 0, w, h, "random lines");
    let mut editor = TextEditor::new(0, 0, w, h, "");
    editor.set_buffer(TextBuffer::default());
    window.end();
    window.show();
    bidi::install();
    for _ in 0..20 {
        fltk::app::wait_for(0.01).unwrap(); // until the window is drawn
    }
    editor.set_text_font(Font::Courier); // FerrisPad's own default
    editor.set_text_size(16);
    let lines = std::env::var("FERRISPAD_RANDOM_LINES")
        .map_or(LINES, |n| n.parse().expect("a number of lines"));
    // Another FERRISPAD_RANDOM_SEED gives other lines.
    let seed = std::env::var("FERRISPAD_RANDOM_SEED")
        .map_or(1, |n| n.parse::<u64>().expect("a number, not 0"));
    let mut random = Random(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
    let mut seen = Seen::default();
    for i in 0..lines {
        let line = random.line();
        let wrap = i % 3 == 0;
        let width = if wrap {
            150 + random.below(500) as i32
        } else {
            w
        };
        editor.wrap_mode(
            if wrap {
                WrapMode::AtBounds
            } else {
                WrapMode::None
            },
            0,
        );
        editor.resize(0, 0, width, h);
        editor.buffer().unwrap().set_text(&line);
        editor.set_insert_position(line.len() as i32);
        check(&editor, &line, &mut seen);
        // An emoji can be drawn a little over its own width.
        let emoji = line.contains(|c| c >= '\u{1F000}');
        if !wrap && i % 5 == 1 && !emoji {
            no_ink_in_spaces(&mut window, &mut editor, &line, &mut seen);
        }
        if i % 2 == 0 {
            editor.wrap_mode(WrapMode::None, 0);
            editor.resize(0, 0, 150 + random.below(500) as i32, h);
            scrolling(&mut editor, &line, &mut random, &mut seen);
        }
    }
    let problems = std::mem::take(&mut seen.problems);
    eprintln!("RANDOM {seen:?}, problems {}", problems.len());
    assert!(
        seen.rows > lines / 2 && seen.clicked > 10 * lines && seen.scrolled > lines / 8,
        "{seen:?}"
    );
    assert!(
        problems.is_empty(),
        "{} problems, the first ones:\n{}",
        problems.len(),
        problems[..problems.len().min(25)].join("\n")
    );
}

/// `line` in a text area it does not fit in, scrolled to a random place, to its
/// end, and to random cursor positions: in the default mode the offset counts
/// from the left edge, in a right-to-left paragraph from the right one.
fn scrolling(editor: &mut TextEditor, line: &str, random: &mut Random, seen: &mut Seen) {
    // The empty first line starts at the start edge.
    editor.buffer().unwrap().set_text(&format!("\n{line}"));
    let scroll = |editor: &mut TextEditor, offset: i32| {
        editor.scroll(1, offset);
        fltk::app::flush(); // FLTK scrolls when it draws
    };
    let x = |editor: &TextEditor, at: usize| editor.position_to_xy(at as i32).0;
    let mut edges = [0; 2];
    for (rtl, edge) in [false, true].into_iter().zip(&mut edges) {
        bidi::set_paragraph_rtl(editor, rtl);
        scroll(editor, 0);
        *edge = x(editor, 0);
    }
    let [left, right] = edges;
    let places: Vec<usize> = line.char_indices().map(|(i, _)| 1 + i).collect();
    let y = editor.position_to_xy(1).1 + 2;
    for rtl in [false, true] {
        bidi::set_paragraph_rtl(editor, rtl);
        let start_edge = if rtl { right } else { left };
        let sign = if rtl { 1 } else { -1 };
        scroll(editor, 0);
        let before: Vec<i32> = places.iter().map(|&at| x(editor, at)).collect();
        let click = |editor: &TextEditor, px| editor.xy_to_position(px, y, PositionType::Cursor);
        // FLTK takes no more than there is to scroll.
        scroll(editor, 1_000_000);
        let range = sign * (x(editor, 0) - start_edge);
        if range == 0 {
            continue;
        }
        seen.scrolled += 1;
        let mut problem = |what: String| {
            seen.problems
                .push(format!("SCROLL {line:?} rtl {rtl} range {range}: {what}"));
        };
        // The end of the line is in view, right at the other edge, and
        // nothing is beyond it.
        let far = places.iter().map(|&at| x(editor, at));
        if rtl && far.clone().any(|px| px < left) || !rtl && far.clone().any(|px| px > right + 1) {
            problem("something is out of reach".to_string());
        }
        for offset in [range, 1 + random.below(range as usize) as i32] {
            let px = left + random.below((right - left) as usize) as i32;
            scroll(editor, 0);
            let expected = click(editor, px - sign * offset);
            scroll(editor, offset);
            for (&at, x0) in places.iter().zip(&before) {
                if x(editor, at) != x0 + sign * offset {
                    problem(format!("{at} at {offset}: {}, was {x0}", x(editor, at)));
                    break;
                }
            }
            if click(editor, px) != expected {
                problem(format!("a click at {px}, {offset}, not {expected}"));
            }
            let cursor = places[random.below(places.len())];
            editor.set_insert_position(cursor as i32);
            editor.show_insert_position();
            fltk::app::flush();
            if !(left..=right + 1).contains(&x(editor, cursor)) {
                problem(format!("the cursor, {cursor}, is out of view"));
            }
        }
    }
    bidi::set_paragraph_rtl(editor, false);
    scroll(editor, 0);
}

/// The byte ranges of the visual lines of `line`, with their y.
fn rows(editor: &TextEditor, line: &str) -> Vec<(i32, usize, usize)> {
    let mut rows: Vec<(i32, usize, usize)> = Vec::new();
    for (at, c) in line.char_indices() {
        let y = editor.position_to_xy(at as i32).1;
        let end = at + c.len_utf8();
        match rows.last_mut() {
            Some(row) if row.0 == y => row.2 = end,
            _ => rows.push((y, at, end)),
        }
    }
    rows
}

unsafe extern "C" {
    fn fl_utf8_next_composed_char(from: *const c_char, end: *const c_char) -> *const c_char;
}

/// Where the cursor can stand in a run: before each of FLTK's composed
/// characters (a letter with its marks, an emoji sequence, all that U+200D
/// ties together), which Left and Right step over as one.
fn stops(line: &str, run: &LevelRun) -> Vec<usize> {
    let mut stops = Vec::new();
    let text = CString::new(line).unwrap(); // the function looks at the end
    let bytes = text.as_bytes_with_nul();
    let mut at = run.start;
    while at < run.end {
        stops.push(at);
        let (from, end) = (bytes[at..].as_ptr(), bytes[run.end..].as_ptr());
        // SAFETY: the function reads UTF-8 from its first argument to its
        // second, and at most the character there.
        let next = unsafe { fl_utf8_next_composed_char(from.cast(), end.cast()) };
        at += (next as usize - from as usize).max(1);
    }
    stops
}

/// The cell of each character of a run goes from its own cursor place to the
/// next one's. (The cursor never shows the far edge of a run's last one.)
fn check(editor: &TextEditor, line: &str, seen: &mut Seen) {
    for (y, start, end) in rows(editor, line) {
        let Some(runs) = level_runs(line, start..end, false) else {
            continue;
        };
        seen.rows += 1;
        let x = |at: usize| editor.position_to_xy(at as i32).0;
        let at = |x: i32, kind| editor.xy_to_position(x, y + 2, kind) as usize;
        for run in &runs {
            let rtl = run.level % 2 == 1;
            for pair in stops(line, run).windows(2) {
                seen.letters += 1;
                let (a, b) = (x(pair[0]), x(pair[1]));
                if if rtl { b > a } else { b < a } {
                    seen.problems
                        .push(format!("ORDER {line:?} at {pair:?}: {a} then {b}"));
                }
                let (left, right) = (a.min(b), a.max(b));
                if right - left < 3 {
                    seen.narrow += 1;
                    continue;
                }
                seen.clicked += 1;
                for px in [left + 1, (left + right) / 2, right - 1] {
                    let found = at(px, PositionType::Character);
                    // A space tied to a letter by U+200D is its own place.
                    if !(pair[0]..pair[1]).contains(&found) {
                        seen.problems.push(format!(
                            "CLICK {line:?} at {px} in {left}..{right}: {found}, not {}",
                            pair[0]
                        ));
                        break;
                    }
                }
            }
        }
        inverse(line, &runs, &x, &at, seen);
        widths(editor, line, &runs, (start, end), &x, seen);
    }
}

/// The cursor's x, clicked, puts the cursor at the same x again.
fn inverse(
    line: &str,
    runs: &[LevelRun],
    x: &dyn Fn(usize) -> i32,
    at: &dyn Fn(i32, PositionType) -> usize,
    seen: &mut Seen,
) {
    for run in runs {
        for pos in stops(line, run) {
            let back = at(x(pos), PositionType::Cursor);
            if (x(back) - x(pos)).abs() <= 1 {
                continue;
            }
            let edge = |p: usize| runs.iter().any(|r| r.start == p || r.end == p);
            if edge(pos) || edge(back) {
                seen.not_inverse_at_an_edge += 1;
            } else {
                seen.problems.push(format!(
                    "INVERSE {line:?} at {pos}, x {}: a click gives {back}, x {}",
                    x(pos),
                    x(back)
                ));
            }
        }
    }
}

/// In a run that is one piece (no tab, no space at an end) the distance
/// between its first and its last cursor place is the width of the drawn
/// text up to its last character.
fn widths(
    editor: &TextEditor,
    line: &str,
    runs: &[LevelRun],
    row: (usize, usize),
    x: &dyn Fn(usize) -> i32,
    seen: &mut Seen,
) {
    let [run] = runs else { return };
    let text = &line[run.start..run.end];
    if text.contains([
        '\t', '\u{202b}', '\u{202e}', '\u{202c}', '\u{2067}', '\u{2069}',
    ]) || text.trim_matches(' ') != text
        || row.1 != line.len()
    {
        return;
    }
    draw::set_font(editor.text_font(), editor.text_size());
    let drawn = draw::width(&format!("\u{202e}{text}\u{202c}"));
    let sum = (x(run.start) - x(run.end)).abs();
    if (f64::from(sum) - drawn).abs() > 1.0 {
        seen.problems
            .push(format!("WIDTH {line:?}: {sum}, drawn {drawn}"));
    }
}

/// What is on screen between the two cursor places of a space is empty, but
/// for the pixels a neighbor may reach over.
fn no_ink_in_spaces(window: &mut Window, editor: &mut TextEditor, line: &str, seen: &mut Seen) {
    window.redraw();
    fltk::app::flush();
    window.make_current();
    let image = draw::capture_window(window).expect("the window's pixels");
    let (width, data) = (
        image.data_w(),
        image.convert(ColorDepth::Rgb8).unwrap().to_rgb_data(),
    );
    let Some(runs) = level_runs(line, 0..line.len(), false) else {
        return;
    };
    let y = editor.position_to_xy(0).1;
    let height = editor.text_size();
    for run in runs {
        for (i, _) in line[run.start..run.end].match_indices(' ') {
            let at = run.start + i;
            if at + 1 >= run.end {
                continue;
            }
            let (a, b) = (
                editor.position_to_xy(at as i32).0,
                editor.position_to_xy(at as i32 + 1).0,
            );
            let (left, right) = (a.min(b) + 1, a.max(b) - 1);
            if left >= right {
                continue;
            }
            seen.spaces += 1;
            let pixel = |px: i32, py: i32| {
                let i = 3 * (py * width + px) as usize;
                &data[i..i + 3]
            };
            let background = pixel(width - 40, y + 2);
            let dark = (left..right)
                .flat_map(|px| (y..y + height).map(move |py| (px, py)))
                .filter(|&(px, py)| {
                    let p = pixel(px, py);
                    i32::from(background[1]) - i32::from(p[1]) > 128
                })
                .count();
            if dark > 3 {
                seen.problems.push(format!(
                    "INK {line:?}: {dark} pixels in the space at {at}, {left}..{right}"
                ));
            }
        }
    }
}
