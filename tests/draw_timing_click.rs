//! T0237: what finding the letter under the pointer costs in one long line
//! that FLTK draws, word wrap off, in processor time. Measures, does not gate:
//! `#[ignore]`, run by hand in release on a private Xvfb, before and after a
//! change to FLTK's text display. FERRISPAD_CLICK_MAX is the longest line, in
//! bytes: before T0237 the time grew with the square of the length.
//! FERRISPAD_CLICK_TEXT picks the texts whose name has it.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::ffi::c_long;

use fltk::prelude::*;
use fltk::text::{PositionType, WrapMode};
use support::draw_timing::rig;
use support::ui_layout::display_available;
use support::x11;

unsafe extern "C" {
    /// Processor time of this process, in microseconds.
    fn clock() -> c_long;
}

fn millis(run: impl FnOnce()) -> f64 {
    // SAFETY: takes nothing and only reads the process's clock.
    let start = unsafe { clock() };
    run();
    // SAFETY: as above.
    (unsafe { clock() } - start) as f64 / 1000.0
}

#[test]
#[ignore = "a measurement, not a gate (T0237)"]
fn draw_timing_click() {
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
    let max = std::env::var("FERRISPAD_CLICK_MAX").map_or(5_000_000, |n| n.parse().unwrap());
    let mut rig = rig();
    let _ = rig.state.editor.take_focus();
    let only = std::env::var("FERRISPAD_CLICK_TEXT").unwrap_or_default();
    let json = "{\"key\": 12345, \"word\": true}, ";
    // The first half of the line repeats the first text, the other the second.
    for (name, file, units) in [
        ("Latin", "a.txt", ["some words "; 2]),
        ("Arabic", "a.txt", ["كلمة سلام "; 2]),
        ("Chinese", "a.txt", ["日本語"; 2]),
        ("JSON", "a.json", [json; 2]),
        ("tabs", "a.txt", ["word\tand\t"; 2]),
        ("Hindi then JSON", "a.txt", ["नमस्ते दुनिया ", json]),
        ("Arabic then JSON", "a.txt", ["كلمة سلام ", json]),
        ("emoji then JSON", "a.txt", ["👨\u{200d}👩\u{200d}👧", json]),
        ("JSON then Hindi", "a.txt", [json, "नमस्ते दुनिया "]),
    ] {
        if !name.contains(&only) {
            continue;
        }
        for bytes in [80, 2_000, 16_000, 20_000, 200_000, 1_000_000, 5_000_000] {
            if bytes > max {
                continue;
            }
            let line = units.map(|u| u.repeat(bytes / 2 / u.len())).concat();
            rig.load(file, &format!("{line}\n{line}\n"));
            rig.state.editor.wrap_mode(WrapMode::None, 0);
            rig.pump();
            let far = (0..=line.len() * 3 / 4)
                .rev()
                .find(|&i| line.is_char_boundary(i))
                .unwrap() as i32;
            for (place, pos) in [("start", 0), ("3/4", far), ("end", line.len() as i32)] {
                rig.state.editor.set_insert_position(pos);
                rig.state.editor.show_insert_position();
                rig.pump();
                let y = rig.state.editor.position_to_xy(pos).1 + 3;
                let editor = rig.state.editor.clone();
                let find = millis(|| {
                    editor.xy_to_position(500, y, PositionType::Cursor);
                });
                let draw = millis(|| {
                    rig.state.editor.redraw();
                    fltk::app::flush();
                });
                let window = rig.state.window.raw_handle() as u64;
                let press = millis(|| {
                    x11::button(window, 500, y, 1);
                    rig.wait();
                });
                rig.pump();
                eprintln!(
                    "TIMING {name}, {bytes} bytes, {place}: find {find:.1} ms, press {press:.1} ms, draw {draw:.1} ms"
                );
            }
        }
    }
}
