//! T0229: where two directions meet, one position in the text has two places
//! on screen. The cursor remembers which one it is at, and what is drawn,
//! `position_to_xy` and the next key agree. Also: from line to line, words,
//! double click, Page Up and Down, line ends next to a joiner, the split view's
//! pane, and the lines that FLTK draws itself.
//!
//! Real X events on the real main window. That Left always goes left is
//! checked on the fixtures in `tests/rtl_layout_ui.rs` and on random lines in
//! `tests/rtl_random_ui.rs`. Needs a display, as those; X11 only. One test
//! function on purpose: fltk-rs pins its "UI thread" to the first thread that
//! creates a window.

#![cfg(target_os = "linux")]

mod support;

use ferris_pad::app::plugins::widgets::{SplitDisplayMode, SplitPane, SplitViewRequest};
use ferris_pad::ui::editor_container::install_editor_handler;
use fltk::enums::Key;
use fltk::group::{Flex, Group};
use fltk::prelude::*;
use fltk::text::{PositionType, TextEditor, WrapMode};
use support::draw_timing::{Rig, rig};
use support::ui_layout::display_available;
use support::x11::{self, CONTROL_MASK, SHIFT_MASK, XK_LEFT, XK_RIGHT};

const BACKSPACE: u64 = 0xff08;
const TAB: u64 = 0xff09;
const HOME: u64 = 0xff50;
const UP: u64 = 0xff52;
const DOWN: u64 = 0xff54;
const PAGE_UP: u64 = 0xff55;
const PAGE_DOWN: u64 = 0xff56;
const END: u64 = 0xff57;
const INSERT: u64 = 0xff63;
const DELETE: u64 = 0xffff;

/// On screen: "abc", the Hebrew word from its last letter to its first, "def".
const LINE: &str = "abc שלום def";
/// The Hebrew word's first byte: its place is at the word's right edge, and
/// that of the space before it at the left one.
const WORD: i32 = 4;
/// The byte after the word: the other way around.
const AFTER: i32 = 12;

#[test]
fn the_cursor_remembers_its_side() {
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
    over_the_border(rig);
    what_keeps_the_side(rig);
    what_changes_the_side(rig);
    up_and_down(rig);
    the_kept_x_follows_the_side(rig);
    a_click_takes_the_nearer_side(rig);
    a_click_inside_a_selection(rig);
    a_press_beside_a_line(rig);
    a_press_beside_a_very_long_line(rig);
    a_text_drag_starts_on_selected_text(rig);
    a_border_scrolled_sideways(rig);
    up_and_down_scrolled_sideways(rig);
    the_column_over_other_lines(rig);
    typing_and_deleting(rig);
    a_joiner_after_a_flag(rig);
    correcting_a_word(rig);
    deleting_keeps_the_place(rig);
    undo_and_redo(rig);
    replacing_a_selection(rig);
    selections(rig);
    an_edge_of_a_selection(rig);
    a_joined_letter_is_one_step(rig);
    words(rig);
    a_double_click(rig);
    a_double_click_in_latin_text(rig);
    from_line_to_line(rig);
    carriage_returns(rig);
    a_joiner_at_a_line_end(rig);
    many_lines_with_no_letter(rig);
    wrapped_rows(rig);
    lines_fltk_draws(rig);
    a_cut_row_fltk_draws(rig);
    line_ends_with_cmd(rig);
    the_split_view(rig);
}

fn press(rig: &mut Rig, key: u64, state: u32) -> i32 {
    x11::key(rig.state.window.raw_handle() as u64, key, state);
    rig.wait();
    rig.state.editor.insert_position()
}

/// The position after each of `n` presses of `key`.
fn presses(rig: &mut Rig, key: u64, state: u32, n: usize) -> Vec<i32> {
    (0..n).map(|_| press(rig, key, state)).collect()
}

fn set(rig: &mut Rig, pos: i32) {
    rig.state.editor.set_insert_position(pos);
}

/// The x of the cursor.
fn cursor(rig: &Rig) -> i32 {
    let editor = &rig.state.editor;
    editor.position_to_xy(editor.insert_position()).0
}

/// The x of the character at `pos`: the cursor must be at another position.
fn x(rig: &Rig, pos: i32) -> i32 {
    assert_ne!(rig.state.editor.insert_position(), pos);
    rig.state.editor.position_to_xy(pos).0
}

/// Loads `LINE` between two other lines, 4 letters each, and takes the cursor
/// with Right to the word's left edge; returns the two edges.
fn to_the_left_edge(rig: &mut Rig) -> (i32, i32) {
    rig.load("side.txt", &format!("{LINE}\n{LINE}\n"));
    let edges = (x(rig, AFTER - 2), x(rig, WORD));
    set(rig, WORD - 1);
    assert_eq!(press(rig, XK_RIGHT, 0), WORD);
    let left = cursor(rig);
    assert!(left < edges.0, "left of the word's last letter");
    (left, edges.1)
}

/// Every step of the line, and what is drawn at each side of the border.
fn over_the_border(rig: &mut Rig) {
    let (left, right) = to_the_left_edge(rig);
    // The cursor on screen is at that place, and not at the other one.
    rig.state.editor.show_cursor(false);
    let without = pixels(rig);
    rig.state.editor.show_cursor(true);
    let y = rig.state.editor.position_to_xy(WORD).1;
    let shows = |rig: &mut Rig| {
        let with = pixels(rig);
        [left, right].map(|x| {
            let at = 3 * ((y + 4) * rig.state.window.w() + x) as usize;
            without[at..at + 3] != with[at..at + 3]
        })
    };
    assert_eq!(shows(rig), [true, false], "at the left edge");
    // Only the side changes, and the position does not.
    let window = rig.state.window.raw_handle() as u64;
    x11::click(window, right + 1, y + 5, 0);
    assert_eq!(shows(rig), [false, true], "after a click");
    // The pointer is in the editor by now: nothing else draws the line again.
    x11::click(window, left - 1, y + 5, 0);
    assert_eq!(shows(rig), [true, false], "after a click at the other side");
    x11::click(window, 600, y + 200, 0);
    to_the_left_edge(rig);
    assert_eq!(presses(rig, XK_RIGHT, 0, 6), [10, 8, 6, 4, 13, 14]);
    assert_eq!(presses(rig, XK_LEFT, 0, 6), [13, 12, 6, 8, 10, 12]);
    assert_eq!(cursor(rig), left, "the other position with this place");
    assert_eq!(presses(rig, XK_LEFT, 0, 4), [3, 2, 1, 0]);
    presses(rig, XK_RIGHT, 0, 8);
    assert_eq!(
        (rig.state.editor.insert_position(), cursor(rig)),
        (WORD, right)
    );
    assert_eq!(shows(rig), [false, true], "at the right edge");
}

fn pixels(rig: &mut Rig) -> Vec<u8> {
    rig.pump();
    rig.state.window.make_current();
    let image = fltk::draw::capture_window(&mut rig.state.window).expect("the window's pixels");
    image
        .convert(fltk::enums::ColorDepth::Rgb8)
        .unwrap()
        .to_rgb_data()
}

/// The cursor stays where it is while nothing moves it and no text changes.
fn what_keeps_the_side(rig: &mut Rig) {
    let (left, _) = to_the_left_edge(rig);
    rig.state.editor.scroll(2, 0);
    rig.pump();
    rig.state.editor.scroll(1, 0);
    rig.pump();
    assert_eq!(cursor(rig), left, "a scroll");
    rig.state.editor.redraw();
    let _ = rig.split_panel.container.take_focus();
    let _ = rig.state.editor.take_focus();
    rig.pump();
    assert_eq!(cursor(rig), left, "a redraw, the focus");
    set(rig, WORD);
    assert_eq!(cursor(rig), left, "a call with the same position");
    rig.state.set_font_size(24);
    rig.pump();
    let (first, last) = (x(rig, WORD - 1), x(rig, AFTER - 2));
    assert!(
        first < cursor(rig) && cursor(rig) < last,
        "another font size"
    );
    assert_eq!(press(rig, XK_RIGHT, 0), AFTER - 2);
    rig.state.set_font_size(16);
    rig.pump();
}

/// A cursor call with another position, and an edit, forget it.
fn what_changes_the_side(rig: &mut Rig) {
    let (_, right) = to_the_left_edge(rig);
    set(rig, 0);
    set(rig, WORD);
    assert_eq!(cursor(rig), right, "a cursor call");
    assert_eq!(press(rig, XK_RIGHT, 0), AFTER + 1, "and the next key");

    let (_, right) = to_the_left_edge(rig);
    let mut buffer = rig.state.editor.buffer().unwrap();
    buffer.insert(LINE.len() as i32 + 1, "x");
    rig.wait();
    assert_eq!(cursor(rig), right, "an edit in another line");
    to_the_left_edge(rig);
    buffer.insert(0, "x");
    rig.wait();
    assert_eq!(rig.state.editor.insert_position(), WORD + 1);
    set(rig, 0);
    let at = x(rig, WORD + 1);
    set(rig, WORD + 1);
    assert_eq!(cursor(rig), at, "an edit before the cursor");

    to_the_left_edge(rig);
    assert_eq!(press(rig, END, 0), LINE.len() as i32, "End");
    assert_eq!(press(rig, HOME, 0), 0, "Home");
    // In a line that reads right to left they are its right and left ends.
    rig.load("side.txt", "שלום abc");
    assert_eq!(press(rig, END, 0), 12);
    set(rig, 8);
    assert_eq!(press(rig, HOME, 0), 0);
}

/// Up and Down take the place that is nearer to the x they keep, and so do
/// Page Up and Page Down.
fn up_and_down(rig: &mut Rig) {
    let line = LINE.len() as i32 + 1;
    let text = format!("{LINE}\n").repeat(100);
    rig.load("side.txt", &text);
    for (down, up) in [(DOWN, UP), (PAGE_DOWN, PAGE_UP)] {
        for steps in 1..=11 {
            set(rig, 0);
            presses(rig, XK_RIGHT, 0, steps);
            let at = cursor(rig);
            assert!(press(rig, down, 0) >= line);
            assert!((cursor(rig) - at).abs() <= 1, "{steps} steps, down");
            presses(rig, down, 0, 1);
            presses(rig, up, 0, 2);
            assert!((cursor(rig) - at).abs() <= 1, "{steps} steps, up again");
            // The same place: the next key goes on from there.
            press(rig, XK_RIGHT, 0);
            assert!(cursor(rig) > at, "{steps} steps, then Right");
        }
    }
}

/// A click at the other side of the same position is a move: Up and Down go on
/// from there, and not from the x they kept.
fn the_kept_x_follows_the_side(rig: &mut Rig) {
    let (left, right) = to_the_left_edge(rig);
    let line = LINE.len() as i32 + 1;
    let window = rig.state.window.raw_handle() as u64;
    for (from, to) in [(left, right), (right, left)] {
        set(rig, 0);
        let y = rig.state.editor.position_to_xy(WORD).1 + 5;
        x11::click(window, from, y, 0);
        rig.wait();
        let at = press(rig, DOWN, 0);
        assert!(at > line);
        assert_eq!(cursor(rig), from);
        let y = rig.state.editor.position_to_xy(at).1 + 5;
        x11::click(window, to, y, 0);
        rig.wait();
        // The same position, at its other place.
        assert_eq!((rig.state.editor.insert_position(), cursor(rig)), (at, to));
        press(rig, UP, 0);
        assert_eq!(cursor(rig), to, "Up after a click at {to}");
    }
}

fn a_click_takes_the_nearer_side(rig: &mut Rig) {
    let (left, right) = to_the_left_edge(rig);
    let window = rig.state.window.raw_handle() as u64;
    let y = rig.state.editor.position_to_xy(WORD).1 + 5;
    for (at, next) in [
        (left - 2, AFTER - 2),
        (left + 2, AFTER - 2),
        (right - 2, AFTER + 1),
        (right + 2, AFTER + 1),
    ] {
        x11::click(window, 600, y + 200, 0); // not a double click
        rig.wait();
        x11::click(window, at, y, 0);
        rig.wait();
        let place = cursor(rig);
        assert!((place - at).abs() <= 2, "a click at {at}: {place}");
        assert_eq!(press(rig, XK_RIGHT, 0), next, "after a click at {at}");
    }
    // Shift+click: the selection's end, from which an arrow goes on.
    set(rig, 0);
    x11::click(window, left - 2, y, SHIFT_MASK);
    rig.wait();
    let selected = rig.state.editor.buffer().unwrap().selection_position();
    assert_eq!(selected, Some((0, WORD)));
    assert_eq!(cursor(rig), left);
    assert_eq!(press(rig, XK_RIGHT, 0), AFTER - 2);
}

/// The same place as with no selection: the cursor goes there on release.
fn a_click_inside_a_selection(rig: &mut Rig) {
    let (left, right) = to_the_left_edge(rig);
    let window = rig.state.window.raw_handle() as u64;
    let y = rig.state.editor.position_to_xy(WORD).1 + 5;
    for (at, next) in [(left, AFTER - 2), (right, AFTER + 1)] {
        x11::click(window, 600, y + 200, 0);
        rig.wait();
        let mut buffer = rig.state.editor.buffer().unwrap();
        buffer.select(0, buffer.length());
        x11::click(window, at, y, 0);
        rig.wait();
        assert!(!buffer.selected());
        assert_eq!(cursor(rig), at);
        assert_eq!(press(rig, XK_RIGHT, 0), next);
    }
}

/// T0243: beside a line, on the side of its first word, the nearest position
/// is that word's start. With the word selected, a press there and a drag to
/// the next line selects text, and does not move the word.
fn a_press_beside_a_line(rig: &mut Rig) {
    let window = rig.state.window.raw_handle() as u64;
    let mut wrong = Vec::new();
    for (rtl, line, word) in [(false, "هذا الإصدار", "هذا"), (true, "first word", "first")]
    {
        rig.set_rtl(rtl);
        let text = format!("{line}\nsecond line\n");
        rig.load("side.txt", &text);
        let editor = &rig.state.editor;
        let mut buffer = editor.buffer().unwrap();
        let to_pos = line.len() as i32 + 5; // in "second line"
        let to = editor.position_to_xy(to_pos);
        let row = editor.position_to_xy(0).1 + 5;
        let beside = if rtl {
            editor.position_to_xy(line.len() as i32).0 - 150
        } else {
            editor.position_to_xy(0).0 + 150
        };
        buffer.select(0, word.len() as i32);
        rig.wait();
        x11::drag_and_drop(window, (beside, row), (to.0, to.1 + 5));
        rig.pump();
        let got = (buffer.text(), buffer.selection_position());
        let want = (text, Some((0, to_pos)));
        if got != want {
            wrong.push(format!("right to left {rtl}: {got:?}, not {want:?}"));
        }
    }
    rig.set_rtl(false);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The same beside a line that FLTK draws itself, too long for the layout, in a
/// right-to-left paragraph scrolled past its left end, where it begins.
fn a_press_beside_a_very_long_line(rig: &mut Rig) {
    let line = "word ".repeat(3400);
    assert!(line.len() > 16_384);
    rig.load("side.txt", &format!("{line}\n{line}and a longer one\n"));
    rig.set_rtl(true);
    rig.state.editor.wrap_mode(WrapMode::None, 0);
    rig.pump();
    rig.state.editor.scroll(1, i32::MAX / 2);
    rig.pump();
    let window = rig.state.window.raw_handle() as u64;
    let mut buffer = rig.state.editor.buffer().unwrap();
    let (x, y) = rig.state.editor.position_to_xy(0);
    let blank = x - rig.state.editor.x() - rig.state.editor.linenumber_width();
    assert!(blank > 60 && blank < rig.state.editor.w() / 2, "{blank}");
    for (at, drags) in [(x + 5, true), (x - 40, false)] {
        buffer.select(0, 4);
        x11::press(window, (at, y + 5));
        rig.wait();
        assert_eq!(
            buffer.selection_position() == Some((0, 4)),
            drags,
            "at {at}, from {x}"
        );
        x11::drop(window, (at, y + 5));
        rig.wait();
    }
    not_scrolled(rig);
}

/// Where a press starts a text drag, against what is on screen: only on a
/// background drawn as selected, and always well inside one if FLTK's nearest
/// position is selected too. On both sides of every edge of the selection, and
/// beside the lines. In both orders, wrapped, scrolled sideways, with tabs, over
/// several lines, and on an empty line in a selection.
fn a_text_drag_starts_on_selected_text(rig: &mut Rig) {
    let long = format!("{ARABIC} ").repeat(12);
    let lines = [
        ARABIC,
        "first word 42",
        "",
        "\tهذا\tword\t",
        long.trim_end(),
        "last",
    ];
    let text = lines.join("\n");
    let start = |n: usize| lines[..n].iter().map(|l| l.len() as i32 + 1).sum::<i32>();
    let word = "هذا".len() as i32;
    let selections = [
        ("the first word", 0, word),
        ("the second word", word + 1, word + 10),
        ("the first line", 0, start(1) - 1),
        ("with its line end", 0, start(1)),
        ("a Latin word", start(1), start(1) + 5),
        ("the last Latin word", start(2) - 3, start(2) - 1),
        ("the empty line", start(2) - 3, start(3) + 1),
        ("between tabs", start(3) + 1, start(3) + 1 + word),
        ("a tab", start(3) + 1 + word, start(3) + 2 + word),
        ("over a wrap", start(4) + 100, start(4) + 260),
        ("everything", 0, text.len() as i32),
    ];
    let window = rig.state.window.raw_handle() as u64;
    let mut buffer = rig.state.editor.buffer().unwrap();
    let mut wrong = Vec::new();
    let (mut drags, mut others) = (0, 0);
    for (rtl, wrap, scrolled) in [(false, true, 0), (true, false, 60)] {
        rig.set_rtl(rtl);
        rig.load("side.txt", &text);
        let mode = if wrap {
            WrapMode::AtBounds
        } else {
            WrapMode::None
        };
        rig.state.editor.wrap_mode(mode, 0);
        rig.pump();
        rig.state.editor.scroll(1, scrolled);
        let plain = pixels(rig);
        let editor = &rig.state.editor;
        let height = editor.position_to_xy(start(2)).1 - editor.position_to_xy(start(1)).1;
        let first = rig.state.editor.y() + 3; // the text area's margin
        let left = (editor.x() + editor.linenumber_width() + 6) as usize;
        let right = (editor.x() + editor.w() - 24) as usize;
        let width = rig.state.window.w() as usize;
        for (n, (name, from, to)) in selections.into_iter().enumerate() {
            buffer.select(from, to);
            let marked = pixels(rig);
            assert_eq!(rig.state.editor.scroll_col(), scrolled);
            for row in 0..11 {
                let y = first + row * height;
                let selected: Vec<bool> = (0..width)
                    .map(|x| {
                        let at = ((y + 1) as usize * width + x) * 3;
                        plain[at..at + 3] != marked[at..at + 3]
                    })
                    .collect();
                let edges = (left + 1..right).filter(|&x| selected[x] != selected[x - 1]);
                let mut places: Vec<usize> = edges
                    .flat_map(|x| [x - 30, x - 3, x + 3, x + 30])
                    .chain([left + 30, right - 30].into_iter().filter(|&x| selected[x]))
                    .filter(|x| (left + 14..right - 14).contains(x))
                    .collect();
                places.sort_unstable();
                // Two presses in 3 pixels are a double click, also for the next
                // selection: it gets another height.
                places.dedup_by(|b, a| *b - *a <= 3);
                for x in places {
                    let at = (x as i32, y + 5 + n as i32 % 2 * 6);
                    x11::press(window, at);
                    rig.wait();
                    let drag = buffer.selection_position() == Some((from, to));
                    x11::drop(window, at);
                    rig.wait();
                    buffer.select(from, to);
                    // The press can scroll the cursor into view.
                    if rig.state.editor.scroll_col() != scrolled {
                        rig.state.editor.scroll(1, scrolled);
                        rig.wait();
                    }
                    if drag {
                        drags += 1;
                    } else {
                        others += 1;
                    }
                    let around = &selected[x - 14..x + 14];
                    let inside = around.iter().all(|&s| s);
                    // The half of a letter next to the selection: FLTK's own
                    // rule, in a line it draws itself.
                    let half = !rtl && row == 1 && around.contains(&true);
                    let editor = &rig.state.editor;
                    let nearest = editor.xy_to_position(at.0, at.1, PositionType::Cursor);
                    let held = (from..to).contains(&nearest);
                    if (drag && !selected[x] && !half) || (!drag && inside && held) {
                        wrong.push(format!(
                            "right to left {rtl}, wrap {wrap}, {scrolled}, {name}, \
                             row {row}, x {x}: drag {drag}, selected {}",
                            selected[x]
                        ));
                    }
                }
            }
        }
        buffer.unselect();
    }
    rig.set_rtl(false);
    rig.state.editor.wrap_mode(WrapMode::AtBounds, 0);
    let few: Vec<_> = wrong.iter().step_by(wrong.len() / 40 + 1).collect();
    assert!(wrong.is_empty(), "{} presses: {few:#?}", wrong.len());
    assert!(drags > 25 && others > 50, "{drags} and {others}");
}

/// `n` lines of 40 times `ARABIC`, right to left with word wrap off, and the
/// view `offset` pixels away from their start, at the right edge.
fn scrolled(rig: &mut Rig, n: usize, offset: i32) -> i32 {
    let line = format!("{ARABIC} ").repeat(40);
    rig.load("side.txt", &format!("{line}\n").repeat(n));
    rig.set_rtl(true);
    rig.state.editor.wrap_mode(WrapMode::None, 0);
    rig.pump();
    let start = rig.state.editor.position_to_xy(0).0;
    rig.state.editor.scroll(1, offset);
    rig.pump();
    assert_eq!(rig.state.editor.position_to_xy(0).0, start + offset);
    line.len() as i32
}

fn not_scrolled(rig: &mut Rig) {
    rig.set_rtl(false);
    rig.state.editor.wrap_mode(WrapMode::AtBounds, 0);
    rig.pump();
}

/// In a right-to-left paragraph that is scrolled, a click, a drag and a
/// release inside a selection take the side of the border under the pointer.
fn a_border_scrolled_sideways(rig: &mut Rig) {
    let line = scrolled(rig, 12, 1500);
    let window = rig.state.window.raw_handle() as u64;
    let step = ARABIC.len() as i32 + 1;
    let y = rig.state.editor.position_to_xy(0).1 + 5;
    let width = rig.state.editor.w();
    // The Latin words in view, by the x of their left and right edges.
    let words: Vec<(i32, i32, i32)> = (0..line / step)
        .map(|k| k * step + LATIN)
        .map(|at| (at, x(rig, at), x(rig, at + LATIN_END - LATIN - 1)))
        .filter(|(_, left, right)| *left > 60 && *right < width - 60)
        .collect();
    assert!(words.len() >= 2, "{words:?}");
    let away = |rig: &mut Rig| {
        x11::click(window, 300, y + 100, 0); // another line: not a double click
        rig.wait();
        rig.state.editor.buffer().unwrap().unselect();
    };
    for (at, left, last) in words {
        let end = at + LATIN_END - LATIN;
        // The word's right edge: one letter after its last one's place.
        let right = last + (last - left) / (LATIN_END - LATIN - 1);
        // The position before the word is at its left edge and, as the space's
        // far edge, at its right one; the position after it the other way
        // around. So a click near an edge gives one of the two, there.
        for edge in [left, right] {
            for near in [edge - 2, edge + 2] {
                let here = |rig: &Rig, what: &str| {
                    let pos = rig.state.editor.insert_position();
                    assert!((at - 1..=end + 1).contains(&pos), "{what}: {pos}");
                    let place = cursor(rig);
                    assert!(
                        (place - near).abs() <= 6,
                        "{what} at {near}, of {left}..{right}: the cursor is at {place}"
                    );
                };
                away(rig);
                x11::click(window, near, y, 0);
                rig.wait();
                here(rig, "a click");

                away(rig);
                x11::drag(window, (near - 40, y), (near, y));
                rig.wait();
                here(rig, "a drag");
                x11::drop(window, (near, y));
                rig.wait();

                away(rig);
                let mut buffer = rig.state.editor.buffer().unwrap();
                buffer.select(0, buffer.length());
                x11::click(window, near, y, 0);
                rig.wait();
                assert!(!buffer.selected());
                here(rig, "a click in a selection");
            }
        }
    }
    not_scrolled(rig);
}

/// Up and Down keep the x, also left of where the text area begins when the
/// lines are not scrolled.
fn up_and_down_scrolled_sideways(rig: &mut Rig) {
    let line = scrolled(rig, 6, 1500);
    let middle = rig.state.editor.w() / 2;
    set(rig, line);
    // The third letter of a Latin word in the middle of the view.
    let at = (0..40)
        .map(|k| k * (ARABIC.len() as i32 + 1) + LATIN + 3)
        .min_by_key(|at| (x(rig, *at) - middle).abs())
        .unwrap();
    set(rig, at);
    let place = cursor(rig);
    for (key, n) in [(DOWN, 4), (UP, 4)] {
        for i in 1..=n {
            press(rig, key, 0);
            let row = if key == DOWN { i } else { n - i };
            assert_eq!(rig.state.editor.insert_position(), row * (line + 1) + at);
            assert_eq!(cursor(rig), place);
        }
    }
    not_scrolled(rig);
}

/// Up and Down, alone, with Shift and by pages, keep the column over a short
/// line, an empty one and a left-to-right one, in both kinds of paragraph, also
/// when the view is scrolled between two presses.
fn the_column_over_other_lines(rig: &mut Rig) {
    let long = format!("{ARABIC} ").repeat(40);
    let text = format!("{long}\nهذا\n{long}\n\n{long}\nabc\n").repeat(20);
    let mut wrong = Vec::new();
    for rtl in [true, false] {
        rig.load("side.txt", &text);
        rig.set_rtl(rtl);
        rig.state.editor.wrap_mode(WrapMode::None, 0);
        rig.state.editor.scroll(1, 1500);
        rig.pump();
        set(rig, long.len() as i32);
        let middle = rig.state.editor.w() / 2;
        // Inside a Latin word, where no position has two places.
        let at = (0..40)
            .map(|k| k * (ARABIC.len() as i32 + 1) + LATIN + 3)
            .min_by_key(|at| (x(rig, *at) - middle).abs())
            .unwrap();
        // The cursor's line: how far into it the cursor is, or `None` when it is
        // not a long one.
        let column = |rig: &Rig| {
            let pos = rig.state.editor.insert_position() as usize;
            let start = text[..pos].rfind('\n').map_or(0, |i| i + 1);
            text[start..].starts_with(&long).then_some(pos - start)
        };
        for shift in [0, SHIFT_MASK] {
            for (down, up) in [(DOWN, UP), (PAGE_DOWN, PAGE_UP)] {
                for scroll in [None, Some(0), Some(700)] {
                    set(rig, 0);
                    rig.state.editor.buffer().unwrap().unselect();
                    set(rig, at);
                    let (mut seen, mut others) = (0, 0);
                    for key in [[down; 7], [up; 7]].concat() {
                        press(rig, key, shift);
                        if let Some(offset) = scroll {
                            let top = rig.state.editor.scroll_row();
                            rig.state.editor.scroll(top, offset);
                            rig.pump();
                        }
                        match column(rig) {
                            Some(column) if column != at as usize => {
                                wrong.push((rtl, shift, key, scroll, column));
                                break;
                            }
                            Some(_) => seen += 1,
                            None => others += 1,
                        }
                    }
                    let broke = wrong.last().is_some_and(|w| w.3 == scroll);
                    assert!(broke || (seen > 1 && others > 1), "{seen}, {others}");
                }
            }
        }
        rig.state.editor.buffer().unwrap().unselect();
    }
    assert!(wrong.is_empty(), "not at the column: {wrong:x?}");
    not_scrolled(rig);
}

/// A letter goes where the cursor is, and the cursor stays next to it.
/// Backspace and Delete keep the file's order.
fn typing_and_deleting(rig: &mut Rig) {
    let text = |rig: &Rig| rig.state.editor.buffer().unwrap().text();
    let (left, _) = to_the_left_edge(rig);
    press(rig, u64::from(b'x'), 0);
    assert!(text(rig).starts_with("abc xשלום def"));
    let typed = cursor(rig);
    assert!(left < typed && typed < x(rig, WORD + 1 + 6), "after the x");
    press(rig, u64::from(b'y'), 0);
    assert!(text(rig).starts_with("abc xyשלום def"));
    assert!(cursor(rig) > typed, "after the y");

    // The same when it replaces the next letter.
    let (left, _) = to_the_left_edge(rig);
    press(rig, INSERT, 0);
    press(rig, u64::from(b'x'), 0);
    press(rig, INSERT, 0);
    assert!(text(rig).starts_with("abc xלום def"));
    let typed = cursor(rig);
    assert!(left < typed && typed < x(rig, WORD + 1 + 4), "after the x");

    to_the_left_edge(rig);
    assert_eq!(press(rig, BACKSPACE, 0), WORD - 1);
    assert!(text(rig).starts_with("abcשלום def"));
    to_the_left_edge(rig);
    assert_eq!(press(rig, DELETE, 0), WORD);
    assert!(text(rig).starts_with("abc לום def"));
    // From the word's right edge, Backspace takes the character before it.
    rig.load("side.txt", "שלום");
    set(rig, 4);
    press(rig, BACKSPACE, 0);
    assert_eq!(text(rig), "שום");
}

/// Backspace after a flag and a loose joiner (or U+FE0F) takes that one and
/// leaves the flag whole, and Left does not stop inside the flag.
fn a_joiner_after_a_flag(rig: &mut Rig) {
    const WALES: &str = "🏴\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}";
    for flag in ["🇧🇪", WALES] {
        for after in ["\u{200d}", "\u{fe0f}"] {
            for rest in ["", " b"] {
                rig.load("side.txt", &format!("{flag}{after}{rest}"));
                let n = flag.len() as i32;
                set(rig, n + 3);
                assert_eq!(presses(rig, XK_LEFT, 0, 2), [n, 0], "{flag}{after:?}{rest}");
                set(rig, n + 3);
                press(rig, BACKSPACE, 0);
                let text = rig.state.editor.buffer().unwrap().text();
                assert_eq!(text, format!("{flag}{rest}"), "{after:?}");
            }
        }
    }
}

/// In this line the Latin word stands between two Arabic ones: its end is at
/// its right edge, and the next word begins at its left one.
const ARABIC: &str = "هذا FerrisPad الإصدار";
const LATIN: i32 = 7;
const LATIN_END: i32 = 16;

/// Loads `ARABIC` and takes the cursor to the Latin word's end: after its last
/// letter, on the right. Returns that x, and the one of the word's left edge.
fn to_the_latin_end(rig: &mut Rig) -> (i32, i32) {
    rig.load("side.txt", ARABIC);
    set(rig, LATIN_END - 1);
    assert_eq!(press(rig, XK_RIGHT, 0), LATIN_END);
    let left = x(rig, LATIN);
    assert!(cursor(rig) > left + 60, "at the word's right edge");
    (cursor(rig), left)
}

/// Backspace keeps the cursor next to the letter before it, as typing does, so
/// a letter typed by mistake at a word's end is taken back where it was. So
/// does Tab, which FerrisPad types itself.
fn correcting_a_word(rig: &mut Rig) {
    let (right, left) = to_the_latin_end(rig);
    for _ in 0..2 {
        press(rig, u64::from(b'x'), 0);
        assert!(cursor(rig) > right, "after the x");
        assert_eq!(press(rig, BACKSPACE, 0), LATIN_END);
        assert_eq!(cursor(rig), right, "the x taken back");
    }
    for end in (LATIN + 3..LATIN_END).rev() {
        assert_eq!(press(rig, BACKSPACE, 0), end);
        assert!(
            cursor(rig) > x(rig, end - 1),
            "after the letter before {end}"
        );
        assert_eq!(x(rig, LATIN), left);
    }
    assert_eq!(press(rig, XK_LEFT, 0), LATIN + 2, "and Left goes on there");

    // The word's other edge: the space after the Arabic word goes, and the
    // cursor is next to that word's last letter, on the right.
    rig.load("side.txt", ARABIC);
    set(rig, LATIN);
    assert_eq!(press(rig, BACKSPACE, 0), LATIN - 1);
    assert!(cursor(rig) > x(rig, LATIN + 7), "right of the Latin word");
    // An Arabic word in a Latin line, the other way around.
    to_the_left_edge(rig);
    press(rig, XK_LEFT, 0);
    set(rig, AFTER);
    assert_eq!(press(rig, BACKSPACE, 0), AFTER - 2);
    assert!(cursor(rig) < x(rig, AFTER - 4), "left of the letter before");

    let state = &mut rig.state;
    install_editor_handler(
        &mut state.editor,
        state.settings.clone(),
        state.new_line_ending.clone(),
        state.sender,
    );
    for spaces in [false, true] {
        rig.state.settings.borrow_mut().use_spaces = spaces;
        let (right, _) = to_the_latin_end(rig);
        let end = press(rig, TAB, 0);
        assert!(end > LATIN_END);
        let text = rig.state.editor.buffer().unwrap().text();
        let indent = &text[LATIN_END as usize..end as usize];
        assert_eq!(indent.trim_matches([' ', '\t']), "");
        // What it typed stands between two words that read the other way:
        // the cursor is at its end, as after typing it.
        let there = cursor(rig);
        rig.load("side.txt", &text);
        set(rig, end - 1);
        press(rig, if there < right { XK_LEFT } else { XK_RIGHT }, 0);
        assert_eq!(
            (rig.state.editor.insert_position(), cursor(rig)),
            (end, there)
        );
    }
}

/// Delete takes the character after the cursor and leaves the cursor where it
/// is on screen: next to the character it was next to, if that is still there.
fn deleting_keeps_the_place(rig: &mut Rig) {
    // At the end of the Latin word: the space after it goes.
    to_the_latin_end(rig);
    assert_eq!(press(rig, DELETE, 0), LATIN_END);
    assert!(cursor(rig) > x(rig, LATIN_END - 1), "after its last letter");
    // Before its last letter: the cursor stays after the one before.
    rig.load("side.txt", ARABIC);
    set(rig, LATIN_END - 1);
    assert_eq!(press(rig, DELETE, 0), LATIN_END - 1);
    assert!(cursor(rig) > x(rig, LATIN_END - 2));
    // At its start, on the left: before its next letter.
    rig.load("side.txt", ARABIC);
    set(rig, LATIN);
    let left = cursor(rig);
    assert_eq!(press(rig, DELETE, 0), LATIN);
    assert_eq!(cursor(rig), left);
    assert!(cursor(rig) < x(rig, LATIN + 1));
    // The same position, on the right: next to the space, where it was.
    rig.load("side.txt", ARABIC);
    set(rig, LATIN - 1);
    assert_eq!(press(rig, XK_LEFT, 0), LATIN);
    assert!(cursor(rig) > x(rig, LATIN_END - 1));
    assert_eq!(press(rig, DELETE, 0), LATIN);
    assert!(cursor(rig) > x(rig, LATIN_END - 2));

    // A Hebrew word in a Latin line: both sides of its start, and its last
    // letter.
    let (left, _) = to_the_left_edge(rig);
    assert_eq!(press(rig, DELETE, 0), WORD);
    assert_eq!(cursor(rig), left);
    rig.load("side.txt", LINE);
    set(rig, WORD);
    assert_eq!(press(rig, DELETE, 0), WORD);
    assert!(cursor(rig) > x(rig, WORD + 2), "right of the next letter");
    rig.load("side.txt", LINE);
    set(rig, AFTER - 2);
    assert_eq!(press(rig, DELETE, 0), AFTER - 2);
    assert_eq!(cursor(rig), left, "left of the letter before");
}

/// Undo and Redo leave the cursor next to the letter before it, as typing and
/// Backspace do.
fn undo_and_redo(rig: &mut Rig) {
    let (right, _) = to_the_latin_end(rig);
    let z = u64::from(b'z');
    let text = |rig: &Rig| rig.state.editor.buffer().unwrap().text();
    press(rig, u64::from(b's'), 0);
    let typed = cursor(rig);
    assert!(typed > right);
    assert_eq!(press(rig, z, CONTROL_MASK), LATIN_END);
    assert_eq!((text(rig).as_str(), cursor(rig)), (ARABIC, right), "undo");
    let redo = |rig: &mut Rig| press(rig, z, CONTROL_MASK | SHIFT_MASK);
    assert_eq!(redo(rig), LATIN_END + 1);
    assert_eq!(cursor(rig), typed, "redo");
    // Nothing more to redo: the cursor stays, also at the other side.
    set(rig, 0);
    set(rig, LATIN_END + 1);
    let before = cursor(rig);
    assert!(before < right, "next to the space");
    redo(rig);
    assert_eq!(cursor(rig), before);
}

/// A selection that is typed over, deleted or cut.
fn replacing_a_selection(rig: &mut Rig) {
    let text = |rig: &Rig| rig.state.editor.buffer().unwrap().text();
    let pad = LATIN_END - 3;
    // "Pad" from its end, and from its start.
    for (key, state) in [
        (u64::from(b'x'), 0),
        (BACKSPACE, 0),
        (DELETE, 0),
        (u64::from(b'x'), CONTROL_MASK),
    ] {
        for from_the_end in [true, false] {
            let (_, left) = to_the_latin_end(rig);
            if !from_the_end {
                set(rig, pad);
            }
            let arrow = if from_the_end { XK_LEFT } else { XK_RIGHT };
            presses(rig, arrow, SHIFT_MASK, 3);
            let typed = i32::from(key == u64::from(b'x') && state == 0);
            assert_eq!(press(rig, key, state), pad + typed);
            assert_eq!(text(rig).len(), ARABIC.len() - 3 + typed as usize);
            assert!(
                cursor(rig) > x(rig, pad + typed - 1),
                "key {key:#x}, {state}: after the last letter"
            );
            assert_eq!(x(rig, LATIN), left);
        }
    }
    // The space before the Hebrew word, from the word's right edge: with
    // Delete the cursor stays there, with Backspace it goes to the "c".
    for (key, at_the_word) in [(DELETE, true), (BACKSPACE, false)] {
        rig.load("side.txt", LINE);
        set(rig, WORD);
        rig.state.editor.buffer().unwrap().select(WORD - 1, WORD);
        assert_eq!(press(rig, key, 0), WORD - 1);
        assert_eq!(cursor(rig) > x(rig, WORD + 1), at_the_word);
        assert_eq!(cursor(rig) < x(rig, AFTER - 3), !at_the_word);
    }
    // The word's first letter, from its left: the cursor stays next to the
    // second one.
    rig.load("side.txt", LINE);
    set(rig, WORD + 2);
    rig.state.editor.buffer().unwrap().select(WORD, WORD + 2);
    assert_eq!(press(rig, DELETE, 0), WORD);
    assert!(cursor(rig) > x(rig, WORD + 2));
}

fn selections(rig: &mut Rig) {
    let selected = |rig: &Rig| {
        let range = rig.state.editor.buffer().unwrap().selection_position();
        range.filter(|(a, b)| a != b)
    };
    to_the_left_edge(rig);
    set(rig, 0);
    presses(rig, XK_RIGHT, SHIFT_MASK, 5);
    assert_eq!(selected(rig), Some((0, 10)), "abc and all but one letter");
    // Dropped with an arrow, which goes on from the cursor.
    assert_eq!(press(rig, XK_LEFT, 0), AFTER);
    assert_eq!(selected(rig), None);
    // By words, with Ctrl+Shift.
    set(rig, 0);
    assert_eq!(press(rig, XK_RIGHT, SHIFT_MASK | CONTROL_MASK), WORD);
    assert_eq!(selected(rig), Some((0, WORD)));
    // A selection that the keyboard did not make (a search's): Shift+Left
    // extends it to the left, where it ends in right-to-left text.
    let line = "שלום עולם אבג";
    rig.load("side.txt", line);
    let word = (
        line.find("עולם").unwrap() as i32,
        line.find(" אבג").unwrap() as i32,
    );
    for (key, want) in [
        (XK_LEFT, (word.0, word.1 + 1)),
        (XK_RIGHT, (word.0 - 1, word.1)),
    ] {
        set(rig, 0);
        press(rig, XK_LEFT, SHIFT_MASK);
        rig.state.editor.buffer().unwrap().select(word.0, word.1);
        press(rig, key, SHIFT_MASK);
        assert_eq!(selected(rig), Some(want));
    }
    // It goes on from the word's edge, not from the other place of its end.
    to_the_left_edge(rig);
    rig.state.editor.buffer().unwrap().select(WORD, AFTER);
    press(rig, XK_LEFT, SHIFT_MASK);
    assert_eq!(selected(rig), Some((WORD - 1, WORD)));
    rig.load("side.txt", "one two three");
    rig.state.editor.buffer().unwrap().select(4, 7);
    press(rig, XK_LEFT, SHIFT_MASK);
    assert_eq!(selected(rig), Some((3, 7)), "left to right, as before");
}

/// Shift+arrow on a selection that a program made goes on from the edge of the
/// selection, whatever side the cursor was at before.
fn an_edge_of_a_selection(rig: &mut Rig) {
    for left_before in [false, true] {
        for (key, want) in [(XK_LEFT, (WORD - 1, WORD)), (XK_RIGHT, (AFTER, AFTER + 1))] {
            to_the_left_edge(rig);
            if !left_before {
                set(rig, 0);
            }
            rig.state.editor.buffer().unwrap().select(WORD, AFTER);
            press(rig, key, SHIFT_MASK);
            assert_eq!(
                rig.state.editor.buffer().unwrap().selection_position(),
                Some(want),
                "{key:#x}, {left_before}"
            );
        }
    }
}

/// Marks go with their letter, and a lam-alef is one shape.
fn a_joined_letter_is_one_step(rig: &mut Rig) {
    rig.load("side.txt", "سلام");
    assert_eq!(presses(rig, XK_LEFT, 0, 3), [2, 6, 8]);
    assert_eq!(presses(rig, XK_RIGHT, 0, 3), [6, 2, 0]);
    rig.load("side.txt", "مُحَمَّد");
    assert_eq!(presses(rig, XK_LEFT, 0, 4), [4, 8, 14, 16]);
    assert_eq!(presses(rig, XK_RIGHT, 0, 4), [14, 8, 4, 0]);
}

/// Ctrl+arrow stops where a word begins, in the order of the screen.
fn words(rig: &mut Rig) {
    rig.load("side.txt", "one שלום עולם two");
    // 0 one, 4 the first Hebrew word (on the right), 13 the second, 22 two.
    assert_eq!(presses(rig, XK_RIGHT, CONTROL_MASK, 4), [13, 4, 22, 25]);
    assert_eq!(presses(rig, XK_LEFT, CONTROL_MASK, 4), [22, 4, 13, 0]);
    rig.load("side.txt", "שלום one, עולם");
    assert_eq!(presses(rig, XK_LEFT, CONTROL_MASK, 3), [9, 14, 22]);
    assert_eq!(presses(rig, XK_RIGHT, CONTROL_MASK, 3), [14, 9, 0]);
}

/// The word under the pointer, whichever of its letters is clicked.
fn a_double_click(rig: &mut Rig) {
    let line = "abc مرحبا بالعالم, def שלום";
    rig.load("side.txt", &format!("{line}\n"));
    let window = rig.state.window.raw_handle() as u64;
    for word in ["abc", "مرحبا", "بالعالم", "def", "שלום"] {
        let from = line.find(word).unwrap() as i32;
        let to = from + word.len() as i32;
        let y = rig.state.editor.position_to_xy(from).1 + 5;
        let letters: Vec<i32> = word.char_indices().map(|(i, _)| from + i as i32).collect();
        // The places before and after each letter: the last one by a step.
        set(rig, line.len() as i32 + 1);
        let mut xs: Vec<i32> = letters.iter().map(|&at| x(rig, at)).collect();
        set(rig, letters[letters.len() - 1]);
        let rtl = xs[1] < xs[0];
        press(rig, if rtl { XK_LEFT } else { XK_RIGHT }, 0);
        xs.push(cursor(rig));
        for (at, edges) in letters.iter().zip(xs.windows(2)) {
            let (a, b) = (edges[0], edges[1]);
            for click in [a + (b - a) / 4, b - (b - a) / 4] {
                x11::click(window, 600, y + 200, 0);
                x11::click(window, click, y, 0);
                x11::click(window, click, y, 0);
                rig.wait();
                let selected = rig.state.editor.buffer().unwrap().selection_position();
                assert_eq!(
                    selected,
                    Some((from, to)),
                    "{word}, letter {at}, at {click}"
                );
            }
        }
    }
    // The cursor is at the word's end, on its left: an arrow goes on there.
    let word = line.find("بالعالم").unwrap() as i32;
    let y = rig.state.editor.position_to_xy(word).1 + 5;
    let at = x(rig, word) - 3;
    x11::click(window, 600, y + 200, 0);
    x11::click(window, at, y, 0);
    x11::click(window, at, y, 0);
    rig.wait();
    let end = word + "بالعالم".len() as i32;
    assert_eq!(rig.state.editor.insert_position(), end);
    assert!(cursor(rig) < x(rig, end - 2), "left of its last letter");
    x11::click(window, 600, 400, 0);
    rig.wait();
}

/// In a line with no right-to-left letter a double click is FLTK's own: it takes
/// the word at the nearest place, so the right half of a tab gives the word
/// after it. An emoji with U+FE0F is no right-to-left letter.
fn a_double_click_in_latin_text(rig: &mut Rig) {
    let window = rig.state.window.raw_handle() as u64;
    for emoji in [
        "",
        "⚠\u{fe0f}",
        "❤\u{fe0f}",
        "✈\u{fe0f}",
        "9\u{fe0f}\u{20e3}",
        "👩\u{200d}🚀",
    ] {
        rig.load("side.txt", &format!("abc\tword {emoji}\n"));
        let y = rig.state.editor.position_to_xy(4).1 + 5;
        let click = x(rig, 4) - 3;
        assert!(click > (x(rig, 3) + x(rig, 4)) / 2, "the tab's right half");
        x11::click(window, 600, y + 200, 0);
        x11::click(window, click, y, 0);
        x11::click(window, click, y, 0);
        rig.wait();
        let selected = rig.state.editor.buffer().unwrap().selection_position();
        assert_eq!(selected, Some((4, 8)), "with {emoji:?}");
    }
    x11::click(window, 600, 400, 0);
    rig.wait();
}

/// The end of a line that reads right to left is on its left: Left goes on to
/// the next line, also over a line with no letters. In a left-to-right line
/// Left goes back, as before.
fn from_line_to_line(rig: &mut Rig) {
    let text = "של\n\n12\nאב\nab";
    rig.load("side.txt", text);
    // של is 0..4, the empty line 5, "12" 6..8, אב 9..13, ab 14..16.
    let there = presses(rig, XK_LEFT, 0, 10);
    assert_eq!(there, [2, 4, 5, 8, 7, 6, 9, 11, 13, 14]);
    set(rig, 13);
    let back = presses(rig, XK_RIGHT, 0, 10);
    assert_eq!(back, [11, 9, 6, 7, 8, 5, 4, 2, 0, 0]);
    // The neighbor reads the other way: from its start Left goes back.
    set(rig, 14);
    assert_eq!(presses(rig, XK_LEFT, 0, 2), [13, 14]);
    assert_eq!(presses(rig, XK_RIGHT, 0, 3), [15, 16, 16]);
    // By words.
    set(rig, 0);
    assert_eq!(presses(rig, XK_LEFT, CONTROL_MASK, 3), [6, 9, 14]);
    assert_eq!(press(rig, XK_LEFT, CONTROL_MASK), 13);
    // Empty lines at the ends of the text hold nothing up.
    rig.load("side.txt", "\nשל\n");
    assert_eq!(presses(rig, XK_LEFT, 0, 5), [1, 3, 5, 6, 6]);
    assert_eq!(presses(rig, XK_RIGHT, 0, 5), [5, 3, 1, 0, 0]);
    // From a line with no letter below a left-to-right one, into a line that
    // reads the other way: at its start, which is on the right.
    rig.load("side.txt", "ab\n\nשל");
    set(rig, 3);
    assert_eq!(press(rig, XK_RIGHT, 0), 4);
    assert_eq!(press(rig, XK_LEFT, 0), 6);
    // And between left-to-right lines everything is as before.
    rig.load("side.txt", "a\n\nb\n\nשל");
    set(rig, 5);
    assert_eq!(presses(rig, XK_LEFT, 0, 5), [4, 3, 2, 1, 0]);
}

/// A CR LF is one line end, and no place of its own.
fn carriage_returns(rig: &mut Rig) {
    rig.load("side.txt", "של\r\nאב\r\n");
    assert_eq!(presses(rig, XK_LEFT, 0, 7), [2, 4, 6, 8, 10, 12, 12]);
    assert_eq!(presses(rig, XK_RIGHT, 0, 6), [10, 8, 6, 4, 2, 0]);
}

/// A joiner (U+200D) next to a line end does not tie the line end to it: the
/// line ends there, and the arrows go on. "ه" with a joiner is how Persian
/// writes the abbreviation for a Hijri year.
fn a_joiner_at_a_line_end(rig: &mut Rig) {
    for text in [
        "سال ۱۴۰۲ ه\u{200d}\nسلام دنیا\nسلام",
        "سال ۱۴۰۲ ه\u{200d}\r\nسلام دنیا\r\nسلام",
        "سلام\n\u{200d}ه سلام\nسلام",
        "سلام\n\u{200d}\nسلام\n",
        "אב\u{200d}",
        "ab\u{200d}\ncd\n\u{200d}ef\n",
        "ab\u{200d}\n",
        "ab \u{200d}\ncd",
        "ab\n\u{fe0f}\ncd",
    ] {
        let (start, end) = (0, text.len() as i32);
        let lines = text.matches('\n').count();
        let (on, back) = if text.starts_with("ab") {
            (XK_RIGHT, XK_LEFT)
        } else {
            (XK_LEFT, XK_RIGHT)
        };
        for wrap in [WrapMode::None, WrapMode::AtBounds] {
            rig.load("side.txt", text);
            rig.state.editor.wrap_mode(wrap, 0);
            rig.pump();
            let row = |rig: &Rig, at: usize| rig.state.editor.position_to_xy(at as i32).1;
            let mut rows: Vec<(usize, i32)> = Vec::new();
            for (at, _) in text.char_indices().chain([(text.len(), ' ')]) {
                rows.push((text[..at].matches('\n').count(), row(rig, at)));
            }
            rows.dedup();
            assert_eq!(rows.len(), lines + 1, "one row for each line: {rows:?}");
            for (key, from, to) in [(on, start, end), (back, end, start)] {
                for state in [0, CONTROL_MASK] {
                    set(rig, from);
                    let mut stops = vec![from];
                    while stops.last() != Some(&to) && stops.len() <= text.len() {
                        stops.push(press(rig, key, state));
                    }
                    let what = format!("{text:?}, {key:#x}, {state}: {stops:?}");
                    assert_eq!(stops.last(), Some(&to), "{what}");
                    assert!(state != 0 || stops.len() > lines, "{what}");
                }
            }
        }
        rig.state.editor.wrap_mode(WrapMode::None, 0);
    }
    // The joiner that ends a line goes with the letter before it, both ways.
    rig.load("side.txt", "ab\u{200d}\nc");
    assert_eq!(presses(rig, XK_RIGHT, 0, 4), [1, 5, 6, 7]);
    assert_eq!(presses(rig, XK_LEFT, 0, 4), [6, 5, 1, 0]);
    // Inside a line a joiner ties what it did: one step, one Backspace.
    let line = "a👩\u{200d}🚀b👍🏽🇧🇪9\u{fe0f}\u{20e3}";
    rig.load("side.txt", line);
    let stops = [0, 1, 12, 13, 21, 29, 36];
    assert_eq!(presses(rig, XK_RIGHT, 0, 6), stops[1..]);
    for (i, &at) in stops[..6].iter().enumerate().rev() {
        assert_eq!(press(rig, XK_LEFT, 0), at);
        set(rig, stops[i + 1]);
        assert_eq!(press(rig, BACKSPACE, 0), at);
    }
}

/// Ctrl+arrow over many lines that have no letter (`tests/draw_timing_keys.rs`
/// measures how long it takes).
fn many_lines_with_no_letter(rig: &mut Rig) {
    for filler in ["", "- 1 -", "----------"] {
        let block = format!("{filler}\n").repeat(1000);
        for (last, turns) in [("אב", false), ("ab", true)] {
            rig.load("side.txt", &format!("של\n{block}{last}"));
            let start = 5 + block.len() as i32;
            if filler == "- 1 -" {
                assert_eq!(press(rig, XK_LEFT, CONTROL_MASK), if turns { 5 } else { 7 });
                continue;
            }
            let there = press(rig, XK_LEFT, CONTROL_MASK);
            assert_eq!(there, if turns { 5 } else { start }, "{filler:?}, {last}");
            assert_eq!(
                press(rig, XK_RIGHT, CONTROL_MASK),
                if turns { start } else { 0 }
            );
        }
    }
}

/// In a wrapped line Left goes from a row's left end to the right end of the
/// next one; also where a word longer than the row is cut.
fn wrapped_rows(rig: &mut Rig) {
    for text in ["שלום עולם ".repeat(28), "אבגדהוזחטי".repeat(28)] {
        rig.load("side.txt", text.trim_end());
        rig.state.editor.wrap_mode(WrapMode::AtBounds, 0);
        rig.pump();
        let end = text.trim_end().len() as i32;
        let place = |rig: &Rig| {
            let pos = rig.state.editor.insert_position();
            (rig.state.editor.position_to_xy(pos), pos)
        };
        let mut rows = 1;
        for (key, last) in [(XK_LEFT, end), (XK_RIGHT, 0)] {
            let mut before = place(rig);
            while before.1 != last {
                press(rig, key, 0);
                let after = place(rig);
                let step = (after.1 - before.1).abs();
                assert!((1..=2).contains(&step), "{before:?} to {after:?}");
                let ((x, y), (to, row)) = (before.0, after.0);
                let (left, down) = (to < x, row > y);
                if row == y {
                    assert_eq!(left, key == XK_LEFT, "{before:?} to {after:?}");
                } else {
                    // Left goes down a row, and in at its right end.
                    rows += 1;
                    assert_eq!((left, down), (key == XK_RIGHT, key == XK_LEFT));
                }
                before = after;
            }
        }
        assert!(rows >= 5, "{rows}");
        rig.state.editor.wrap_mode(WrapMode::None, 0);
    }
    // A row that ends inside a word whose end is not at the row's edge: the
    // position of that end shows in the next row, and Left stays in this one.
    rig.load("side.txt", &format!("abc{}", "אבגדהוזחטי".repeat(28)));
    rig.state.editor.wrap_mode(WrapMode::AtBounds, 0);
    rig.pump();
    set(rig, 3);
    let (mut at, row) = rig.state.editor.position_to_xy(3);
    let mut steps = 0;
    while press(rig, XK_LEFT, 0) != 0 {
        let (x, y) = rig
            .state
            .editor
            .position_to_xy(rig.state.editor.insert_position());
        assert!(y == row && x < at, "step {steps}: from {at} to {x}, {y}");
        at = x;
        steps += 1;
    }
    assert!(steps > 50, "{steps}");
    rig.state.editor.wrap_mode(WrapMode::None, 0);
}

/// A line over a limit of T0227 keeps FLTK's drawing and the file's order:
/// Left goes back, in it and out of it.
fn lines_fltk_draws(rig: &mut Rig) {
    let long = "שלום עולם ".repeat(1000);
    assert!(long.len() > 16_384);
    let patchwork = "ב a ".repeat(200);
    for line in [&long, &patchwork] {
        rig.load("side.txt", &format!("ab\n{line}\nab"));
        let start = 3;
        set(rig, start + 8);
        rig.pump();
        let letter = line[..8].chars().next_back().unwrap().len_utf8() as i32;
        assert_eq!(press(rig, XK_LEFT, 0), start + 8 - letter);
        assert_eq!(press(rig, XK_RIGHT, 0), start + 8);
    }
    // Over the limit of bytes a line reads left to right for the keys.
    rig.load("side.txt", &format!("ab\n{long}\nab"));
    let (start, end) = (3, 3 + long.len() as i32);
    set(rig, start);
    assert_eq!(press(rig, XK_LEFT, 0), start - 1);
    assert_eq!(press(rig, XK_RIGHT, 0), start);
    set(rig, end);
    assert_eq!(press(rig, XK_RIGHT, 0), end + 1);
    assert_eq!(press(rig, XK_LEFT, 0), end);
    set(rig, start);
    assert_eq!(press(rig, XK_RIGHT, CONTROL_MASK), start + 9);
    assert_eq!(press(rig, XK_LEFT, CONTROL_MASK), start);
}

/// A row that is cut inside a word and that FLTK draws (the line has a
/// character that looks right to left by its block, and is not): its end is the
/// next row's start, so Left goes to the place before it.
fn a_cut_row_fltk_draws(rig: &mut Rig) {
    let text = format!("\u{fb00}{}", "a".repeat(400));
    rig.load("side.txt", &text);
    rig.state.editor.wrap_mode(WrapMode::AtBounds, 0);
    rig.pump();
    let top = rig.state.editor.position_to_xy(0).1;
    let cut = (0..text.len() as i32)
        .filter(|&at| at != 1 && at != 2)
        .find(|&at| rig.state.editor.position_to_xy(at).1 > top)
        .expect("a second row");
    set(rig, cut + 1);
    assert_eq!(presses(rig, XK_LEFT, 0, 3), [cut, cut - 1, cut - 2]);
    assert_eq!(presses(rig, XK_RIGHT, 0, 3), [cut - 1, cut, cut + 1]);
    rig.state.editor.wrap_mode(WrapMode::None, 0);
}

/// The Mac's Cmd+Left and Cmd+Right: Home and End, and in a right-to-left
/// paragraph the line's left and right end. Only macOS binds the keys.
fn line_ends_with_cmd(rig: &mut Rig) {
    rig.load("side.txt", LINE);
    let end = LINE.len() as i32;
    for (rtl, key, want) in [
        (false, Key::Left, 0),
        (false, Key::Right, end),
        (true, Key::Left, end),
        (true, Key::Right, 0),
    ] {
        rig.set_rtl(rtl);
        set(rig, WORD);
        rig.state.editor.kf_meta_move(key);
        assert_eq!(rig.state.editor.insert_position(), want, "{rtl}, {key:?}");
    }
    rig.set_rtl(false);
}

/// The right pane of the split view is an editor too, with FLTK's own keys.
fn the_split_view(rig: &mut Rig) {
    let pane = |label: &str| SplitPane {
        content: format!("{LINE}\n"),
        label: label.to_string(),
        line_numbers: true,
        read_only: false,
        highlights: vec![],
    };
    let request = SplitViewRequest {
        title: "sides".to_string(),
        left: pane("left"),
        right: pane("right"),
        actions: vec![],
        display_mode: SplitDisplayMode::Panel,
    };
    let settings = rig.state.settings.borrow().clone();
    let Rig {
        state, split_panel, ..
    } = rig;
    state.widget.show_split_view(
        1,
        "test",
        &request,
        split_panel,
        &mut state.highlight,
        &mut state.view,
        &state.tab_manager,
        &settings,
    );
    // As FerrisPad's own handler gives the panel its height.
    let panel = &rig.split_panel;
    let mut parent = Flex::from_dyn_widget(&panel.container.parent().unwrap()).unwrap();
    parent.fixed(&panel.container, panel.current_height());
    parent.recalc();
    rig.pump();
    let container = Group::from_dyn_widget(&rig.split_panel.container).unwrap();
    // The last text widget of the panel, by its content and its place.
    let mut found: Vec<TextEditor> = Vec::new();
    let mut groups = vec![container];
    while let Some(group) = groups.pop() {
        for i in 0..group.children() {
            let child = group.child(i).unwrap();
            if let Some(editor) = TextEditor::from_dyn_widget(&child) {
                found.push(editor);
            } else if let Some(inner) = Group::from_dyn_widget(&child) {
                groups.push(inner);
            }
        }
    }
    let mut right = found
        .into_iter()
        .max_by_key(|editor| editor.x())
        .expect("the right pane");
    assert!(right.buffer().unwrap().text().starts_with(LINE));
    let _ = right.take_focus();
    right.set_insert_position(WORD - 1);
    let window = rig.state.window.raw_handle() as u64;
    let mut stops = Vec::new();
    for key in [XK_RIGHT, XK_RIGHT, XK_LEFT, XK_LEFT] {
        x11::key(window, key, 0);
        rig.wait();
        let pos = right.insert_position();
        stops.push((pos, right.position_to_xy(pos).0));
    }
    assert_eq!(
        stops.iter().map(|s| s.0).collect::<Vec<_>>(),
        [4, 10, 12, 3]
    );
    assert_eq!(stops[0].1, stops[2].1, "one place, from both sides");
    // Drawn, and clicked at the word's two edges.
    assert!(
        right.w() > 200 && right.h() > 60,
        "{}x{}",
        right.w(),
        right.h()
    );
    rig.pump();
    let (left_edge, y) = (stops[0].1, right.position_to_xy(0).1 + 5);
    let right_edge = right.position_to_xy(WORD).0;
    assert!(left_edge < right_edge);
    for (at, next) in [(left_edge, AFTER - 2), (right_edge, AFTER + 1)] {
        x11::click(window, right.x() + right.w() / 2, y + 40, 0);
        rig.wait();
        x11::click(window, at, y, 0);
        rig.wait();
        let pos = right.insert_position();
        assert_eq!(right.position_to_xy(pos).0, at);
        x11::key(window, XK_RIGHT, 0);
        rig.wait();
        assert_eq!(right.insert_position(), next);
    }
}
