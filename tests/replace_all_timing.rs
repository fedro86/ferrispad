//! What Replace All costs in a large file (T0249): the time until the text is
//! replaced, the most memory it needs on the way, and what it keeps for Undo.
//! In the real main window, as `tests/draw_timing.rs`.
//!
//! It measures, it does not gate. In release, on a private Xvfb:
//!
//! ```bash
//! FERRISPAD_GATES_CMD='nix develop -c cargo test --release --test \
//!   replace_all_timing -- --ignored --nocapture' scripts/gates.sh
//! ```

#![cfg(target_os = "linux")]

mod support;

use std::time::Instant;

use ferris_pad::ui::dialogs::find::{SearchOptions, replace_all};
use fltk::prelude::*;
use support::draw_timing::rig;
use support::ui_layout::display_available;

/// One of the sizes in /proc/self/status, in MB.
fn memory(name: &str) -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with(name)).unwrap();
    let kb: f64 = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    kb / 1024.0
}

/// `size` bytes of 50-byte lines, "cat" in one of `every` lines.
fn text(size: usize, every: usize) -> String {
    (0..size / 50)
        .map(|i| match i % every {
            0 => format!("{i:010} a cat, and some more text for this line.\n"),
            _ => format!("{i:010} no pet, and some more text for the line\n"),
        })
        .collect()
}

#[test]
#[ignore = "measures, does not gate"]
fn time_and_memory_of_replace_all() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: this binary has a single test function. Keeps AppState away
    // from the user's real folders.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if !display_available() {
        return;
    }
    let mut rig = rig();
    const MB: usize = 1_000_000;
    for (what, size, every, case_sensitive, use_regex) in [
        ("match case", MB, 1, true, false),
        ("no match case", MB, 20, false, false),
        ("match case", 60 * MB, 100_000, true, false),
        ("no match case", 60 * MB, 1_200_000, false, false),
        ("regex", 60 * MB, 1, true, true),
        ("regex, over the limit", 110 * MB, 1, true, true),
    ] {
        rig.load("pets.txt", &text(size, every));
        let mut buffer = rig.state.editor.buffer().unwrap();
        let before = memory("VmRSS");
        std::fs::write("/proc/self/clear_refs", "5").unwrap();
        let opts = SearchOptions {
            case_sensitive,
            use_regex,
        };
        let start = Instant::now();
        let done = replace_all(
            &mut buffer,
            &mut rig.state.editor,
            "cat",
            "bird",
            opts,
            Default::default(),
        );
        let time = start.elapsed().as_secs_f64();
        eprintln!(
            "TIMING {what}, {} MB: {done:?}, {time:.3} s, peak +{:.0} MB, kept +{:.0} MB",
            size / MB,
            memory("VmHWM") - before,
            memory("VmRSS") - before,
        );
    }
}
