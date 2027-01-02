//! T0226: a random check of the bidi layout in our fork of FLTK
//! (`Fl_Text_Display_bidi.cxx`), on many lines that mix scripts, digits,
//! signs, brackets, marks, tabs and all the bidi controls (which have signs of
//! their own, T0228), whole and wrapped, with
//! the fonts of the machine it runs on. On every line:
//! - along a run of one direction, the cursor's x only goes one way;
//! - a click on a letter gives that letter;
//! - the cursor put back where a click left it does not move;
//! - the widths of the letters add up to the width of the text as drawn, and
//!   a space's place on screen has no ink in it;
//! - Left always goes left on screen and Right right (T0229), over the
//!   character that is there, and they stop at the same places;
//! - word wrap off, in both paragraph modes, scrolling sideways moves every
//!   cursor place and every click by the offset, all of the line can be
//!   scrolled to, and the view follows the cursor (T0230).
//!
//! Then the arrows, alone and by words, from place to place in texts of many
//! such lines; and in left-to-right texts, where they do what FLTK does. They
//! never leave the cursor inside a CR LF (T0278).
//!
//! The lines are the same on every run. Needs a display, as
//! `tests/rtl_layout_ui.rs`; X11, and Windows (T0232).
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(any(target_os = "linux", windows))]

mod support;

use ferris_pad::app::services::bidi::{self, LevelRun, is_control, level_runs};
use fltk::draw;
use fltk::enums::{ColorDepth, Font, Key};
use fltk::prelude::*;
use fltk::text::{PositionType, TextBuffer, TextEditor, WrapMode};
use fltk::window::Window;
use support::caret::{Arrow, Caret, arrow_problem, caret, letters};
use support::composed::{inside_crlf, stops};
use support::random::Random;
use support::ui_layout::display_available;

/// Enough for the gates; FERRISPAD_RANDOM_LINES asks for another number.
const LINES: usize = 150;

#[derive(Default, Debug)]
struct Seen {
    rows: usize,
    letters: usize,
    clicked: usize,
    /// Letters with no pixel column of their own: marks, joiners, the rest of a
    /// ligature.
    narrow: usize,
    spaces: usize,
    /// Positions at the edge of a run, where the cursor's place and a click
    /// there are not inverse: two positions share that place, or one position
    /// has two places (T0229).
    not_inverse_at_an_edge: usize,
    /// Steps of the cursor with an arrow key.
    steps: usize,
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
    // FerrisPad's own default font, or the one FERRISPAD_RANDOM_FONT names
    // (the space says "neither bold nor italic").
    if let Ok(name) = std::env::var("FERRISPAD_RANDOM_FONT") {
        Font::set_font(Font::Courier, &format!(" {name}"));
    }
    editor.set_text_font(Font::Courier);
    editor.set_text_size(16);
    let lines = std::env::var("FERRISPAD_RANDOM_LINES")
        .map_or(LINES, |n| n.parse().expect("a number of lines"));
    // Another FERRISPAD_RANDOM_SEED gives other lines.
    let seed = std::env::var("FERRISPAD_RANDOM_SEED")
        .map_or(1, |n| n.parse::<u64>().expect("a number, not 0"));
    let mut random = Random::new(seed);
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
        arrows(&mut editor, &line, &mut seen);
        if !wrap && i % 5 == 1 {
            no_ink_in_spaces(&mut window, &mut editor, &line, &mut seen);
        }
        if i % 2 == 0 {
            editor.wrap_mode(WrapMode::None, 0);
            editor.resize(0, 0, 150 + random.below(500) as i32, h);
            scrolling(&mut editor, &line, &mut random, &mut seen);
        }
    }
    for i in 0..lines / 5 {
        walk_about(&mut editor, &mut random, i % 2 == 0, &mut seen);
    }
    for _ in 0..lines / 5 {
        left_to_right(&mut editor, &mut random, &mut seen);
    }
    over_the_limits(&mut editor, &mut seen);
    let problems = std::mem::take(&mut seen.problems);
    eprintln!("RANDOM {seen:?}, problems {}", problems.len());
    assert!(
        problems.is_empty(),
        "{} problems, the first ones:\n{}",
        problems.len(),
        problems[..problems.len().min(25)].join("\n")
    );
    assert!(
        seen.rows > lines / 2 && seen.clicked > 10 * lines && seen.scrolled > lines / 8,
        "{seen:?}"
    );
}

/// Lines over the layout's limit, which FLTK draws on its own path: a bidi control
/// is as wide as its name in guillemets, with no box around it, and the width of a
/// text of any length is known (T0232, both were wrong on Windows).
fn over_the_limits(editor: &mut TextEditor, seen: &mut Seen) {
    let x = |editor: &TextEditor, at: usize| editor.position_to_xy(at as i32).0;
    editor.wrap_mode(WrapMode::None, 0);
    editor.resize(0, 0, 1500, 200);
    for (control, name) in [
        ("\u{200e}", "\u{203a}"),
        ("\u{200f}", "\u{2039}"),
        ("\u{202a}", "«LRE»"),
        ("\u{2066}", "«LRI»"),
        ("\u{2067}", "«RLI»"),
        ("\u{2068}", "«FSI»"),
        ("\u{2069}", "«PDI»"),
    ] {
        let line = format!("ab{control}{}", "x".repeat(17_000));
        editor.buffer().unwrap().set_text(&line);
        let width = x(editor, 2 + control.len()) - x(editor, 2);
        fltk::draw::set_font(Font::Courier, 16);
        let expected = fltk::draw::width(name);
        if (f64::from(width) - expected).abs() > 1.0 {
            let problem = format!("SIGN {name}: {width} wide, not {expected}");
            seen.problems.push(problem);
        }
    }
    // Digits over 2 million pixels wide, then a letter: a click near the start.
    let line = "1".repeat(300_000) + "abc";
    editor.buffer().unwrap().set_text(&line);
    let (left, y) = editor.position_to_xy(0);
    let found = editor.xy_to_position(left + 400, y + 3, PositionType::Cursor);
    if !(30..=50).contains(&found) {
        let problem = format!("FAR 300000 digits: a click at 400 pixels finds {found}");
        seen.problems.push(problem);
    }
    let width = |letters: usize| {
        editor.buffer().unwrap().set_text(&"ب".repeat(letters));
        x(editor, 2 * letters) - x(editor, 0)
    };
    let (short, long) = (width(10_000), width(70_000));
    if (long - 7 * short).abs() > short / 100 {
        let problem = format!("LONG 10000 letters: {short} wide, 70000: {long}");
        seen.problems.push(problem);
    }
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

/// FLTK's binding of the key, called as the key calls it.
fn press(editor: &mut TextEditor, arrow: Arrow) {
    match arrow {
        Arrow::Left => editor.kf_left(),
        Arrow::Right => editor.kf_right(),
        Arrow::WordLeft => editor.kf_ctrl_move(Key::Left),
        Arrow::WordRight => editor.kf_ctrl_move(Key::Right),
    }
}

/// The cursor, scrolled into view first.
fn shown(editor: &mut TextEditor) -> Caret {
    caret(editor).unwrap_or_else(|| {
        editor.show_insert_position();
        fltk::app::check();
        caret(editor).expect("the cursor in view")
    })
}

/// Goes over `line` with Left, from the end that is on the right, and back.
fn arrows(editor: &mut TextEditor, line: &str, seen: &mut Seen) {
    editor.set_insert_position(0);
    let mut walk = |arrow| {
        let mut places = vec![shown(editor)];
        loop {
            let before = places[places.len() - 1];
            press(editor, arrow);
            let after = shown(editor);
            seen.steps += 1;
            if let Some(problem) = arrow_problem(editor, line, false, arrow, before, after)
                .or_else(|| crossed(editor, line, arrow, before, after))
            {
                let width = editor.w();
                seen.problems
                    .push(format!("ARROW {line:?}, {width} wide: {problem}"));
                return Vec::new();
            }
            if after == before {
                return places;
            }
            places.push(after);
            assert!(places.len() < 500, "{line:?}: {arrow:?} never ends");
        }
    };
    walk(Arrow::Right);
    let there: Vec<(usize, i32)> = walk(Arrow::Left).iter().map(|c| (c.row, c.x)).collect();
    let mut back: Vec<(usize, i32)> = walk(Arrow::Right).iter().map(|c| (c.row, c.x)).collect();
    back.reverse();
    if there.is_empty() || back.is_empty() {
        return; // reported
    }
    // In a line that FLTK draws, two positions can share a place.
    let laid_out = level_runs(line, 0..line.len(), false).is_some();
    if laid_out && there != back {
        seen.problems
            .push(format!("BACK {line:?}: Left {there:?}, Right {back:?}"));
    }
    for at in letters(line) {
        editor.set_insert_position(at as i32);
        let place = shown(editor);
        if !there.contains(&(place.row, place.x)) {
            seen.problems
                .push(format!("SKIPPED {line:?}: {place:?}, not in {there:?}"));
        }
    }
}

/// A step goes over the character that a click between its two places gives:
/// to its end, the way it reads, or back to its start.
fn crossed(
    editor: &TextEditor,
    line: &str,
    arrow: Arrow,
    before: Caret,
    after: Caret,
) -> Option<String> {
    if before.row != after.row || (before.x - after.x).abs() < 3 {
        return None;
    }
    let y = editor.position_to_xy(after.pos as i32).1 + 2;
    let middle = (before.x + after.x) / 2 - editor.scroll_col();
    let found = editor.xy_to_position(middle, y, PositionType::Character) as usize;
    let starts = letters(line);
    let start = starts.iter().copied().rfind(|&at| at <= found)?;
    let end = starts.iter().copied().find(|&at| at > found);
    let end = end.unwrap_or(line.len());
    if line[start..end].contains('\u{200d}') {
        return None; // it ties characters only inside one run
    }
    let row_end = editor.line_end(before.row as i32, true) as usize;
    let runs = level_runs(line, before.row..row_end, false)?;
    let run = runs.iter().find(|r| (r.start..r.end).contains(&start))?;
    let good = if (run.level % 2 == 1) == (arrow == Arrow::Left) {
        // The end of a line cut inside a word shows in the next one: the
        // position is then the neighbor's.
        end >= row_end || (start < after.pos && after.pos <= end)
    } else {
        after.pos == start
    };
    (!good).then(|| format!("{arrow:?} over {start}..{end}: from {before:?} to {after:?}"))
}

/// The four keys, by chance, in a text of several lines: some empty, some
/// with no letter, some with CRLF.
fn walk_about(editor: &mut TextEditor, random: &mut Random, wrap: bool, seen: &mut Seen) {
    let mut text = String::new();
    for _ in 0..2 + random.below(6) {
        match random.below(5) {
            0 => {}
            1 => text.push_str("12 - 3"),
            2 => text.push_str("plain text, no more"),
            _ => text.push_str(&random.line()),
        }
        text.push_str(if random.below(4) == 0 { "\r\n" } else { "\n" });
    }
    editor.wrap_mode(
        if wrap {
            WrapMode::AtBounds
        } else {
            WrapMode::None
        },
        0,
    );
    editor.resize(0, 0, 300 + random.below(1200) as i32, 200);
    editor.buffer().unwrap().set_text(&text);
    for _ in 0..10 {
        let mut at = random.below(text.len() + 1);
        while !text.is_char_boundary(at) || inside_an_emoji(&text, at) {
            at -= 1;
        }
        editor.set_insert_position(at as i32);
        let mut before = shown(editor);
        for _ in 0..12 {
            let arrow =
                [Arrow::Left, Arrow::Right, Arrow::WordLeft, Arrow::WordRight][random.below(4)];
            press(editor, arrow);
            seen.steps += 1;
            let after = shown(editor);
            if inside_crlf(&text, after.pos) {
                seen.problems.push(format!(
                    "CRLF {text:?}: {arrow:?} goes from {before:?} into a CR LF"
                ));
            }
            if let Some(problem) = arrow_problem(editor, &text, false, arrow, before, after) {
                seen.problems.push(format!("ABOUT {text:?}: {problem}"));
            }
            before = after;
        }
    }
}

/// Whether `at` is between two parts of an emoji, where no key or click takes
/// the cursor: measured alone, the parts are wider than the whole.
fn inside_an_emoji(text: &str, at: usize) -> bool {
    let flag = |c: &char| ('\u{1f1e6}'..='\u{1f1ff}').contains(c);
    let before = &text[..at];
    match text[at..].chars().next() {
        Some('\u{1f3fb}'..='\u{1f3ff}') => true,
        Some('\u{200d}') => before.ends_with(|c| c >= '\u{1f000}'),
        Some(c) if flag(&c) => before.chars().rev().take_while(flag).count() % 2 == 1,
        Some(c) => c >= '\u{1f000}' && before.ends_with('\u{200d}'),
        None => false,
    }
}

/// With no right-to-left letter in the text the keys do what FLTK's own moves
/// do, from every position.
fn left_to_right(editor: &mut TextEditor, random: &mut Random, seen: &mut Seen) {
    const LATIN: &[&str] = &[
        "abc",
        "Wx_1",
        " ",
        "  ",
        "12",
        "3.5",
        "//",
        "(",
        ", ",
        "\t",
        "\n",
        "\n\n",
        "\r\n",
        "日本",
        "\u{3000}",
        "Ελ",
        "e\u{301}",
        "👩\u{200d}🚀",
        "🇧🇪",
        "✈\u{fe0f}",
        "9\u{fe0f}\u{20e3}",
        "\u{fe0f}",
        "\u{a0}",
        "\u{200d}",
    ];
    let mut text = String::new();
    for _ in 0..random.below(40) {
        text.push_str(LATIN[random.below(LATIN.len())]);
    }
    editor.buffer().unwrap().set_text(&text);
    for (at, _) in text.char_indices().chain([(text.len(), ' ')]) {
        for arrow in [Arrow::Left, Arrow::Right, Arrow::WordLeft, Arrow::WordRight] {
            seen.steps += 1;
            editor.set_insert_position(at as i32);
            press(editor, arrow);
            let found = editor.insert_position();
            if inside_crlf(&text, found as usize) {
                seen.problems.push(format!(
                    "CRLF {text:?}: {arrow:?} from {at} goes to {found}"
                ));
            }
            editor.set_insert_position(at as i32);
            match arrow {
                // An error says that the cursor is at the text's end.
                Arrow::Left => drop(editor.move_left()),
                Arrow::Right => drop(editor.move_right()),
                Arrow::WordLeft => editor.previous_word(),
                Arrow::WordRight => editor.next_word(),
            }
            if editor.insert_position() != found {
                let want = editor.insert_position();
                seen.problems.push(format!(
                    "LATIN {text:?}: {arrow:?} from {at} goes to {found}, not {want}"
                ));
            }
        }
    }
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
            for pair in stops(line, run.start..run.end).windows(2) {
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
        for pos in stops(line, run.start..run.end) {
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
    if text.contains('\t')
        || text.contains(is_control)
        || text.trim_matches(' ') != text
        || row.1 != line.len()
    {
        return;
    }
    draw::set_font(editor.text_font(), editor.text_size());
    let override_ = if run.level % 2 == 1 {
        '\u{202e}'
    } else {
        '\u{202d}'
    };
    let drawn = draw::width(&format!("{override_}{text}\u{202c}"));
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
            // Windows draws the parts of this emoji over each other, and the
            // last one over the text next to it.
            if cfg!(windows) && line[..at].ends_with("\u{200d}👧") {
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
