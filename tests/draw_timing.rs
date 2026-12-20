//! T0224: the main editor's drawing time, for text the right-to-left work
//! must leave as it is. Measures, does not gate: `#[ignore]`, run by hand
//! in release on a private Xvfb, on `master` (before) and on the
//! right-to-left code, branch `spike/T0224-rtl-code` (after); the numbers
//! are in the ticket. See `support/draw_timing.rs`.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use support::draw_timing::{ltr_cjk, ltr_code, report, rig, rtl_fixture};
use support::ui_layout::display_available;

#[test]
#[ignore = "a measurement, not a gate (T0224)"]
fn draw_timing() {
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
    let (pages, lines, rounds) = (200, 25, 7);

    rig.load("timing.rs", &ltr_code(12_000));
    report("ltr-code", pages, &rig.draw_pages(pages, lines, rounds));

    rig.load("timing.txt", &ltr_cjk(6_000));
    report("ltr-cjk", pages, &rig.draw_pages(pages, lines, rounds));

    rig.load("timing-rtl.txt", &rtl_fixture(750));
    report(
        "rtl-fixture-ltr-paragraph",
        pages,
        &rig.draw_pages(pages, lines, rounds),
    );
}
