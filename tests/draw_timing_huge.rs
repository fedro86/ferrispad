//! T0227: a 10 MB line with one Arabic word costs what it costs with the bidi
//! layout turned off, which is `master`'s drawing, and the same line in Latin
//! only is next to it. It is over the byte limit of the layout
//! (`BIDI_MAX_LINE` in our fork). Measures, does not gate: `#[ignore]`, run by
//! hand in release on a private Xvfb. It takes about ten minutes, nearly all
//! of it in FLTK's own measuring of the line.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use ferris_pad::app::services::bidi;
use fltk::prelude::*;
use fltk::text::{PositionType, WrapMode};
use fltk_sys::text::Fl_Text_Display_set_bidi_hook;
use support::draw_timing::{Rig, millis, rig};
use support::ui_layout::display_available;

#[test]
#[ignore = "a measurement, not a gate (T0227)"]
fn draw_timing_huge() {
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
    for (name, word) in [("latin only", "word"), ("one arabic word", "كلمة")] {
        let half = "some text ".repeat(500_000);
        rig.load("huge.txt", &format!("{half}{word} {half}\nend\n"));
        for wrap in [WrapMode::AtBounds, WrapMode::None] {
            let at = half.len() as i32;
            let editor = &mut rig.state.editor;
            editor.wrap_mode(wrap, 0);
            editor.set_insert_position(at);
            editor.show_insert_position();
            rig.pump();
            // In turns, so that other work on the machine hits both.
            for layout in [false, true, false, true] {
                if layout {
                    bidi::install();
                } else {
                    // SAFETY: NULL turns the layout off.
                    unsafe { Fl_Text_Display_set_bidi_hook(None) };
                }
                let times = in_the_word(&mut rig, at);
                eprintln!(
                    "TIMING 10 MB line, {name}, wrap {}, layout {layout}: {times}",
                    wrap == WrapMode::AtBounds
                );
            }
        }
    }
}

/// A draw, a cursor move, a click and a typed letter in the word at `at`, and
/// the memory they needed at most.
fn in_the_word(rig: &mut Rig, at: i32) -> String {
    let editor = &mut rig.state.editor;
    let mut buffer = editor.buffer().unwrap();
    // Forget the peak so far: "5" resets VmHWM (proc(5)).
    std::fs::write("/proc/self/clear_refs", "5").unwrap();
    let before = status_kb("VmRSS:");
    let draw = millis(|| {
        editor.redraw();
        fltk::app::flush();
    });
    let cursor = millis(|| {
        editor.position_to_xy(at + 2);
    });
    let (x, y) = editor.position_to_xy(at);
    let click = millis(|| {
        editor.xy_to_position(x + 5, y + 5, PositionType::Cursor);
    });
    let typing = millis(|| {
        buffer.insert(at + 2, "x");
        editor.redraw();
        fltk::app::flush();
        editor.position_to_xy(at + 3);
    });
    let peak = status_kb("VmHWM:") - before;
    format!(
        "draw {draw:.1} ms, cursor {cursor:.2} ms, click {click:.2} ms, typing {typing:.1} ms, peak +{peak} kB"
    )
}

/// A field of /proc/self/status, in kB.
fn status_kb(field: &str) -> i64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with(field)).unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}
