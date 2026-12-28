//! T0226, T0227: what the bidi layout costs in the main editor: a page of
//! right-to-left text, and long lines on both sides of the byte limit above
//! which FLTK's own path draws a line (`BIDI_MAX_LINE` in our fork). Measures, does not gate:
//! `#[ignore]`, run by hand in release on a private Xvfb. See
//! `support/draw_timing.rs` and `tests/draw_timing.rs`.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use ferris_pad::app::services::bidi::{self, set_paragraph_rtl};
use fltk::enums::Color;
use fltk::prelude::*;
use fltk::text::{PositionType, StyleTableEntry, TextBuffer, WrapMode};
use fltk_sys::text::Fl_Text_Display_set_bidi_hook;
use support::draw_timing::{Rig, ltr_code, millis, report, rig, rtl_fixture};
use support::ui_layout::display_available;

/// The worst line that is laid out: as many changes of direction as the limit
/// allows (BIDI_MAX_RUNS), and another style at every letter.
const UNDER_LIMIT: &str = "a letter of each up to the limit, each in another style";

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

    for (name, file, unit) in [
        ("a letter of each", "page.txt", "a ب "),
        (UNDER_LIMIT, "page.txt", "a ب "),
        ("word by word", "page.txt", "كلمة word "),
        (
            "source: json",
            "page.json",
            "{\"اسم\": \"محمد\", \"عمر\": 42}, ",
        ),
        ("source: python", "page.py", "\"مدينة\": 12, "),
        ("source: rust", "page.rs", "(\"محمد\", 42), "),
        (
            "prose, a latin word per sentence",
            "page.txt",
            "هذا نص عادي في محرر FerrisPad كما يكتبه الناس كل يوم. ",
        ),
    ] {
        for bytes in [200, 1_000, 1_500, 4_000, 16_000] {
            page(&mut rig, name, file, unit, bytes);
        }
    }

    // Lines on both sides of the limit.
    for (name, unit) in [
        ("latin only", "word "),
        ("latin with one arabic word", "word "),
        ("arabic", "كلمة "),
        ("arabic and latin, word by word", "كلمة word "),
        ("a letter of each", "a ب "),
    ] {
        for bytes in [1_000, 4_000, 8_000, 16_000, 32_000] {
            long_line(&mut rig, name, unit, bytes);
        }
    }

    let (pages, lines, rounds) = (200, 25, 3);
    set_paragraph_rtl(&mut rig.state.editor, true);
    // Above the limit such a line is measured to end at the right edge (T0230).
    for bytes in [4_000, 32_000] {
        long_line(&mut rig, "arabic, rtl paragraph", "كلمة ", bytes);
    }
    rig.load("timing-rtl.txt", &rtl_fixture(750));
    let ms = rig.draw_pages(pages, lines, rounds);
    report("rtl-fixture-rtl-paragraph", pages, &ms);
    rig.load("timing.rs", &ltr_code(12_000));
    let ms = rig.draw_pages(pages, lines, rounds);
    report("ltr-code-rtl-paragraph", pages, &ms);
}

/// Pages of different lines of about `bytes` bytes, with the layout turned off
/// and on, without and with word wrap: a page drawn for the first time, drawn
/// again, the next page after a scroll, and a letter typed in its first line.
fn page(rig: &mut Rig, name: &str, file: &str, unit: &str, bytes: usize) {
    let mut rest = unit.repeat(bytes / unit.len());
    if name == UNDER_LIMIT {
        // Two changes in each unit, and a few at the line's start.
        rest = unit.repeat((bytes / unit.len()).min((128 + bytes / 4) / 2 - 4));
        rest.push_str(&"word ".repeat((bytes - rest.len()) / 5));
    }
    let text: String = (0..100).map(|i| format!("ب{i} {rest}\n")).collect();
    rig.load(file, &text);
    if name == UNDER_LIMIT {
        let styles: String = (text.chars().zip("AB".chars().cycle()))
            .flat_map(|(c, style)| std::iter::repeat_n(style, c.len_utf8()))
            .collect();
        let mut buffer = TextBuffer::default();
        buffer.set_text(&styles);
        let entry = |color| StyleTableEntry {
            color,
            font: rig.state.editor.text_font(),
            size: rig.state.editor.text_size(),
        };
        let table = vec![entry(Color::Red), entry(Color::Blue)];
        rig.state.editor.set_highlight_data(buffer, table);
    }
    for wrap in [WrapMode::None, WrapMode::AtBounds] {
        rig.state.editor.wrap_mode(wrap, 0);
        rig.pump();
        for layout in [false, true] {
            // Also empties the cache.
            let reset = || {
                if layout {
                    bidi::install();
                } else {
                    // SAFETY: NULL turns the layout off.
                    unsafe { Fl_Text_Display_set_bidi_hook(None) };
                }
            };
            let editor = &mut rig.state.editor;
            let mut buffer = editor.buffer().unwrap();
            let first = millis(|| {
                reset();
                editor.redraw();
                fltk::app::flush();
            });
            let again = millis(|| {
                editor.redraw();
                fltk::app::flush();
            });
            let mut top = 1;
            let scroll = millis(|| {
                top += 30;
                editor.scroll(top, 0);
                fltk::app::flush();
            });
            editor.scroll(1, 0);
            fltk::app::flush();
            let typing = millis(|| {
                buffer.insert(2, "x");
                editor.redraw();
                fltk::app::flush();
            });
            eprintln!(
                "TIMING page of {name}, {bytes} bytes, wrap {}, layout {layout}: first {first:.1} ms, again {again:.1} ms, scroll {scroll:.1} ms, typing {typing:.1} ms",
                wrap == WrapMode::AtBounds
            );
        }
    }
    rig.state.editor.wrap_mode(WrapMode::None, 0);
}

/// One line of about `bytes` bytes that holds an Arabic word, except "latin
/// only": a draw, a cursor position, a click and a typed letter, without and
/// with word wrap.
fn long_line(rig: &mut Rig, name: &str, unit: &str, bytes: usize) {
    let first = if name == "latin only" {
        "word"
    } else {
        "كلمة"
    };
    let line = format!("{first} {}", unit.repeat(bytes / unit.len()));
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
        let mut buffer = editor.buffer().unwrap();
        let typing = millis(|| {
            buffer.insert(0, "x");
            editor.redraw();
            fltk::app::flush();
            editor.position_to_xy(1);
        });
        eprintln!(
            "TIMING {name}, {} bytes, wrap {}: draw {draw:.2} ms, cursor {cursor:.2} ms, click {click:.2} ms, typing {typing:.2} ms",
            line.len(),
            wrap == WrapMode::AtBounds
        );
    }
    rig.state.editor.wrap_mode(WrapMode::None, 0);
}
