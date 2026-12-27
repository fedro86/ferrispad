//! T0226: what the bidi layout costs in the main editor: a right-to-left
//! paragraph, and lines just under the byte limit above which FLTK's own path
//! draws a line (`BIDI_MAX_LINE` in our fork). Measures, does not gate:
//! `#[ignore]`, run by hand in release on a private Xvfb. See
//! `support/draw_timing.rs` and `tests/draw_timing.rs`.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::time::Instant;

use ferris_pad::app::services::bidi::set_paragraph_rtl;
use fltk::prelude::*;
use fltk::text::{PositionType, WrapMode};
use support::draw_timing::{Rig, ltr_code, report, rig, rtl_fixture};
use support::ui_layout::display_available;

#[test]
#[ignore = "a measurement, not a gate (T0226)"]
fn draw_timing_rtl() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if !display_available() {
        return;
    }
    let mut rig = rig();

    // One line, then the same with one byte range over the limit.
    for (name, unit) in [
        ("latin with one arabic word", "word "),
        ("arabic", "كلمة "),
        ("arabic and latin, word by word", "كلمة word "),
        ("a direction change at every letter", "aب"),
        ("arabic and latin, letter by letter", "a ب "),
    ] {
        for bytes in [1_000, 2_000, 4_000, 8_000] {
            long_line(&mut rig, name, unit, bytes);
        }
    }

    for bytes in [200, 1_000, 3_900] {
        page_of_long_lines(&mut rig, bytes);
    }

    let (pages, lines, rounds) = (200, 25, 3);
    set_paragraph_rtl(&mut rig.state.editor, true);
    rig.load("timing-rtl.txt", &rtl_fixture(750));
    let ms = rig.draw_pages(pages, lines, rounds);
    report("rtl-fixture-rtl-paragraph", pages, &ms);
    rig.load("timing.rs", &ltr_code(12_000));
    let ms = rig.draw_pages(pages, lines, rounds);
    report("ltr-code-rtl-paragraph", pages, &ms);
}

/// A page full of the worst kind of line, each `bytes` long: one draw.
fn page_of_long_lines(rig: &mut Rig, bytes: usize) {
    let line = format!("ك {}\n", "a ب ".repeat(bytes / 5));
    rig.load("page.txt", &line.repeat(60));
    let editor = &mut rig.state.editor;
    let draw = millis(|| {
        editor.redraw();
        fltk::app::flush();
    });
    eprintln!(
        "TIMING a page of such lines, {} bytes each: draw {draw:.0} ms",
        line.len()
    );
}

/// One line of about `bytes` bytes that holds an Arabic word: a draw, a cursor
/// position and a click, in its middle, without and with word wrap.
fn long_line(rig: &mut Rig, name: &str, unit: &str, bytes: usize) {
    let line = format!("كلمة {}", unit.repeat(bytes / unit.len()));
    rig.load("long.txt", &format!("{line}\nend\n"));
    for wrap in [WrapMode::None, WrapMode::AtBounds] {
        rig.state.editor.wrap_mode(wrap, 0);
        rig.pump();
        let editor = &mut rig.state.editor;
        let middle = (0..=line.len() / 2)
            .rev()
            .find(|i| line.is_char_boundary(*i))
            .unwrap() as i32;
        let draw = millis(|| {
            editor.redraw();
            fltk::app::flush();
        });
        let cursor = millis(|| {
            editor.position_to_xy(middle);
        });
        let (x, y) = (editor.x() + 500, editor.y() + 5);
        let click = millis(|| {
            editor.xy_to_position(x, y, PositionType::Cursor);
        });
        eprintln!(
            "TIMING {name}, {} bytes, wrap {}: draw {draw:.2} ms, cursor {cursor:.2} ms, click {click:.2} ms",
            line.len(),
            wrap == WrapMode::AtBounds
        );
    }
    rig.state.editor.wrap_mode(WrapMode::None, 0);
}

/// The fastest of up to 3 runs, and of no more than a second in all.
fn millis(mut run: impl FnMut()) -> f64 {
    let begin = Instant::now();
    let mut best = f64::INFINITY;
    for _ in 0..3 {
        let start = Instant::now();
        run();
        best = best.min(start.elapsed().as_secs_f64() * 1000.0);
        if begin.elapsed().as_secs() >= 1 {
            break;
        }
    }
    best
}
