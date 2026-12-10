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

use fltk::enums::{Align, Font, FrameType};
use fltk::frame::Frame;
use fltk::prelude::*;
use fltk::window::Window;
use support::ui_layout::{display_available, everything, label_overflows, layout_failures};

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

/// One label in a frame of `w` x `h` with `frame` and `align`, at `SIZE`.
fn one_label(text: &str, frame: FrameType, align: Align, w: i32, h: i32) -> Window {
    let win = Window::new(0, 0, 600, 400, "boundary");
    let mut f = Frame::new(10, 10, w, h, None);
    f.set_label(text);
    f.set_frame(frame);
    f.set_align(align);
    f.set_label_font(Font::Helvetica);
    f.set_label_size(SIZE);
    win.end();
    win
}

/// Whether the label of a one-label window is reported at +0 pt.
fn flagged(text: &str, frame: FrameType, align: Align, w: i32, h: i32) -> bool {
    let win = one_label(text, frame, align, w, h);
    !label_overflows(&win, "boundary", 0, everything).is_empty()
}

/// The exact boundaries of the height rule (T0162 review), at +0 pt, with
/// the expected ink worked out here from the font, not from the helper:
/// a centred label may spill the blank part of its line boxes,
/// `fl_height - size`, a top-aligned one half of it, and a framed widget
/// has its frame's `dh` less room.
fn boundaries() {
    let h = line_h(0);
    let blank = h - SIZE;
    assert!(blank >= 2, "the test font needs a blank band ({blank}px)");
    let centred_ink = 3 * h - blank;
    let top_ink = 3 * h - blank / 2;
    let wide = 300;

    // 1. Centred, no frame: fits at the ink height, overflows 1 px below.
    let centred = Align::Inside;
    assert!(
        !flagged(MULTI_LINE, FrameType::NoBox, centred, wide, centred_ink),
        "a centred 3-line label in {centred_ink}px (its ink) is reported"
    );
    assert!(
        flagged(MULTI_LINE, FrameType::NoBox, centred, wide, centred_ink - 1),
        "a centred 3-line label in {}px (1 px under its ink) is not reported",
        centred_ink - 1
    );

    // 2. Top-aligned: it spills on one side only, so half the slack.
    let top = Align::Inside | Align::Top;
    assert!(
        !flagged(MULTI_LINE, FrameType::NoBox, top, wide, top_ink),
        "a top-aligned 3-line label in {top_ink}px is reported"
    );
    assert!(
        flagged(MULTI_LINE, FrameType::NoBox, top, wide, top_ink - 1),
        "a top-aligned 3-line label in {}px is not reported",
        top_ink - 1
    );

    // 3. A frame with a border: the boundary moves by the frame's height.
    let dh = FrameType::DownBox.dh();
    assert!(dh > 0, "DownBox must have a border");
    assert!(
        !flagged(
            MULTI_LINE,
            FrameType::DownBox,
            centred,
            wide,
            centred_ink + dh
        ),
        "a framed label in {}px (ink + {dh}px of frame) is reported",
        centred_ink + dh
    );
    assert!(
        flagged(
            MULTI_LINE,
            FrameType::DownBox,
            centred,
            wide,
            centred_ink + dh - 1
        ),
        "a framed label in {}px is not reported: the frame is not subtracted",
        centred_ink + dh - 1
    );

    // 4. A left-aligned wrapped label wraps 6 px inside the widget: two
    //    words that would fit the widget on one line wrap onto two, which a
    //    one-line frame cannot hold.
    let two_words = "alpha bravo";
    let w = text_w(two_words, 0) + 3;
    let left_wrap = Align::Inside | Align::Left | Align::Wrap;
    assert!(
        flagged(two_words, FrameType::NoBox, left_wrap, w, h),
        "\"{two_words}\" in a {w}px frame wraps at {}px onto two lines, \
         but a one-line frame is not reported",
        w - 6
    );
    assert!(
        !flagged(two_words, FrameType::NoBox, left_wrap, w, h + SIZE),
        "\"{two_words}\" on two lines in a two-line frame is reported"
    );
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

    boundaries();
}
