//! T0246: what a zoom step and a word wrap switch cost on a big file, drawing
//! included, with the cursor in view at its start, middle and end. Measures,
//! does not gate: `#[ignore]`, run by hand in release on a private Xvfb; the
//! numbers are in the ticket.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::time::Instant;

use ferris_pad::app::domain::zoom::ZoomStep;
use fltk::prelude::*;
use support::draw_timing::{Rig, rig};
use support::ui_layout::display_available;

#[test]
#[ignore = "a measurement, not a gate (T0246)"]
fn draw_timing_zoom() {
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
    // 20 MB: 40,000 lines of about 500 bytes.
    let text: String = (0..40_000)
        .map(|n| format!("{n} {}\n", "some text ".repeat(50)))
        .collect();
    rig.load("big.txt", &text);
    for wrap in [true, false] {
        for (place, at) in [
            ("start", 0),
            ("middle", text.len() / 2),
            ("end", text.len()),
        ] {
            let mut times: [Vec<f64>; 3] = Default::default();
            for _ in 0..5 {
                rig.state.editor.set_insert_position(at as i32);
                show(&mut rig);
                let steps = [ZoomStep::In, ZoomStep::Out];
                for (step, times) in steps.into_iter().zip(&mut times) {
                    times.push(timed(&mut rig, |rig| {
                        rig.state.zoom(step, &mut rig.split_panel);
                    }));
                    show(&mut rig);
                }
                times[2].push(timed(&mut rig, |rig| rig.state.view.toggle_word_wrap()));
                rig.state.view.toggle_word_wrap();
            }
            let [zoom_in, zoom_out, switch] = times.map(|mut t| {
                t.sort_by(f64::total_cmp);
                format!("{:.0} ms (fastest {:.0})", t[t.len() / 2], t[0])
            });
            eprintln!(
                "TIMING 20 MB, word wrap {wrap}, cursor at the {place}: zoom in {zoom_in}, zoom out {zoom_out}, wrap switch {switch}"
            );
        }
        rig.state.view.toggle_word_wrap();
    }
}

/// The cursor in view, for the next step to start from.
fn show(rig: &mut Rig) {
    rig.state.editor.show_insert_position();
    rig.pump();
}

/// The milliseconds of `step` and the drawing after it.
fn timed(rig: &mut Rig, step: impl FnOnce(&mut Rig)) -> f64 {
    let start = Instant::now();
    step(rig);
    fltk::app::flush();
    rig.wait();
    start.elapsed().as_secs_f64() * 1000.0
}
