//! T0229: what an arrow key, or a letter typed, costs in the main editor, from
//! the key press to the drawn window: in Latin text, in right-to-left text and
//! in long lines.
//! Measures, does not gate: `#[ignore]`, run by hand in release on a private
//! Xvfb, before and after a change to FLTK's text display. See
//! `support/draw_timing.rs` and `tests/draw_timing.rs`.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::time::Instant;

use fltk::prelude::*;
use fltk::text::WrapMode;
use support::draw_timing::{Rig, ltr_code, rig, rtl_fixture};
use support::ui_layout::display_available;
use support::x11::{self, CONTROL_MASK, XK_LEFT, XK_RIGHT};

const DOWN: u64 = 0xff54;

#[test]
#[ignore = "a measurement, not a gate (T0229)"]
fn draw_timing_keys() {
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
    let _ = rig.state.editor.take_focus();
    let line = |unit: &str, bytes: usize| format!("{}\n", unit.repeat(bytes / unit.len()));
    for (name, text) in [
        ("code", ltr_code(1_000)),
        ("code, CR LF", ltr_code(1_000).replace('\n', "\r\n")),
        ("right-to-left lines", rtl_fixture(100)),
        ("latin, 16 KB lines", line("word ", 16_000).repeat(5)),
        ("arabic, 16 KB lines", line("كلمة ", 16_000).repeat(5)),
        ("mixed, 16 KB lines", line("كلمة word ", 16_000).repeat(5)),
        ("mixed, 32 KB lines", line("كلمة word ", 32_000).repeat(5)),
        ("latin, 1 MB line", line("word ", 1_000_000)),
        ("mixed, 1 MB line", line("كلمة word ", 1_000_000)),
    ] {
        rig.load("keys.txt", &text);
        rig.state.editor.wrap_mode(WrapMode::AtBounds, 0);
        rig.pump();
        let window = rig.state.window.raw_handle() as u64;
        for (keys, key, state) in [
            ("Right", XK_RIGHT, 0),
            ("Left", XK_LEFT, 0),
            ("Ctrl+Right", XK_RIGHT, CONTROL_MASK),
            ("Ctrl+Left", XK_LEFT, CONTROL_MASK),
            ("Down", DOWN, 0),
            ("a letter", u64::from(b'x'), 0),
        ] {
            let half = boundary(&text, text.len() / 2);
            let start = text[..half].rfind('\n').map_or(0, |i| i + 1);
            let pos = boundary(&text, start + 40);
            rig.state.editor.set_insert_position(pos as i32);
            rig.state.editor.show_insert_position();
            rig.pump();
            let mut times: Vec<f64> = (0..15)
                .map(|_| {
                    let start = Instant::now();
                    x11::key(window, key, state);
                    rig.wait();
                    fltk::app::flush();
                    start.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            times.sort_by(f64::total_cmp);
            eprintln!(
                "TIMING {name}, {keys}: median {:.2} ms, slowest {:.2} ms",
                times[7], times[14]
            );
        }
    }
    over_lines_with_no_letter(&mut rig);
}

/// One Ctrl+Left from a right-to-left line over `n` lines with no letter to the
/// next one, and Ctrl+Right back.
fn over_lines_with_no_letter(rig: &mut Rig) {
    rig.state.editor.wrap_mode(WrapMode::None, 0);
    let window = rig.state.window.raw_handle() as u64;
    for (name, line) in [("blank lines", "\n"), ("lines of dashes", "----------\n")] {
        for n in [1_000, 5_000, 10_000, 100_000] {
            rig.load("keys.txt", &format!("של\n{}אב", line.repeat(n)));
            for (keys, key) in [("Ctrl+Left", XK_LEFT), ("Ctrl+Right", XK_RIGHT)] {
                let from = rig.state.editor.insert_position();
                let start = Instant::now();
                x11::key(window, key, CONTROL_MASK);
                rig.wait();
                let ms = start.elapsed().as_secs_f64() * 1000.0;
                let to = rig.state.editor.insert_position();
                eprintln!("TIMING {n} {name}, {keys}: {ms:.1} ms, from {from} to {to}");
            }
        }
    }
}

/// The last start of a character at or before byte `i`.
fn boundary(text: &str, i: usize) -> usize {
    (0..=i).rev().find(|&i| text.is_char_boundary(i)).unwrap()
}
