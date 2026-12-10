//! The dialog layout check (`layout_failures`, T0162) reports a label whose
//! lines run past its widget's height: a wrapped label that needs more
//! lines than the widget holds, and a `\n` label with one line too many.
//! Before T0162 it skipped wrapped labels and compared only the width, so
//! both passed, and only a screenshot showed the clipped line.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window. Without a display the test is skipped,
//! unless `FERRISPAD_REQUIRE_UI_TESTS=1` (the gates and CI).

mod support;

use fltk::enums::{Align, Font};
use fltk::frame::Frame;
use fltk::prelude::*;
use fltk::window::Window;
use support::ui_layout::{display_available, everything, layout_failures};

const WRAPPED: &str = "alpha bravo charlie";
const MULTI_LINE: &str = "one\ntwo\nthree";
const SIZE: i32 = 14;

/// Height of one line of the test font at `SIZE + bump_pt`.
fn line_h(bump_pt: i32) -> i32 {
    fltk::draw::set_font(Font::Helvetica, SIZE + bump_pt);
    fltk::draw::height()
}

/// Width of `text` on one line at `SIZE + bump_pt`.
fn text_w(text: &str, bump_pt: i32) -> i32 {
    fltk::draw::set_font(Font::Helvetica, SIZE + bump_pt);
    fltk::draw::measure(text, true).0
}

/// A window with a wrapped label and a three-line label, each in a frame
/// of `w` x `h` (no box, so the whole frame is the label's room).
fn window(wrapped: (i32, i32), multi: (i32, i32)) -> Window {
    let win = Window::new(0, 0, 600, 400, "label height");
    let mut a = Frame::new(10, 10, wrapped.0, wrapped.1, WRAPPED);
    a.set_align(Align::Inside | Align::Wrap | Align::Left);
    a.set_label_font(Font::Helvetica);
    a.set_label_size(SIZE);
    let mut b = Frame::new(10, 200, multi.0, multi.1, MULTI_LINE);
    b.set_align(Align::Inside | Align::Left);
    b.set_label_font(Font::Helvetica);
    b.set_label_size(SIZE);
    win.end();
    win
}

fn reported(failures: &[String], label: &str) -> bool {
    let name = format!("{label:?}");
    failures.iter().any(|f| f.contains(&name))
}

#[test]
fn layout_check_reports_labels_taller_than_their_widget() {
    if !display_available() {
        return;
    }
    // Wide enough for the longest word with room to spare at +2 pt, but
    // too narrow for two words: one word per line, three lines.
    let narrow = text_w("charlie", 2) + 2 * support::ui_layout::LABEL_PAD + 6;
    assert!(
        narrow < text_w("alpha bravo", 0),
        "the wrapped label must need three lines"
    );
    let two_lines = 2 * line_h(0);
    let short = window((narrow, two_lines), (300, two_lines));
    let failures = layout_failures(&short, "short", everything);
    assert!(
        reported(&failures, WRAPPED),
        "a wrapped label needing 3 lines in a {two_lines}px widget is not reported: {failures:#?}"
    );
    assert!(
        reported(&failures, MULTI_LINE),
        "a 3-line label in a {two_lines}px widget is not reported: {failures:#?}"
    );

    // The same labels with room for them, at +2 pt too: nothing reported.
    let tall = 3 * line_h(2) + 2 * support::ui_layout::LABEL_PAD;
    let roomy = window((narrow, tall), (300, tall));
    let failures = layout_failures(&roomy, "roomy", everything);
    assert!(
        failures.is_empty(),
        "labels that fit are reported: {failures:#?}"
    );
}
