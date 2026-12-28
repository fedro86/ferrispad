//! T0226: on a line with right-to-left text, the main editor's cursor,
//! clicks and selection match the letters on screen, and all its letters
//! stand on one baseline. T0229: Left always goes left on screen, and Right
//! right.
//!
//! Builds the real main window and `AppState` (as `main.rs` does). Needs a
//! display: like `tests/line_endings_ui.rs` it is skipped without one unless
//! `FERRISPAD_REQUIRE_UI_TESTS=1` (the gates and CI run it under `xvfb-run`,
//! on a private display). X11 only.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window. `tests/bidi_hook_ui.rs` gives FLTK's layout
//! runs that FerrisPad never sends.

#![cfg(target_os = "linux")]

mod support;

use ferris_pad::app::services::bidi::{level_runs, set_paragraph_rtl};
use fltk::draw;
use fltk::prelude::*;
use fltk::text::{PositionType, TextEditor, WrapMode};
use support::caret::{Arrow, arrow_problem, caret, letters};
use support::draw_timing::{Rig, rig};
use support::ui_layout::display_available;
use support::x11;

/// 13 characters, 2 bytes each but the space.
const ARABIC: &str = "مرحبا بالعالم";

#[test]
fn right_to_left_lines_follow_the_letters() {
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
    an_arabic_line(&mut rig);
    every_line_of_the_fixtures(&mut rig);
    the_arrows_go_by_screen(&mut rig, false);
    set_paragraph_rtl(&mut rig.state.editor, true);
    the_arrows_go_by_screen(&mut rig, true);
    set_paragraph_rtl(&mut rig.state.editor, false);
    an_override_shows_reversed(&mut rig);
    a_selection_colours_its_letters(&mut rig);
    two_spaces_are_two_places(&mut rig);
    an_emoji_after_a_space(&mut rig);
    the_far_edge_is_the_last_letters(&mut rig);
    a_carriage_return_is_no_letter(&mut rig);
    one_baseline(&mut rig);
    a_right_to_left_paragraph(&mut rig);
    the_end_of_a_long_line_scrolls_into_view(&mut rig);
    a_wrapped_line(&mut rig);
    a_very_long_line_is_fltks(&mut rig);
    prose_is_laid_out_and_a_patchwork_is_not(&mut rig);
}

fn x(editor: &TextEditor, pos: usize) -> i32 {
    editor.position_to_xy(pos as i32).0
}

/// Where a click at `x` puts the cursor, on the row of position `pos`.
fn click(editor: &TextEditor, pos: usize, x: i32) -> usize {
    let y = editor.position_to_xy(pos as i32).1 + 2;
    editor.xy_to_position(x, y, PositionType::Cursor) as usize
}

/// The byte position after `chars` characters of `text`.
fn after(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(i, _)| i)
}

/// The red test: before T0226 the cursor moved right from the left margin.
fn an_arabic_line(rig: &mut Rig) {
    rig.load("rtl.txt", &format!("{ARABIC}\nHello world\n"));
    let editor = &rig.state.editor;
    let (start, third, end) = (
        x(editor, 0),
        x(editor, after(ARABIC, 3)),
        x(editor, ARABIC.len()),
    );
    assert!(
        third < start,
        "the cursor after the 3rd letter ({third}) must be left of the line's start ({start})"
    );
    assert!(end < third, "the line's end ({end}) must be left of both");
    assert_eq!(
        click(editor, 0, third),
        after(ARABIC, 3),
        "a click between the 3rd and the 4th letter lands there"
    );
    assert_eq!(click(editor, 0, start + 50), 0, "right of the line");
    assert_eq!(click(editor, 0, 0), ARABIC.len(), "left of the line");
}

/// Every line of the fixture the shots use. Inside a run, the cursor moves the
/// way the run reads, and a click near one of two neighbors lands on it. The
/// runs follow each other with the spaces one layout puts between them.
///
/// The lines of rtl-signs.txt have signs and digits before, between and after
/// their letters: alone, a sign can take another font than next to an Arabic
/// letter, and another width.
fn every_line_of_the_fixtures(rig: &mut Rig) {
    let mixed = include_str!("../docs/pr/scenarios/fixtures/rtl-mixed.txt");
    every_line_of(rig, mixed, 7);
    let signs = include_str!("../docs/pr/scenarios/fixtures/rtl-signs.txt");
    every_line_of(rig, signs, 5);
}

fn every_line_of(rig: &mut Rig, text: &str, right_to_left: usize) {
    rig.load("rtl.txt", text);
    let editor = &rig.state.editor;
    let margin = x(editor, text.len()); // on the empty last line
    let mut line_start = 0;
    let mut laid_out = 0;
    for line in text.lines() {
        let runs = level_runs(line, 0..line.len(), false).unwrap_or_default();
        laid_out += usize::from(!runs.is_empty());
        for run in &runs {
            let stops: Vec<usize> = line[run.start..run.end]
                .char_indices()
                .map(|(i, _)| line_start + run.start + i)
                .collect();
            for pair in stops.windows(2) {
                let (a, b) = (x(editor, pair[0]), x(editor, pair[1]));
                if run.level % 2 == 1 {
                    assert!(
                        b <= a,
                        "{line} at {pair:?}: {a} then {b} in a right-to-left run"
                    );
                } else {
                    assert!(
                        b >= a,
                        "{line} at {pair:?}: {a} then {b} in a left-to-right run"
                    );
                }
                if (a - b).abs() >= 4 {
                    let quarter = (b - a) / 4;
                    assert_eq!(click(editor, pair[0], a + quarter), pair[0], "{line}");
                    assert_eq!(click(editor, pair[0], b - quarter), pair[1], "{line}");
                }
            }
        }
        // The cursor never stands at the right edge of a line that begins with
        // a number in right-to-left text (level 2).
        if let Some(first) = runs.first().filter(|run| run.level < 2) {
            let edge = if first.level % 2 == 1 {
                x(editor, line_start)
            } else {
                x(editor, line_start + line.len())
            };
            draw::set_font(editor.text_font(), editor.text_size());
            // The text of each run, and the spaces at its ends as wide as
            // in one layout of the whole line.
            let mut wide = 0.0;
            for run in &runs {
                let text = &line[run.start..run.end];
                wide += draw::width(text.trim_matches(' '));
                let inner = run.start + (text.len() - text.trim_start_matches(' ').len());
                let trail = run.start + text.trim_end_matches(' ').len();
                for (from, to) in [(run.start, inner), (trail, run.end)] {
                    // U+200C has no width and keeps its neighbors apart.
                    let without = format!("{}\u{200c}{}", &line[..from], &line[to..]);
                    wide += draw::width(line) - draw::width(&without);
                }
            }
            assert!(
                (f64::from(edge - margin) - wide).abs() <= 1.0,
                "{line}: {} wide, not {wide}",
                edge - margin
            );
        }
        line_start += line.len() + 1;
    }
    assert_eq!(laid_out, right_to_left, "lines with right-to-left text");
}

/// T0229: on each line of the fixtures, in both paragraph directions (`rtl`),
/// real key presses: from the right end
/// Left goes to the left end, always left on screen and over every place, and
/// Right goes the same way back. With Shift the selection follows the cursor.
/// Before, on the second line, Left moved the cursor right.
fn the_arrows_go_by_screen(rig: &mut Rig, rtl: bool) {
    let mixed = include_str!("../docs/pr/scenarios/fixtures/rtl-mixed.txt");
    let signs = include_str!("../docs/pr/scenarios/fixtures/rtl-signs.txt");
    let _ = rig.state.editor.take_focus();
    for line in mixed.lines().chain(signs.lines()) {
        rig.load("rtl.txt", line);
        // To the right end, which can be a place that no position alone has:
        // "1. " in front of an Arabic line.
        walk(rig, line, rtl, Arrow::Right, 0);
        for shift in [0, x11::SHIFT_MASK] {
            let there = walk(rig, line, rtl, Arrow::Left, shift);
            for at in letters(line) {
                let place = x(&rig.state.editor, at);
                assert!(there.contains(&place), "{line}: {at} at {place} is skipped");
            }
            let mut back = walk(rig, line, rtl, Arrow::Right, shift);
            back.reverse();
            assert_eq!(
                back, there,
                "{line}: Right and Left stop at the same places"
            );
        }
        let there = walk(rig, line, rtl, Arrow::WordLeft, 0);
        let back = walk(rig, line, rtl, Arrow::WordRight, 0);
        let words = line.split(|c: char| c == '_' || c.is_ascii() && !c.is_ascii_alphanumeric());
        let words = words.filter(|word| !word.is_empty()).count();
        for stops in [there, back] {
            assert!(
                (words..=words + 2).contains(&stops.len()),
                "{line}: {stops:?}, {words} words"
            );
        }
    }
}

/// Presses `arrow` until the cursor stays where it is; returns its xs. With
/// Shift, checks that the selection goes from the first position to the
/// cursor's.
fn walk(rig: &mut Rig, line: &str, rtl: bool, arrow: Arrow, shift: u32) -> Vec<i32> {
    let xid = rig.state.window.raw_handle() as u64;
    let (key, ctrl) = match arrow {
        Arrow::Left => (x11::XK_LEFT, 0),
        Arrow::Right => (x11::XK_RIGHT, 0),
        Arrow::WordLeft => (x11::XK_LEFT, x11::CONTROL_MASK),
        Arrow::WordRight => (x11::XK_RIGHT, x11::CONTROL_MASK),
    };
    rig.state.editor.buffer().unwrap().unselect();
    let anchor = rig.state.editor.insert_position();
    let mut before = caret(&rig.state.editor).unwrap();
    let mut xs = vec![before.x];
    loop {
        x11::key(xid, key, ctrl | shift);
        rig.wait();
        let editor = &rig.state.editor;
        let after = caret(editor).unwrap();
        if let Some(problem) = arrow_problem(editor, line, rtl, arrow, before, after) {
            panic!("{line}: {problem}");
        }
        if shift != 0 {
            let selected = editor.buffer().unwrap().selection_position();
            let pos = after.pos as i32;
            let want = (anchor != pos).then(|| (anchor.min(pos), anchor.max(pos)));
            assert_eq!(selected.filter(|(a, b)| a != b), want, "{line}");
        }
        if after == before {
            return xs;
        }
        xs.push(after.x);
        assert!(xs.len() < 200, "{line}: {arrow:?} never ends");
        before = after;
    }
}

/// "left ZYXW right": the letters inside an override are drawn, and so
/// selected and clicked, in the order the bidi algorithm gives them.
fn an_override_shows_reversed(rig: &mut Rig) {
    let line = "left \u{202e}WXYZ\u{202c} right";
    rig.load("override.txt", &format!("{line}\nleft ZYXW right\n"));
    let editor = &rig.state.editor;
    let at = |s: &str| line.find(s).unwrap();
    let plain = line.len() + 1; // the second line, which needs no override
    for (letter, next) in [("W", "X"), ("X", "Y"), ("Y", "Z")] {
        assert!(x(editor, at(letter)) > x(editor, at(next)));
    }
    assert_eq!(x(editor, at("W")), x(editor, plain + 9), "after ZYXW");
    assert_eq!(x(editor, at("Z")), x(editor, plain + 6), "after its Z");
    assert_eq!(x(editor, at("right")), x(editor, plain + 10));
    // The same pixels, letter by letter: the override changes the order only.
    rig.state.editor.set_insert_position(line.len() as i32 + 17);
    let image = Pixels::of_window(rig);
    let editor = &rig.state.editor;
    let (x0, x1) = (x(editor, plain), x(editor, plain + 15));
    let (y0, y1) = (
        editor.position_to_xy(0).1,
        editor.position_to_xy(plain as i32).1,
    );
    for dy in 2..y1 - y0 - 2 {
        for px in x0..x1 {
            assert_eq!(
                image.at(px, y0 + dy),
                image.at(px, y1 + dy),
                "\"ZYXW\" drawn from an override, at {px},{dy}"
            );
        }
    }
}

/// On screen, the background of a selection is under the letters it holds and
/// under no other one: a click there finds a selected letter.
fn a_selection_colours_its_letters(rig: &mut Rig) {
    for (line, selected) in [
        (ARABIC, "رحبا با"),
        ("// تعليق بالعربية", "تعليق بالعربية"),
        ("1. مرحبا بالعالم", "مرحبا"),
        ("البند (1) مرحبا", "بند (1) م"),
        ("Hello مرحبا world 42", "llo مرح"),
        ("שלום FerrisPad עולם", "ום Ferr"),
    ] {
        rig.load("selection.txt", &format!("{line}\nend\n"));
        let start = line.find(selected).unwrap();
        let end = start + selected.len();
        rig.state.editor.set_insert_position(line.len() as i32 + 2);
        let plain = Pixels::of_window(rig);
        let mut buffer = rig.state.editor.buffer().unwrap();
        buffer.select(start as i32, end as i32);
        let image = Pixels::of_window(rig);
        let editor = &rig.state.editor;
        let y = editor.position_to_xy(0).1 + 1; // over the letters
        let find = |px| editor.xy_to_position(px, y, PositionType::Character) as usize;
        let left = x(editor, line.len() + 1); // the next line's start
        let mut coloured = 0;
        for px in left + 1..editor.x() + editor.w() - 40 {
            let at = find(px);
            if find(px - 1) != at || find(px + 1) != at {
                continue; // a pixel shared by two letters
            }
            let is = image.at(px, y) != plain.at(px, y);
            coloured += i32::from(is);
            assert_eq!(is, (start..end).contains(&at), "{line}: {at} at {px}");
        }
        assert!(coloured > 20, "{line}: {coloured}");
        buffer.unselect();
    }
}

/// Two spaces in a run take the empty place between the ink on their two
/// sides, half of it each: the cursor between them stands in the middle, and
/// a selection of the first one colours the right half.
fn two_spaces_are_two_places(rig: &mut Rig) {
    // The second line's spaces come before its first letter.
    for line in ["مرحبا  بالعالم", "//  مرحبا"] {
        rig.load("spaces.txt", &format!("{line}\nend\n"));
        let first = line.find("  ").unwrap();
        rig.state.editor.set_insert_position(line.len() as i32 + 2);
        let plain = Pixels::of_window(rig);
        let mut buffer = rig.state.editor.buffer().unwrap();
        buffer.select(first as i32, first as i32 + 1);
        let selected = Pixels::of_window(rig);
        buffer.unselect();
        let editor = &rig.state.editor;
        let (right, middle, left) = (x(editor, first), x(editor, first + 1), x(editor, first + 2));
        let y = editor.position_to_xy(0).1;
        let height = editor.position_to_xy(line.len() as i32 + 1).1 - y;
        let empty = |px: i32| {
            (y..y + height).all(|py| plain.at(px, py) == plain.at(editor.x() + editor.w() - 60, py))
        };
        // The empty columns around the middle of the two spaces.
        let centre = (left + right) / 2;
        assert!(empty(centre), "{line}: ink at {centre}, in the spaces");
        let ink_left = (0..centre).rev().find(|px| !empty(*px)).unwrap();
        let ink_right = (centre..editor.w()).find(|px| !empty(*px)).unwrap();
        let space = (right - left) / 2;
        assert!(space >= 3, "{line}: a space is {space} wide");
        let places = format!("{line}: {right}, {middle}, {left}; ink {ink_left}, {ink_right}");
        // A letter's own margin, or its ink over it, is less than half a space.
        assert!((ink_right - right).abs() <= space / 2 + 1, "{places}");
        assert!((ink_left - left).abs() <= space / 2 + 1, "{places}");
        assert!((middle - centre).abs() <= 1, "{places}");
        assert_eq!(click(editor, 0, middle), first + 1, "{places}");
        for px in left + 1..right {
            if (px - middle).abs() > 1 {
                let coloured = selected.at(px, y + 1) != plain.at(px, y + 1);
                assert_eq!(coloured, px > middle, "{places}: at {px}");
            }
        }
    }
}

/// The space before an emoji of several characters is measured with all of it:
/// with half a flag it came out too wide, and the cursor before the flag stood
/// in the middle of it.
fn an_emoji_after_a_space(rig: &mut Rig) {
    for emoji in [
        "😀",
        "🇮🇹",
        "👍🏽",
        "1\u{FE0F}\u{20E3}",
        "👨\u{200D}👩\u{200D}👧",
        "❤\u{FE0F}\u{200D}🔥",
    ] {
        for before in ["مرحبا word 😀 ", "مرحبا word "] {
            for rtl in [false, true] {
                let line = format!("{before}{emoji}");
                rig.load("emoji.txt", &format!("{line} word\n"));
                set_paragraph_rtl(&mut rig.state.editor, rtl);
                rig.pump();
                let editor = &rig.state.editor;
                draw::set_font(editor.text_font(), editor.text_size());
                let whole = draw::width(emoji);
                let (left, right) = (x(editor, before.len()), x(editor, line.len()));
                let places = format!("{line}, rtl {rtl}: {left} to {right}, {whole} wide");
                assert!(f64::from(right - left) > whole * 0.75, "{places}");
                let y = editor.position_to_xy(0).1 + 2;
                let first = editor.xy_to_position(left + 1, y, PositionType::Character);
                assert_eq!(first as usize, before.len(), "{places}");
            }
        }
    }
    set_paragraph_rtl(&mut rig.state.editor, false);
}

/// The leftmost pixel of a right-to-left run is its last letter's, not that
/// of what follows the run in the text.
fn the_far_edge_is_the_last_letters(rig: &mut Rig) {
    let line = "Hello مرحبا world";
    rig.load("edge.txt", &format!("{ARABIC}\n{line}\n"));
    let editor = &rig.state.editor;
    let find = |row: usize, px| {
        let y = editor.position_to_xy(row as i32).1 + 2;
        editor.xy_to_position(px, y, PositionType::Character) as usize
    };
    let last = after(ARABIC, 12);
    assert_eq!(find(0, x(editor, ARABIC.len())), last, "a whole line");
    let row = ARABIC.len() + 1;
    let (space, word) = (row + 5, row + 6);
    let end = word + "مرحبا".len();
    let mut found = Vec::new();
    for px in x(editor, space)..x(editor, word) {
        found.push(find(row, px));
    }
    found.dedup();
    assert_eq!(found.first(), Some(&space));
    assert_eq!(found.get(1), Some(&(end - 2)), "{found:?}, not {end}");
    assert_eq!(found.last(), Some(&word));
}

/// The CR of a CRLF line end is not part of the line: nothing of it is drawn,
/// and a click past the end of the line puts the cursor before it.
fn a_carriage_return_is_no_letter(rig: &mut Rig) {
    rig.load("crlf.txt", &format!("{ARABIC}\r\n{ARABIC}\n"));
    let editor = &rig.state.editor;
    let second = ARABIC.len() + 2;
    assert_eq!(click(editor, 0, 0), ARABIC.len(), "before the CR");
    for (i, _) in ARABIC.char_indices().chain([(ARABIC.len(), ' ')]) {
        assert_eq!(x(editor, i), x(editor, second + i), "at {i}");
    }
}

/// The Latin letters of a line with Hebrew or Arabic text are where they are
/// on a line with none, and the Hebrew letters stand on the same baseline.
fn one_baseline(rig: &mut Rig) {
    let lines = ["HHH HHH", "HHH םםם", "HHH مرحبا"];
    rig.load("baseline.txt", &lines.join("\n"));
    rig.state.editor.set_insert_position(0);
    let image = Pixels::of_window(rig);
    let editor = &rig.state.editor;
    let row = |line: usize| {
        let start: usize = lines[..line].iter().map(|l| l.len() + 1).sum();
        (start, editor.position_to_xy(start as i32).1)
    };
    let height = row(1).1 - row(0).1;
    // The last row with ink between two xs of a line, from its top.
    let bottom = |line: usize, x0: i32, x1: i32| {
        let y = row(line).1;
        (0..height)
            .rev()
            .find(|dy| (x0..x1).any(|px| image.at(px, y + dy) != image.at(x1 + 300, y + dy)))
            .expect("ink")
    };
    // From the second H: the cursor stands before the first one.
    let (x0, x1) = (x(editor, 1), x(editor, 3));
    let latin = bottom(0, x0, x1);
    for line in [1, 2] {
        assert_eq!(bottom(line, x0, x1), latin, "HHH of {:?}", lines[line]);
    }
    let start = row(1).0;
    let hebrew = bottom(1, x(editor, start + 10), x(editor, start + 4));
    assert!(
        (hebrew - latin).abs() <= 1,
        "the Hebrew letters end at row {hebrew}, the Latin ones at {latin}"
    );
}

/// A right-to-left paragraph (nothing in the app sets one yet): every line
/// starts at the right edge, a Latin line still reads left to right.
fn a_right_to_left_paragraph(rig: &mut Rig) {
    rig.load("rtl.txt", &format!("{ARABIC}\nHello world\n\na\tb"));
    let latin = ARABIC.len() + 1;
    let empty = latin + 12;
    let tabbed = empty + 1;
    let before = x(&rig.state.editor, latin);
    set_paragraph_rtl(&mut rig.state.editor, true);
    let editor = &rig.state.editor;
    let right = x(editor, 0);
    assert!(right > before + 500, "at the right edge: {right}");
    assert_eq!(x(editor, empty), right, "an empty line");
    assert!(x(editor, after(ARABIC, 3)) < right);
    assert_eq!(x(editor, latin + 11), right, "the Latin line's end");
    assert!(x(editor, latin) < x(editor, latin + 5));
    assert!(
        x(editor, tabbed) > x(editor, tabbed + 2),
        "what follows a tab is to its left"
    );
    let third = x(editor, latin + 3);
    assert_eq!(click(editor, latin, third), latin + 3);
    set_paragraph_rtl(&mut rig.state.editor, false);
    assert_eq!(x(&rig.state.editor, latin), before);
}

/// T0230, the red test: word wrap off, the end of a right-to-left paragraph
/// wider than the window could not be reached. `tests/rtl_scroll_ui.rs` has
/// the other ways to scroll.
fn the_end_of_a_long_line_scrolls_into_view(rig: &mut Rig) {
    let text = include_str!("../docs/pr/scenarios/fixtures/rtl-wrap.txt");
    rig.state.editor.wrap_mode(WrapMode::None, 0);
    rig.load("rtl-wrap.txt", text);
    set_paragraph_rtl(&mut rig.state.editor, true);
    rig.pump();
    let start = x(&rig.state.editor, 0);
    let end = text.find('\n').unwrap();
    rig.state.editor.set_insert_position(end as i32);
    rig.state.editor.show_insert_position();
    rig.pump();
    let editor = &rig.state.editor;
    let (left, at) = (editor.x() + editor.linenumber_width(), x(editor, end));
    assert!(
        (left..start).contains(&at),
        "the cursor at the line's end ({at}) must be in the text area ({left}..{start})"
    );
    rig.state.editor.scroll(1, 0);
    set_paragraph_rtl(&mut rig.state.editor, false);
}

/// Each visual line of a wrapped Arabic line reads right to left from its own
/// right end.
fn a_wrapped_line(rig: &mut Rig) {
    let line = format!("{ARABIC} ").repeat(30);
    rig.load("wrapped.txt", &format!("{line}\nend"));
    rig.state.editor.wrap_mode(WrapMode::AtBounds, 0);
    let editor = &rig.state.editor;
    let top = editor.position_to_xy(0).1;
    let second = (0..line.len())
        .filter(|i| line.is_char_boundary(*i))
        .find(|i| editor.position_to_xy(*i as i32).1 > top)
        .expect("the line wraps");
    let left = editor.x();
    for start in [0, second] {
        assert!(x(editor, start) > left + 500, "starts at its right end");
        assert!(x(editor, start + 6) < x(editor, start));
        assert_eq!(click(editor, start, x(editor, start + 6)), start + 6);
    }
    rig.state.editor.wrap_mode(WrapMode::None, 0);
}

/// A line over the byte limit keeps FLTK's own layout, so that it costs what
/// it did before; the next line is not affected.
fn a_very_long_line_is_fltks(rig: &mut Rig) {
    let long = format!("{ARABIC}{}", " x".repeat(10_000));
    rig.load("long.txt", &format!("{long}\n{ARABIC}\n"));
    let editor = &rig.state.editor;
    assert!(x(editor, 6) > x(editor, 0), "FLTK's own path");
    let next = long.len() + 1;
    assert!(x(editor, next + 6) < x(editor, next), "the next line");
}

/// T0227: a line that changes direction too often keeps FLTK's own layout,
/// since each change costs time. Prose just under the byte limit, with a Latin
/// word in every short sentence, never does.
fn prose_is_laid_out_and_a_patchwork_is_not(rig: &mut Rig) {
    let prose = "كتبت هذا في FerrisPad اليوم. ".repeat(370);
    assert!((15_000..16_384).contains(&prose.len()), "{}", prose.len());
    let patchwork = "ب a ".repeat(400);
    // Three changes in 18 bytes: few enough at any length.
    let list = format!("x = [{}]", "(\"محمد\", 42), ".repeat(250));
    let sentence = &prose[..prose.len() / 370];
    rig.load(
        "bound.txt",
        &format!("{prose}\n{patchwork}\n{sentence}\n{list}\n"),
    );
    let editor = &rig.state.editor;
    assert!(x(editor, 6) < x(editor, 0), "prose is laid out");
    let start = prose.len() + 1;
    assert!(x(editor, start + 3) > x(editor, start), "FLTK's own path");
    // The last sentence is the leftmost: its letters are where they are when
    // it stands alone.
    let alone = start + patchwork.len() + 1;
    let last = prose.len() - sentence.len();
    for (i, _) in sentence.char_indices() {
        let (at, expected) = (x(editor, last + i), x(editor, alone + i));
        assert!(
            (at - expected).abs() <= 1,
            "{at}, not {expected}: byte {i} of the last sentence"
        );
        let found = click(editor, 0, expected);
        assert_eq!(found - last, click(editor, alone, expected) - alone);
    }
    let word = alone + sentence.len() + 1 + list.find('م').unwrap();
    assert!(x(editor, word + 4) < x(editor, word), "a list is laid out");
    // The same text, wrapped: each row has few enough changes.
    rig.state.editor.wrap_mode(WrapMode::AtBounds, 0);
    rig.load("bound.txt", &patchwork);
    let editor = &rig.state.editor;
    assert!(x(editor, 3) < x(editor, 0), "a wrapped patchwork");
    rig.state.editor.wrap_mode(WrapMode::None, 0);
}

/// The main window's pixels.
struct Pixels {
    data: Vec<u8>,
    width: i32,
}

impl Pixels {
    fn of_window(rig: &mut Rig) -> Self {
        rig.state.window.redraw();
        rig.pump();
        rig.state.window.make_current();
        let image = draw::capture_window(&mut rig.state.window).expect("the window's pixels");
        let w = image.data_w();
        let data = image
            .convert(fltk::enums::ColorDepth::Rgb8)
            .unwrap()
            .to_rgb_data();
        Self { data, width: w }
    }

    fn at(&self, x: i32, y: i32) -> [u8; 3] {
        let i = 3 * (y * self.width + x) as usize;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }
}
