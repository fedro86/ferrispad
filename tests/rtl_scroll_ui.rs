//! T0230: with word wrap off, a right-to-left paragraph wider than the window
//! is scrolled from its right edge: every way to scroll reaches its first and
//! its last letter, and the view follows the cursor. A left-to-right one
//! scrolls as FLTK does.
//!
//! Builds the real main window and `AppState` (as `main.rs` does) and sends
//! real X keys, wheel notches and drags. Needs a display, as
//! `tests/rtl_layout_ui.rs`, which has the red test; X11 only.
//! `tests/rtl_random_ui.rs` scrolls many random lines.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::time::Instant;

use ferris_pad::app::domain::zoom::ZoomStep;
use ferris_pad::app::services::bidi::set_paragraph_rtl;
use fltk::draw;
use fltk::enums::ColorDepth;
use fltk::group::Group;
use fltk::prelude::*;
use fltk::text::{PositionType, WrapMode};
use fltk::valuator::Scrollbar;
use support::draw_timing::{Rig, rig};
use support::ui_layout::display_available;
use support::x11;

const TEXT: &str = include_str!("../docs/pr/scenarios/fixtures/rtl-wrap.txt");
/// Repeated 130 times or more, it changes direction too often to be laid out
/// (`BIDI_MAX_RUNS` in the fork): FLTK draws the line.
const PATCHWORK: &str = "بa ";
const HOME: u64 = 0xff50;
const LEFT: u64 = 0xff51;
const RIGHT: u64 = 0xff53;
const END: u64 = 0xff57;
const UP: u64 = 0xff52;
const DOWN: u64 = 0xff54;

#[test]
fn right_to_left_paragraphs_scroll_from_their_right_edge() {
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
    let _ = rig.state.editor.take_focus();
    rig.state.editor.wrap_mode(WrapMode::None, 0);
    the_keyboard(&mut rig);
    typing(&mut rig);
    a_word_wider_than_the_window(&mut rig);
    arabic_typed_in_a_latin_line(&mut rig);
    the_scrollbar(&mut rig);
    the_wheel(&mut rig);
    a_selection_dragged_out_of_the_window(&mut rig);
    the_window_is_resized(&mut rig);
    the_wrap_is_switched(&mut rig);
    zoom_and_line_numbers(&mut rig);
    the_longest_line_changes(&mut rig);
    lines_fltk_draws(&mut rig);
    outside_a_line_fltk_draws(&mut rig);
    a_click_in_a_line_fltk_draws(&mut rig);
    tabs_in_a_line_fltk_draws(&mut rig);
    a_click_among_signs_and_emoji(&mut rig);
    a_click_in_a_long_run(&mut rig);
    a_click_beside_a_very_long_character(&mut rig);
    nothing_old_stays_on_screen(&mut rig);
    left_to_right_paragraphs(&mut rig);
}

/// Where the long line of `TEXT` ends.
fn end() -> usize {
    TEXT.find('\n').unwrap()
}

fn x(rig: &Rig, pos: usize) -> i32 {
    rig.state.editor.position_to_xy(pos as i32).0
}

/// The horizontal scrollbar: child 0 of a text display (`ui::scrollbar`).
fn bar(rig: &Rig) -> Scrollbar {
    let group = Group::from_dyn_widget(&rig.state.editor).unwrap();
    Scrollbar::from_dyn_widget(&group.child(0).unwrap()).unwrap()
}

/// The left and the right edge of the text area: FLTK's scrollbar is as wide,
/// and 3 pixels more on each side.
fn area(rig: &Rig) -> (i32, i32) {
    let bar = bar(rig);
    (bar.x() + 3, bar.x() + bar.w() - 3)
}

/// How far the view is from the right end of the scrollbar.
fn scrolled(rig: &Rig) -> i32 {
    let bar = bar(rig);
    (bar.maximum() - bar.value()) as i32
}

fn range(rig: &Rig) -> i32 {
    bar(rig).maximum() as i32
}

fn window(rig: &Rig) -> u64 {
    rig.state.window.raw_handle() as u64
}

fn press(rig: &mut Rig, key: u64, times: usize) {
    for _ in 0..times {
        x11::key(window(rig), key, 0);
    }
    // Less than `Rig::pump`, for the many presses of a key held.
    for _ in 0..5 {
        fltk::app::wait_for(0.01).unwrap();
    }
}

/// Shows `text` from its start, with the cursor there, laid out right to left
/// (`rtl`) or each line in its own direction.
fn load(rig: &mut Rig, text: &str, rtl: bool) {
    rig.load("rtl.txt", text);
    set_paragraph_rtl(&mut rig.state.editor, rtl);
    rig.pump();
    rig.state.editor.scroll(1, 0);
    rig.pump();
}

fn open(rig: &mut Rig) {
    load(rig, TEXT, true);
}

/// The start of the lines is at the right edge, with the scrollbar at its
/// right end.
#[track_caller]
fn at_the_start(rig: &Rig) {
    assert!(range(rig) > 300, "wider than the window: {}", range(rig));
    assert_eq!(scrolled(rig), 0);
    assert_eq!(x(rig, 0), area(rig).1, "the first letter's right edge");
    assert_eq!(x(rig, end() + 1), area(rig).1, "the next line's");
}

/// The end of the long line is at the left edge, with the scrollbar at its
/// left end.
#[track_caller]
fn at_the_end(rig: &Rig) {
    assert_eq!(bar(rig).value(), 0.0);
    let (left, at) = (area(rig).0, x(rig, end()));
    assert!((left..=left + 1).contains(&at), "{at}, not {left}");
}

#[track_caller]
fn cursor_in_view(rig: &Rig) {
    let (left, right) = area(rig);
    let pos = rig.state.editor.insert_position();
    let at = x(rig, pos as usize);
    assert!((left..=right).contains(&at), "{pos} at {at}");
}

/// End, Home, and an arrow held from one end of the line to the other.
fn the_keyboard(rig: &mut Rig) {
    open(rig);
    at_the_start(rig);
    press(rig, END, 1);
    assert_eq!(rig.state.editor.insert_position(), end() as i32);
    at_the_end(rig);
    press(rig, HOME, 1);
    at_the_start(rig);
    for (key, target) in [(LEFT, end()), (RIGHT, 0)] {
        for _ in 0..TEXT.len() / 8 {
            press(rig, key, 8);
            cursor_in_view(rig);
            // Not past the line's end, which would be the next line's start.
            let left = (rig.state.editor.insert_position() - target as i32).unsigned_abs();
            if left <= 32 {
                break;
            }
        }
        while rig.state.editor.insert_position() != target as i32 {
            press(rig, key, 1);
            cursor_in_view(rig);
        }
    }
    at_the_start(rig);
}

/// Letters typed at the end of the line, past the left edge. Latin ones go on
/// to the left of the cursor's place, and are seen all the same.
fn typing(rig: &mut Rig) {
    open(rig);
    press(rig, END, 1);
    let before = range(rig);
    for _ in 0..5 {
        press(rig, u64::from(b'x'), 4);
        cursor_in_view(rig);
        let (word, left) = (x(rig, end()), area(rig).0);
        assert!(word >= left, "the word typed begins at {word}, not in view");
    }
    let text = rig.state.editor.buffer().unwrap().text();
    assert_eq!(&text[end()..end() + 21], "xxxxxxxxxxxxxxxxxxxx\n");
    assert!(range(rig) > before + 100, "the line is longer");
}

/// It cannot be shown whole: the view shows the cursor, at its right end.
fn a_word_wider_than_the_window(rig: &mut Rig) {
    let line = format!("مرحبا {}", "x".repeat(300));
    load(rig, &format!("{line}\nx\n"), true);
    let (left, right) = area(rig);
    let word = line.find('x').unwrap();
    assert!(x(rig, line.len()) - x(rig, word) > right - left);
    for offset in [0, range(rig)] {
        rig.state.editor.set_insert_position(0);
        rig.state.editor.scroll(1, offset);
        rig.pump();
        press(rig, END, 1);
        cursor_in_view(rig);
    }
}

/// In the default mode it is the other way round: an Arabic word at the end of
/// a long Latin line grows to the right, the cursor at its left end.
fn arabic_typed_in_a_latin_line(rig: &mut Rig) {
    let line = "word ".repeat(400);
    load(rig, &format!("{line}\nx\n"), false);
    press(rig, END, 1);
    let mut at = line.len() as i32;
    for letter in "كلمة كلمةكلمةكلمة".chars() {
        let mut buffer = rig.state.editor.buffer().unwrap();
        buffer.insert(at, &letter.to_string());
        at += letter.len_utf8() as i32;
        rig.state.editor.set_insert_position(at);
        rig.state.editor.show_insert_position();
        rig.pump();
        cursor_in_view(rig);
        let (start, right) = (x(rig, line.len()), area(rig).1);
        assert!(start <= right + 1, "{letter}: {start}, past {right}");
    }
}

/// The slider dragged to each end of the scrollbar.
fn the_scrollbar(rig: &mut Rig) {
    open(rig);
    let bar = bar(rig);
    let y = bar.y() + bar.h() / 2;
    let (left, right) = (bar.x() + 30, bar.x() + bar.w() - 30);
    let window = window(rig);
    x11::drag(window, (right, y), (left - 500, y));
    rig.pump();
    at_the_end(rig);
    x11::drop(window, (left - 500, y));
    rig.pump();
    at_the_end(rig);
    x11::drag(window, (left, y), (right + 500, y));
    rig.pump();
    x11::drop(window, (right + 500, y));
    rig.pump();
    at_the_start(rig);
}

/// Shift + wheel, and a touchpad: the view goes the way it does in a
/// left-to-right text, up and left to the left, down and right to the right.
fn the_wheel(rig: &mut Rig) {
    open(rig);
    let window = window(rig);
    let at = (area(rig).0 + 200, rig.state.editor.y() + 100);
    let shift = |up| move || x11::wheel(window, at.0, at.1, up, x11::SHIFT_MASK);
    let pad = |button| move || x11::button(window, at.0, at.1, button);
    let first = x(rig, 0);
    type Send<'a> = &'a dyn Fn();
    let ways: [(Send, Send); 2] = [(&shift(true), &shift(false)), (&pad(6), &pad(7))];
    for (left, right) in ways {
        right();
        rig.pump();
        at_the_start(rig); // already at the right end
        left();
        rig.pump();
        let step = scrolled(rig);
        assert!(step > 0, "to the left");
        assert_eq!(x(rig, 0), first + step, "the text moves right");
        right();
        rig.pump();
        at_the_start(rig);
        for _ in 0..range(rig) / step + 2 {
            left();
        }
        rig.pump();
        at_the_end(rig);
        for _ in 0..range(rig) / step + 2 {
            right();
        }
        rig.pump();
        at_the_start(rig);
    }
}

/// The mouse held left of the text while selecting: the view scrolls on by
/// itself, and back when it is held on the right.
fn a_selection_dragged_out_of_the_window(rig: &mut Rig) {
    open(rig);
    let window = window(rig);
    let (left, right) = area(rig);
    let y = rig.state.editor.position_to_xy(0).1 + 5;
    let hold = |rig: &mut Rig| {
        for _ in 0..5 {
            rig.pump();
        }
    };
    x11::drag(window, (right - 200, y), (left - 30, y));
    hold(rig);
    let there = scrolled(rig);
    assert!(there > 0, "to the left");
    let selection = |rig: &Rig| rig.state.editor.buffer().unwrap().selection_position();
    let (from, to) = selection(rig).expect("a selection");
    // A click on the first of the letters selected is where the drag began.
    assert!((x(rig, from as usize) - there - (right - 200)).abs() < 12);
    assert!(x(rig, to as usize) <= left + 40, "up to the left edge");
    x11::drop(window, (left - 30, y));
    rig.pump();
    // The other way, from the end of the line.
    press(rig, END, 1);
    at_the_end(rig);
    x11::drag(window, (left + 200, y), (rig.state.editor.w() + 40, y));
    hold(rig);
    assert!(scrolled(rig) < range(rig), "to the right");
    x11::drop(window, (rig.state.editor.w() + 40, y));
    rig.pump();
}

/// The part of the text at the right edge stays there, and both ends of the
/// line can still be reached.
fn the_window_is_resized(rig: &mut Rig) {
    open(rig);
    rig.state.editor.scroll(1, 200);
    rig.pump();
    let from_edge = |rig: &Rig| x(rig, 0) - area(rig).1;
    assert_eq!(from_edge(rig), 200);
    let (w, h) = (rig.state.window.w(), rig.state.window.h());
    for width in [w - 300, w - 150, w] {
        rig.state.window.set_size(width, h);
        rig.pump();
        assert_eq!((from_edge(rig), scrolled(rig)), (200, 200), "{width} wide");
    }
    for width in [w - 300, w] {
        press(rig, END, 1);
        at_the_end(rig);
        rig.state.window.set_size(width, h);
        rig.pump();
        let (left, right) = area(rig);
        assert!(x(rig, 0) >= right, "no gap on the right");
        assert!(x(rig, end()) <= left + 1, "nor on the left");
        press(rig, END, 1);
        at_the_end(rig);
        press(rig, HOME, 1);
        at_the_start(rig);
    }
}

/// Word wrap leaves nothing to scroll. Off again, the lines show their start.
fn the_wrap_is_switched(rig: &mut Rig) {
    open(rig);
    press(rig, END, 1);
    rig.state.editor.wrap_mode(WrapMode::AtBounds, 0);
    rig.pump();
    assert!(!bar(rig).visible());
    // The scrollbar is hidden, but its place is the text area's all the same.
    assert_eq!(x(rig, 0), area(rig).1);
    assert_eq!(x(rig, end() + 1), area(rig).1);
    rig.state.editor.wrap_mode(WrapMode::None, 0);
    rig.pump();
    at_the_start(rig);
}

/// Neither moves the text away from the right edge, or the ends of the line
/// out of reach.
fn zoom_and_line_numbers(rig: &mut Rig) {
    open(rig);
    let before = range(rig);
    let Rig {
        state, split_panel, ..
    } = rig;
    assert!(state.zoom(ZoomStep::In, split_panel));
    rig.pump();
    at_the_start(rig);
    assert!(range(rig) > before, "larger letters, a longer line");
    press(rig, END, 1);
    at_the_end(rig);
    let Rig {
        state, split_panel, ..
    } = rig;
    assert!(state.zoom(ZoomStep::Reset, split_panel));
    rig.pump();
    at_the_end(rig);
    rig.state.editor.scroll(1, 100);
    rig.pump();
    for _ in 0..2 {
        rig.state.view.toggle_line_numbers(&rig.state.tab_manager);
        rig.pump();
        assert_eq!(x(rig, 0), area(rig).1 + 100);
        assert_eq!(scrolled(rig), 100);
    }
}

/// The longest line gets longer, shorter, and goes, while its end is in view.
fn the_longest_line_changes(rig: &mut Rig) {
    open(rig);
    press(rig, END, 1);
    at_the_end(rig);
    let mut buffer = rig.state.editor.buffer().unwrap();
    let (far, first) = (scrolled(rig), x(rig, 0));
    // Longer, on the left: what is in view stays where it is.
    buffer.insert(end() as i32, " שלום שלום שלום");
    rig.pump();
    assert_eq!((scrolled(rig), x(rig, 0)), (far, first));
    assert!(range(rig) > far, "there is more to scroll to");
    // Shorter than it was: the view goes back, not past the line's end.
    let end_of = |rig: &Rig| {
        rig.state
            .editor
            .buffer()
            .unwrap()
            .text()
            .find('\n')
            .unwrap()
    };
    let mut cut = TEXT.match_indices(' ').filter(|(i, _)| i + 60 < end());
    let cut = cut.next_back().unwrap().0;
    buffer.remove(cut as i32, end_of(rig) as i32);
    rig.pump();
    assert_eq!(bar(rig).value(), 0.0);
    assert!(scrolled(rig) < far, "{} from {far}", scrolled(rig));
    assert!((area(rig).0..=area(rig).0 + 1).contains(&x(rig, cut)));
    // Gone: the short line is left, and it starts at the right edge.
    buffer.remove(0, end_of(rig) as i32 + 1);
    rig.pump();
    assert_eq!((scrolled(rig), range(rig)), (0, 0));
    assert_eq!(x(rig, 0), area(rig).1);
}

/// A line over the limits of T0227 is drawn by FLTK, from its left end. In a
/// right-to-left paragraph it scrolls with the others, and all of it can be
/// seen.
fn lines_fltk_draws(rig: &mut Rig) {
    let long = "مرحبا بالعالم ".repeat(700); // over 16384 bytes
    let patchwork = PATCHWORK.repeat(300);
    assert!(long.len() > 16_384);
    for line in [long.trim_end(), patchwork.trim_end()] {
        load(rig, &format!("{line}\n{TEXT}"), true);
        let (left, right) = area(rig);
        assert!(x(rig, 3) > x(rig, 0), "FLTK's own path");
        let near = |a: i32, b: i32| (a - b).abs() <= 1;
        assert!(near(x(rig, line.len()), right), "its right end");
        assert_eq!(x(rig, line.len() + 1), right, "the next line's start");
        let y = rig.state.editor.position_to_xy(0).1 + 2;
        let click = |rig: &Rig, x| rig.state.editor.xy_to_position(x, y, PositionType::Cursor);
        // Found in a few steps, not letter by letter from the line's other
        // end: that takes a minute in 32 KB, also in a release build.
        let began = Instant::now();
        let (last, found) = (line.len() as i32, click(rig, right));
        assert!((last - 12..=last).contains(&found), "to within a word");
        assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
        let far = range(rig);
        rig.state.editor.scroll(1, far);
        rig.pump();
        assert_eq!(bar(rig).value(), 0.0);
        assert_eq!(x(rig, 0), left, "its left end");
        assert_eq!(click(rig, left), 0);
        // The view follows the cursor in it, too.
        for (pos, value) in [(line.len(), far), (0, 0)] {
            rig.state.editor.set_insert_position(pos as i32);
            rig.state.editor.show_insert_position();
            rig.pump();
            assert!(near(bar(rig).value() as i32, value), "{pos}");
            cursor_in_view(rig);
        }
        // Up and Down keep the cursor's place on screen.
        rig.state.editor.scroll(1, 0);
        rig.pump();
        let below = line.len() + 1 + TEXT.find("باللغة").unwrap();
        rig.state.editor.set_insert_position(below as i32);
        rig.pump();
        let at = x(rig, below);
        press(rig, UP, 1);
        let up = rig.state.editor.insert_position() as usize;
        assert!(up < line.len(), "{up}");
        assert!((x(rig, up) - at).abs() < 12, "{} from {at}", x(rig, up));
        // Moved there again, or Down would go back to where Up came from.
        rig.state.editor.set_insert_position(0);
        rig.state.editor.set_insert_position(up as i32);
        press(rig, DOWN, 1);
        let down = rig.state.editor.insert_position() as usize;
        assert!((x(rig, down) - at).abs() < 12, "{} from {at}", x(rig, down));
    }
    // Wrapped, its rows are no wider than the window: they start at the left,
    // as before.
    load(rig, long.trim_end(), true);
    rig.state.editor.wrap_mode(WrapMode::AtBounds, 0);
    rig.pump();
    assert_eq!(x(rig, 0), area(rig).0);
    rig.state.editor.wrap_mode(WrapMode::None, 0);
    rig.pump();
}

/// A line that begins right of the text area's left edge, below a longer one.
/// A click in the empty space left of it, and Down from there, go to its first
/// byte: its nearest end.
fn outside_a_line_fltk_draws(rig: &mut Rig) {
    let long = "كلمة ".repeat(800);
    for unit in [PATCHWORK, "بa\t"] {
        let line = unit.repeat(150);
        let start = long.len() + 1;
        load(rig, &format!("{long}\n{line}\n"), true);
        let (left, right) = area(rig);
        // From one with its beginning in view to one with all of it out of view.
        let into_view = left - x(rig, start);
        assert!(into_view > 500 && x(rig, start + line.len()) <= right);
        for more in [100, 700, range(rig)] {
            rig.state.editor.scroll(1, into_view + more);
            rig.pump();
            let begins = x(rig, start);
            assert!(begins > left, "{begins}");
            let y = rig.state.editor.position_to_xy(start as i32).1 + 3;
            for at in [left, left + 400, begins - 1] {
                if at >= begins.min(right) {
                    continue;
                }
                let editor = &rig.state.editor;
                let found = editor.xy_to_position(at, y, PositionType::Cursor);
                assert_eq!(found - start as i32, 0, "{at}, left of {begins}");
                let above =
                    editor.xy_to_position(at, 3 + editor.position_to_xy(0).1, PositionType::Cursor);
                if x(rig, above as usize) >= begins {
                    continue;
                }
                rig.state.editor.set_insert_position(0);
                rig.state.editor.set_insert_position(above);
                press(rig, DOWN, 1);
                let down = rig.state.editor.insert_position();
                assert_eq!(down - start as i32, 0, "Down at {at}, left of {begins}");
                rig.state.editor.scroll(1, into_view + more);
                rig.pump();
            }
        }
    }
}

/// A click at a place of the cursor finds it, wherever the view is. (Every
/// fourth place: a click measures the line up to there many times.)
fn a_click_in_a_line_fltk_draws(rig: &mut Rig) {
    for unit in [PATCHWORK, "بa\t"] {
        let line = unit.repeat(200);
        load(rig, &line, true);
        let (left, right) = area(rig);
        for offset in [0, 333, 1111, range(rig)] {
            rig.state.editor.scroll(1, offset);
            rig.pump();
            let y = rig.state.editor.position_to_xy(0).1 + 3;
            let mut seen = 0;
            for (pos, _) in line.char_indices().step_by(4) {
                let at = x(rig, pos);
                if !(left..=right).contains(&at) {
                    continue;
                }
                seen += 1;
                let found = rig.state.editor.xy_to_position(at, y, PositionType::Cursor);
                let found_at = x(rig, found as usize);
                assert!(
                    (found_at - at).abs() <= 1,
                    "{pos} at {at}: {found}, {found_at}"
                );
            }
            assert!(seen > 10, "{seen}");
        }
    }
}

/// A tab goes to the next of the stops counted from the line's beginning,
/// wherever the view is.
fn tabs_in_a_line_fltk_draws(rig: &mut Rig) {
    let line = "بa\t".repeat(200);
    load(rig, &format!("{line}\n{}\n", "كلمة ".repeat(800)), true);
    let last = line.len() - 1;
    for offset in [0, 33, 77, 111] {
        rig.state.editor.scroll(1, offset);
        rig.pump();
        let y = rig.state.editor.position_to_xy(0).1 + 3;
        let (from, to) = (x(rig, last), x(rig, last + 1));
        assert!(to - from > 8, "{from}..{to}");
        let click = |x| rig.state.editor.xy_to_position(x, y, PositionType::Cursor) as usize;
        let half = (from + to) / 2;
        assert_eq!(
            (click(half - 2), click(half + 3)),
            (last, last + 1),
            "{offset}"
        );
    }
    // Up from the line below keeps the cursor's place on screen.
    let below = line.len() + 1;
    for offset in [0, 500, 777] {
        rig.state.editor.scroll(1, offset);
        rig.pump();
        let (left, _) = area(rig);
        let y = rig.state.editor.position_to_xy(below as i32).1 + 3;
        for at in [left + 300, left + 700] {
            let pos = rig.state.editor.xy_to_position(at, y, PositionType::Cursor);
            rig.state.editor.set_insert_position(0);
            rig.state.editor.set_insert_position(pos);
            let at = x(rig, pos as usize);
            press(rig, UP, 1);
            let up = rig.state.editor.insert_position() as usize;
            assert!(up < line.len());
            // No further than a tab is wide.
            assert!((x(rig, up) - at).abs() < 90, "{} from {at}", x(rig, up));
        }
    }
}

/// None of these has a character that surely begins a new one, the way a
/// letter does. Letter by letter from the line's other end, one click took
/// seconds, in a line FLTK draws (over 16384 bytes) and in one that is laid
/// out. A flag or a family is several characters, and stays whole.
fn a_click_among_signs_and_emoji(rig: &mut Rig) {
    for (unit, step) in [
        ("─", 3),
        ("ﺍﻟﻌﺮﺑﻴﺔ", 3),
        ("😀", 4),
        ("🇮🇹", 8),
        ("👨\u{200D}👩\u{200D}👧", 18),
    ] {
        for bytes in [16_000, 20_000] {
            load(rig, &unit.repeat(bytes / unit.len()), true);
            let (left, right) = area(rig);
            let y = rig.state.editor.position_to_xy(0).1 + 3;
            let middle = (left + right) / 2;
            // The first view and the last one: near one end of the line and
            // near the other.
            for offset in [0, range(rig)] {
                rig.state.editor.scroll(1, offset);
                rig.pump();
                let began = Instant::now();
                let editor = &rig.state.editor;
                let found = editor.xy_to_position(middle, y, PositionType::Cursor);
                let what = format!("{unit}, {bytes} bytes, scrolled by {offset}");
                let took = began.elapsed();
                assert!(took.as_secs_f32() < 2.0, "{what}: {took:?}");
                assert_eq!(found % step, 0, "{what}: {found} is inside a character");
                let at = x(rig, found as usize);
                assert!((at - middle).abs() < 40, "{what}: {at}");
            }
        }
    }
}

/// The place is found by halving the run, and where it is halved must not show:
/// - a click on the edge of two letters is always on the one whose left edge
///   it is, the first of the two;
/// - letters tied by U+200D are one, as for Left and Right.
fn a_click_in_a_long_run(rig: &mut Rig) {
    for unit in ["א", "ب\u{200D}م"] {
        let line = unit.repeat(150);
        load(rig, &line, true);
        let editor = &rig.state.editor;
        let y = editor.position_to_xy(0).1 + 3;
        draw::set_font(editor.text_font(), editor.text_size());
        let whole = draw::width(unit).fract() == 0.0 && draw::width(&line).fract() == 0.0;
        for pos in (0..line.len() - unit.len()).step_by(unit.len()) {
            let next = x(rig, pos + unit.len());
            let letter = editor.xy_to_position(next, y, PositionType::Character);
            // With other fonts an edge is not on a pixel.
            if whole {
                assert_eq!(letter as usize, pos, "{unit}: the letter at {next}");
            }
            let middle = (x(rig, pos) + next) / 2;
            for px in [next, next + 1, middle, middle + 1] {
                let cursor = editor.xy_to_position(px, y, PositionType::Cursor) as usize;
                assert_eq!(cursor % unit.len(), 0, "{unit}: {cursor} is inside one");
            }
        }
    }
}

/// Letters tied by U+200D are one character. When it is longer than half of
/// the line, no other character begins in the first half: the place is found by
/// halving all the same, in a line that is laid out and in one FLTK draws.
fn a_click_beside_a_very_long_character(rig: &mut Rig) {
    for half in [8_000, 10_000] {
        let tied = "ب\u{200D}".repeat(half / 5) + "ب";
        let plain = "ب".repeat(half / 2);
        // The long one first, at the line's end, and alone.
        for (line, long) in [
            (format!("{tied}{plain}"), 0..tied.len()),
            (
                format!("{plain}{tied}"),
                plain.len()..plain.len() + tied.len(),
            ),
            (tied.clone(), 0..tied.len()),
        ] {
            load(rig, &line, true);
            let (left, right) = area(rig);
            let y = rig.state.editor.position_to_xy(0).1 + 3;
            let middle = (left + right) / 2;
            for offset in [0, range(rig)] {
                rig.state.editor.scroll(1, offset);
                rig.pump();
                let editor = &rig.state.editor;
                let began = Instant::now();
                let found = editor.xy_to_position(middle, y, PositionType::Cursor) as usize;
                let took = began.elapsed();
                let what = format!("{} bytes, {long:?} is one, at {offset}", line.len());
                assert!(took.as_secs_f32() < 2.0, "{what}: {took:?}");
                if found == long.start || found == long.end {
                    continue;
                }
                assert!(!long.contains(&found), "{what}: {found} is inside it");
                let at = x(rig, found);
                assert!((at - middle).abs() < 40, "{what}: {at}");
            }
        }
    }
}

fn pixels(rig: &mut Rig) -> Vec<u8> {
    fltk::app::flush();
    rig.state.window.make_current();
    let image = draw::capture_window(&mut rig.state.window).expect("the window's pixels");
    image.convert(ColorDepth::Rgb8).unwrap().to_rgb_data()
}

/// A scroll draws the text again, not the whole window: the screen is then
/// the same as after drawing all of it. The lines FLTK draws are shorter here
/// than the longest one, so the view shows what is left of their start.
fn nothing_old_stays_on_screen(rig: &mut Rig) {
    let text = format!(
        "{}\n{TEXT}\n{}\n",
        PATCHWORK.repeat(150),
        "שלום ".repeat(120)
    );
    load(rig, &text, true);
    let far = range(rig);
    assert!(far > 1500);
    for offset in [far, far / 2, 37, far - 100, 0] {
        rig.state.editor.scroll(1, offset);
        rig.pump();
        let scrolled = pixels(rig);
        rig.state.window.redraw();
        rig.pump();
        assert!(scrolled == pixels(rig), "scrolled by {offset}");
    }
}

/// The default mode: the offset and the scrollbar count from the
/// left. A long Arabic line starts at its right end there, out of view until
/// the cursor or the scrollbar goes to it.
fn left_to_right_paragraphs(rig: &mut Rig) {
    load(rig, TEXT, false);
    let (left, right) = area(rig);
    assert_eq!(bar(rig).value(), 0.0);
    assert_eq!(x(rig, end()), left, "the line's end");
    assert!(x(rig, 0) > right, "its start is not in view");
    press(rig, HOME, 1);
    assert_eq!(scrolled(rig), 0, "the scrollbar's right end");
    assert!((right..=right + 1).contains(&x(rig, 0)));
    let latin = "word ".repeat(400);
    load(rig, &latin, false);
    rig.state.editor.scroll(1, 120);
    rig.pump();
    assert_eq!(bar(rig).value(), 120.0);
    assert_eq!(x(rig, 0), left - 120);
    press(rig, END, 1);
    assert_eq!(scrolled(rig), 0);
    assert_eq!(x(rig, latin.len()), right);
}
