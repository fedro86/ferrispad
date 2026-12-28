//! T0228: the 12 characters that only change directions (the bidi controls) are
//! drawn as signs in the editor's text. Each takes room of its own, for the
//! cursor, a click and the selection, in every kind of line, and moves no text to
//! another place in the order. Drawing only: the bytes stay as they are.
//!
//! On the real main window, and in a read-only text display. The signs in random
//! lines are in `tests/rtl_random_ui.rs`. Needs a display, as
//! `tests/rtl_layout_ui.rs`; X11 only. One test function on purpose: fltk-rs pins
//! its "UI thread" to the first thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::ops::Range;

use ferris_pad::app::services::bidi::set_paragraph_rtl;
use fltk::draw;
use fltk::enums::Font;
use fltk::prelude::*;
use fltk::text::{PositionType, TextBuffer, TextDisplay, TextEditor, WrapMode};
use fltk::window::Window;
use support::draw_timing::{Rig, rig};
use support::pixels::Pixels;
use support::ui_layout::display_available;
use support::x11::{self, XK_LEFT, XK_RIGHT};

const CONTROLS: [(&str, &str); 12] = [
    ("LRE", "\u{202a}"),
    ("RLE", "\u{202b}"),
    ("PDF", "\u{202c}"),
    ("LRO", "\u{202d}"),
    ("RLO", "\u{202e}"),
    ("LRI", "\u{2066}"),
    ("RLI", "\u{2067}"),
    ("FSI", "\u{2068}"),
    ("PDI", "\u{2069}"),
    ("LRM", "\u{200e}"),
    ("RLM", "\u{200f}"),
    ("ALM", "\u{61c}"),
];

/// FLTK draws a longer line itself (`BIDI_MAX_LINE` in our fork).
const MAX_LINE: usize = 16384;

#[test]
fn the_bidi_controls_have_signs() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function. Keeps
    // AppState (themes, plugins, session, settings) away from the user's
    // real dirs.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if !display_available() {
        return;
    }
    let mut rig = rig();
    let rig = &mut rig;
    let _ = rig.state.editor.take_focus();
    the_cursor_moves_over_one(rig);
    copying_keeps_the_bytes(rig);
    every_control_in_every_line(rig);
    the_neighbors_have_none(rig);
    each_sign_looks_different(rig);
    the_text_around_it_stays(rig);
    the_two_signs_stand_outside(rig);
    the_keys_step_over_it(rig);
    a_line_that_fltk_draws(rig);
    wrapped_rows_fit(rig);
    a_joiner_before_a_space(rig);
    the_places_inside_an_override_are_in_order(rig);
    a_read_only_display();
}

fn x(editor: &TextEditor, pos: usize) -> i32 {
    editor.position_to_xy(pos as i32).0
}

/// The red test: before T0228 both places had the same x. (In "a<RLO>b" they did
/// not: the b is turned, and the cursor before it stands at its right edge.)
fn the_cursor_moves_over_one(rig: &mut Rig) {
    rig.load("a.txt", "a\u{202e}\nab\n");
    let editor = &rig.state.editor;
    let (before, after) = (x(editor, 1), x(editor, 4));
    assert_eq!(before, x(editor, 6), "after the a, as in \"ab\"");
    assert_ne!(before, after, "the cursor before and after the RLO");
}

fn copying_keeps_the_bytes(rig: &mut Rig) {
    let text: String = CONTROLS
        .iter()
        .map(|(n, c)| format!("{n} א{c}b\n"))
        .collect();
    rig.load("copy.txt", &text);
    rig.state
        .editor
        .buffer()
        .unwrap()
        .select(0, text.len() as i32);
    rig.state.editor.copy();
    rig.load("copy.txt", "");
    rig.state.editor.paste();
    rig.pump();
    assert_eq!(rig.state.editor.buffer().unwrap().text(), text);
}

/// In a line of code and in Arabic and Hebrew text, in both paragraph modes.
fn every_control_in_every_line(rig: &mut Rig) {
    for (before, after) in [("let a = ", "b;"), ("سلام ", "دنیا"), ("שלום ", "a ב")] {
        let line = |control| format!("{before}{control}{after}\n");
        let text: String = CONTROLS.iter().map(|(_, c)| line(c)).collect();
        for rtl in [false, true] {
            set_paragraph_rtl(&mut rig.state.editor, rtl);
            rig.load("a.txt", &text);
            hide_cursor(rig);
            let image = Pixels::of_window(&mut rig.state.window);
            let mut from = 0;
            for (name, control) in CONTROLS {
                from += before.len();
                let what = format!("{name} in {before}..{after}, right to left: {rtl}");
                one_control(&rig.state.editor, &image, from, control.len(), &what);
                from += control.len() + after.len() + 1;
            }
        }
    }
    set_paragraph_rtl(&mut rig.state.editor, false);
}

/// The `len` bytes at `from` have a cell of their own, between two other
/// characters, with something drawn in it.
fn one_control(editor: &TextEditor, image: &Pixels, from: usize, len: usize, what: &str) {
    let y = editor.position_to_xy(from as i32).1;
    let cells: Vec<i32> = (0..editor.w())
        .filter(|&px| editor.xy_to_position(px, y + 2, PositionType::Character) == from as i32)
        .collect();
    assert!(cells.len() >= 5, "{what}: {} pixels", cells.len());
    let (left, right) = (cells[0], cells[cells.len() - 1]);
    assert_eq!(right - left + 1, cells.len() as i32, "{what}: in one piece");
    let place = x(editor, from);
    assert!(
        place == left || place == right + 1,
        "{what}: the cursor at {place}, not at an edge of {left}..{right}"
    );
    // A click goes to the nearer end.
    let click = |px| editor.xy_to_position(px, y + 2, PositionType::Cursor) as usize;
    let mut ends = [click(left + 1), click(right - 1)];
    if place != left {
        ends.reverse();
    }
    assert_eq!(ends, [from, from + len], "{what}: clicks");
    assert!(ink(image, left..right + 1, y), "{what}: something is drawn");
}

fn hide_cursor(rig: &mut Rig) {
    let end = rig.state.editor.buffer().unwrap().length();
    rig.state.editor.set_insert_position(end);
}

/// The pixels between these xs in the row at `y`, down to a font size of 16's
/// baseline.
fn cell(image: &Pixels, xs: Range<i32>, y: i32) -> Vec<[u8; 3]> {
    (y + 1..y + 18)
        .flat_map(|py| xs.clone().map(move |px| (px, py)))
        .map(|(px, py)| image.at(px, py))
        .collect()
}

/// Whether something is drawn there.
fn ink(image: &Pixels, xs: Range<i32>, y: i32) -> bool {
    !cell(image, xs, y).windows(2).all(|p| p[0] == p[1])
}

/// Other invisible characters are not in this ticket: they stay without a sign.
fn the_neighbors_have_none(rig: &mut Rig) {
    for c in ["\u{200c}", "\u{200d}"] {
        rig.load("a.txt", &format!("a{c}b\nab\n"));
        let editor = &rig.state.editor;
        assert_eq!(x(editor, 5), x(editor, 8), "{c:?}: the end of both lines");
    }
}

fn each_sign_looks_different(rig: &mut Rig) {
    // Each on its own line, between two letters that no control turns.
    let text: String = CONTROLS.iter().map(|(_, c)| format!("|{c}|\n")).collect();
    for size in [12, 16] {
        rig.state.set_font_size(size);
        rig.load("a.txt", &text);
        hide_cursor(rig);
        let image = Pixels::of_window(&mut rig.state.window);
        let editor = &rig.state.editor;
        let mut from = 1;
        let mut seen: Vec<(&str, Vec<[u8; 3]>)> = Vec::new();
        for (name, control) in CONTROLS {
            let (a, y) = editor.position_to_xy(from);
            let b = x(editor, from as usize + control.len());
            let picture = cell(&image, a.min(b) + 1..a.max(b).max(a + 5) - 1, y);
            for (other, theirs) in &seen {
                assert_ne!(&picture, theirs, "{name} and {other} at size {size}");
            }
            seen.push((name, picture));
            from += control.len() as i32 + 3;
        }
    }
}

/// In a line of code the text before a sign stays where it is, and the text after
/// it moves by the sign's width, all of it.
fn the_text_around_it_stays(rig: &mut Rig) {
    for (name, control) in CONTROLS {
        // Its own end follows it, or the rest of the line would turn.
        let end = match name {
            "LRE" | "RLE" | "LRO" | "RLO" => "\u{202c}",
            "LRI" | "RLI" | "FSI" => "\u{2069}",
            _ => "",
        };
        let (before, after) = ("if x == 1 { ", "return; } // done");
        let line = format!("{before}{control}{end}{after}");
        rig.load("a.rs", &format!("{line}\n{before}{after}\n"));
        let editor = &rig.state.editor;
        let plain = line.len() + 1;
        // The place before a mark that reads right to left is its right edge, as
        // before a Hebrew letter: hence not that one.
        for i in 0..before.len() {
            assert_eq!(
                x(editor, i),
                x(editor, plain + i),
                "{name}: before it, at {i}"
            );
        }
        let behind = before.len() + control.len() + end.len();
        let wide = x(editor, behind) - x(editor, plain + before.len());
        assert!(wide > 5, "{name}: {wide}");
        for i in 0..=after.len() {
            let there = x(editor, plain + before.len() + i);
            assert_eq!(
                x(editor, behind + i),
                there + wide,
                "{name}: after it, at {i}"
            );
        }
    }
}

/// "left <RLO>WXYZ<PDF> right": the signs are at the two ends of what the
/// override turns, in the order of the file.
fn the_two_signs_stand_outside(rig: &mut Rig) {
    let line = "left \u{202e}WXYZ\u{202c} right";
    rig.load("a.txt", &format!("{line}\n"));
    let editor = &rig.state.editor;
    let at = |s: &str| x(editor, line.find(s).unwrap());
    assert!(at("left") < at("\u{202e}"));
    assert!(at("\u{202e}") < at("Z"), "RLO left of the turned word");
    assert!(at("Z") < at("Y") && at("Y") < at("X") && at("X") < at("W"));
    assert!(at("W") <= at("\u{202c}"), "PDF right of it");
    assert!(at("\u{202c}") < at(" right"));
}

/// Right and Left stop once on each side of a sign.
fn the_keys_step_over_it(rig: &mut Rig) {
    let window = rig.state.window.raw_handle() as u64;
    for (name, control) in CONTROLS {
        if name == "RLO" {
            continue; // the b is turned: `tests/rtl_random_ui.rs`
        }
        rig.load("a.txt", &format!("a{control}b\n"));
        let mut stops = Vec::new();
        let mut xs = Vec::new();
        for key in [XK_RIGHT, XK_RIGHT, XK_RIGHT, XK_LEFT, XK_LEFT, XK_LEFT] {
            x11::key(window, key, 0);
            rig.wait();
            let caret = support::caret::caret(&rig.state.editor).unwrap();
            stops.push(caret.pos);
            xs.push(caret.x);
        }
        assert!(xs[0] < xs[1] && xs[1] < xs[2], "{name}: {xs:?}");
        assert_eq!((xs[3], xs[4]), (xs[1], xs[0]), "{name}: the same places");
        let n = control.len();
        // The start of a mark that reads right to left is on its right.
        let want = if matches!(name, "RLM" | "ALM") {
            [1, 1, 2 + n, 1 + n, 1 + n, 0]
        } else {
            [1, 1 + n, 2 + n, 1 + n, 1, 0]
        };
        assert_eq!(stops, want, "{name}");
    }
}

/// Above the limit on a line's length FLTK draws it itself: the sign is in the
/// text there, and it too has room and a cursor on each side.
fn a_line_that_fltk_draws(rig: &mut Rig) {
    // Each control has its end behind it, so that the rest does not turn.
    let line: String = CONTROLS
        .iter()
        .map(|(_, c)| format!("a{c}\u{202c}\u{2069}b "))
        .chain([" x".repeat(MAX_LINE / 2)])
        .collect();
    for wrap in [WrapMode::None, WrapMode::AtBounds] {
        rig.state.editor.wrap_mode(wrap, 0);
        rig.load("a.txt", &format!("{line}\n"));
        hide_cursor(rig);
        rig.state.editor.scroll(1, 0);
        let image = Pixels::of_window(&mut rig.state.window);
        let editor = &rig.state.editor;
        let mut from = 1;
        for (name, control) in CONTROLS {
            let (a, y) = editor.position_to_xy(from);
            let (b, y2) = editor.position_to_xy(from + control.len() as i32);
            if y == y2 && b < editor.w() {
                assert!(b >= a + 5, "{name}: from {a} to {b}");
                assert!(ink(&image, a..b, y), "{name}: something is drawn");
            }
            from += control.len() as i32 + 9;
        }
    }
    rig.state.editor.wrap_mode(WrapMode::None, 0);
}

/// With word wrap, a row's signs count for where it is cut: nothing is beyond the
/// right edge, whoever draws the line.
fn wrapped_rows_fit(rig: &mut Rig) {
    rig.state.editor.wrap_mode(WrapMode::AtBounds, 0);
    for repeat in [200, 1600] {
        let words: String = (0..repeat)
            .map(|i| format!("word{} {}", CONTROLS[i % 12].1, CONTROLS[(i + 5) % 12].1))
            .collect();
        assert_eq!(words.len() > MAX_LINE, repeat == 1600, "{}", words.len());
        rig.load("a.txt", &format!("{words}\n"));
        let editor = &rig.state.editor;
        let edge = editor.x() + editor.w();
        for (i, _) in words.char_indices().take(1500) {
            let (px, py) = editor.position_to_xy(i as i32);
            assert!(
                px < edge || (px, py) == (0, 0),
                "{repeat}: {i} at {px}, past {edge}"
            );
        }
        assert!(
            editor.position_to_xy(1200).1 > editor.position_to_xy(0).1,
            "it is wrapped"
        );
    }
    rows_begin_where_the_cursor_says(rig);
    rig.state.editor.wrap_mode(WrapMode::None, 0);
}

/// The rows on screen begin where FLTK finds the start of the cursor's row, also
/// when a row is cut inside a word, next to a sign or right before one.
fn rows_begin_where_the_cursor_says(rig: &mut Rig) {
    // A space here and there: what comes after it can be too wide for a row too.
    let line: String = (0..60)
        .map(|i| {
            let gap = if i % 9 == 0 { " " } else { "" };
            format!("iiW{}日{gap}", CONTROLS[i % 12].1)
        })
        .collect();
    let line = format!("{line} 12 {0}{1}wide{0}{0} ", "\u{2069}", "\u{200e}");
    rig.load("a.txt", &format!("{line}\n"));
    let x0 = rig.state.editor.x();
    for width in (130..190).step_by(3) {
        let editor = &mut rig.state.editor;
        editor.resize(x0, editor.y(), width, editor.h());
        let y = |i| editor.position_to_xy(i as i32).1;
        let places: Vec<usize> = line.char_indices().map(|(i, _)| i).collect();
        let shown: Vec<usize> = places
            .windows(2)
            .filter(|p| y(p[0]) < y(p[1]))
            .map(|p| p[1])
            .collect();
        let mut starts: Vec<usize> = places
            .iter()
            .map(|&i| editor.line_start(i as i32) as usize)
            .collect();
        starts.dedup();
        assert!(shown.len() > 5, "{width}: {shown:?}");
        assert_eq!(starts[1..=shown.len()], shown, "{width} pixels wide");
    }
    rig.pump();
}

/// "ه" and a zero-width joiner, the usual sign for a Hijri year: the joiner gives
/// the letter another form, also when the width of the space after it is
/// measured. (4 to 5 pixels off before.)
fn a_joiner_before_a_space(rig: &mut Rig) {
    let letter = "ه\u{200d}";
    for (line, at) in [
        (format!("{letter} سنة"), 0),
        (format!("سنة {letter} سنة"), 7),
    ] {
        rig.load("a.txt", &format!("{line}\n"));
        let editor = &rig.state.editor;
        let drawn = |text: &str| {
            draw::set_font(editor.text_font(), editor.text_size());
            draw::width(&format!("\u{202e}{text}\u{202c}"))
        };
        let wide = f64::from(x(editor, at) - x(editor, at + letter.len()));
        let whole = drawn(letter);
        assert!((wide - whole).abs() <= 1.0, "{line}: {wide}, drawn {whole}");
    }
    // A joiner after the space goes with the sign that follows it.
    let line = "مرح ── \u{200d}! — مرح";
    rig.load("a.txt", &format!("{line}\n"));
    let editor = &rig.state.editor;
    let places: Vec<i32> = line.char_indices().map(|(i, _)| x(editor, i)).collect();
    assert!(places.is_sorted_by(|a, b| a >= b), "{places:?}");
}

/// Along the text of an override the cursor goes one way: also at a sign or a
/// digit between Arabic letters, whose font and width depend on them. (In the
/// first line the ":" and the "1" went back 4 to 5 pixels, in the second the
/// space after the comma 2.)
fn the_places_inside_an_override_are_in_order(rig: &mut Rig) {
    for (line, text) in [
        ("\u{202d}پژ:مرح با1.مرح\u{202c}", "پژ:مرح با1.مرح"),
        ("\u{202e} : 12، \u{202c} אבג", " : 12، "),
    ] {
        rig.load("a.txt", &format!("{line}\n"));
        let editor = &rig.state.editor;
        let mut places: Vec<i32> = text.char_indices().map(|(i, _)| x(editor, 3 + i)).collect();
        if line.starts_with('\u{202e}') {
            places.reverse();
        }
        assert!(places.is_sorted(), "{line:?}: {places:?}");
    }
}

/// The split view's left pane and the read-only viewer are such displays.
fn a_read_only_display() {
    let mut window = Window::new(0, 0, 400, 100, "read only");
    let mut display = TextDisplay::new(0, 0, 400, 100, "");
    let mut buffer = TextBuffer::default();
    buffer.set_text("let a = \u{202e}1;\n");
    display.set_buffer(buffer);
    display.set_text_font(Font::Courier);
    window.end();
    window.show();
    let _ = Pixels::of_window(&mut window);
    let place = |pos| display.position_to_xy(pos).0;
    assert!(place(8) + 5 < place(11).max(place(12)));
}
