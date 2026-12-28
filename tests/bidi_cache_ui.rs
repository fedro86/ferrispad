//! T0227: the bidi layouts that FLTK keeps (`Fl_Text_Display_bidi.cxx` in our
//! fork) are never stale. After each event that changes a layout, on the real
//! main window, the cursor's x at every character is the one a new layout
//! gives, and the layout did change.
//!
//! The events and the part of the cache's key that each one covers are listed
//! in the ticket. `tests/bidi_hook_ui.rs` checks that the cache is used at all
//! and that it is bounded.
//!
//! Needs a display, as `tests/rtl_layout_ui.rs`; X11 only. One test function
//! on purpose: fltk-rs pins its "UI thread" to the first thread that creates a
//! window.

#![cfg(target_os = "linux")]

mod support;

use ferris_pad::app::domain::zoom::ZoomStep;
use ferris_pad::app::services::bidi;
use fltk::enums::Font;
use fltk::prelude::*;
use fltk::text::{StyleTableEntry, TextBuffer, WrapMode};
use support::draw_timing::{Rig, rig};
use support::ui_layout::display_available;

/// Mixed lines, one with tabs, one with bidi controls, whose signs have a width
/// that comes from the font's size (T0228), and one that wraps in the main
/// window.
fn text() -> String {
    format!(
        "Hello مرحبا world 42\nsay \"שלום עולם\"\tab\tגד\nهذا FerrisPad الإصدار 1.0.0\n\
         let a = \u{202e}b\u{2066}c\u{2069}\u{202c};\u{200f}\n{}\n",
        "abc אבגד, (דהו) xyz 12 ".repeat(20)
    )
}

/// The x and y of every character of `rig`'s buffer that is on screen, or of
/// the first 700: all of a long line would take minutes. The window is drawn
/// first, so the cache holds its lines.
fn places(rig: &mut Rig) -> Vec<(i32, i32)> {
    rig.state.editor.redraw();
    rig.pump();
    let editor = &rig.state.editor;
    let text = editor.buffer().unwrap().text();
    text.char_indices()
        .take(700)
        .map(|(i, _)| editor.position_to_xy(i as i32))
        .collect()
}

/// Runs `event` and checks that the cached layouts give what new ones do.
/// `changes` says whether some place has to be another one after it.
#[track_caller]
fn check(rig: &mut Rig, what: &str, changes: bool, event: impl FnOnce(&mut Rig)) {
    let before = places(rig);
    event(rig);
    let cached = places(rig);
    bidi::free_layouts();
    let new = places(rig);
    // No assert_eq!: it would print every place.
    let stale = cached.iter().zip(&new).position(|(a, b)| a != b);
    assert_eq!(stale, None, "{what}: an old layout at this character");
    assert_eq!(cached.len(), new.len(), "{what}");
    assert!(
        !changes || before != new,
        "{what}: has to change the layout"
    );
}

fn replace(rig: &mut Rig, from: &str, to: &str) {
    let mut buffer = rig.state.editor.buffer().unwrap();
    let at = buffer.text().find(from).expect("the text to replace");
    buffer.replace(at as i32, (at + from.len()) as i32, to);
}

#[test]
fn a_kept_layout_is_never_stale() {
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
    let rig = &mut rig;
    rig.load("cache.txt", &text());
    rig.state.editor.wrap_mode(WrapMode::AtBounds, 0);

    the_text(rig);
    the_styles(rig);
    the_font(rig);
    the_width_and_the_direction(rig);

    check(rig, "tab distance", true, |rig| {
        rig.state.editor.buffer().unwrap().set_tab_distance(9);
    });
    // FLTK measures at scale 1 on X11, so only Windows has other widths.
    check(rig, "screen scale", false, |rig| {
        fltk::app::set_screen_scale(0, 1.5);
        rig.pump();
    });
    fltk::app::set_screen_scale(0, 1.0);
    highlighted_source(rig);
    a_closed_tab_gives_them_back(rig);
}

fn the_text(rig: &mut Rig) {
    // Arabic letters, of different widths.
    check(rig, "typing", true, |rig| {
        let mut buffer = rig.state.editor.buffer().unwrap();
        let at = buffer.text().find("حبا").unwrap();
        buffer.insert(at as i32, "س");
    });
    // As many bytes as before. A vowel sign has no width of its own, also in a
    // font whose letters all have the same.
    check(rig, "one letter for another", true, |rig| {
        replace(rig, "حبا w", "ح\u{64E}ا w")
    });
    let edited = rig.state.editor.buffer().unwrap().text();
    check(rig, "undo", true, |rig| {
        rig.state.editor.buffer().unwrap().undo().unwrap();
    });
    let undone = rig.state.editor.buffer().unwrap().text();
    assert_eq!(undone, edited.replace("ح\u{64E}ا w", "حبا w"));
    // The wrapped line's first letter: its direction turns, on all its
    // visual lines, though the text of all but the first is the same.
    check(rig, "another first letter", true, |rig| {
        replace(rig, "abc א", "אabcx")
    });
    // Lines that only move.
    check(rig, "a line above", true, |rig| {
        rig.state.editor.buffer().unwrap().insert(0, "x\n");
    });
    check(rig, "a line deleted above", true, |rig| {
        replace(rig, "x\n", "")
    });
}

fn the_styles(rig: &mut Rig) {
    // As the highlighter does: another style buffer, with a style of its own
    // that begins inside an Arabic word. It has another font as well, because
    // a color alone moves nothing in a font whose letters all have one width.
    let text = rig.state.editor.buffer().unwrap().text();
    let mut colors = TextBuffer::default();
    colors.set_text(&"A".repeat(text.len()));
    let entry = |font, size| StyleTableEntry {
        color: fltk::enums::Color::Red,
        font,
        size,
    };
    let plain = vec![entry(Font::Courier, 16), entry(Font::Courier, 16)];
    let bold = vec![entry(Font::Courier, 16), entry(Font::HelveticaBold, 16)];
    let large = vec![entry(Font::Courier, 16), entry(Font::Courier, 20)];
    let style = colors.clone();
    let table = bold;
    rig.state.editor.set_highlight_data(style, table);
    let at = text.find("ا world").unwrap() as i32;
    let mut style = colors.clone();
    check(rig, "another style", true, |rig| {
        style.replace(at, at + 8, "BBBBBBBB");
        rig.state.editor.redraw();
    });
    check(rig, "the same style in another font", true, |rig| {
        rig.state.editor.set_highlight_data(colors.clone(), plain);
    });
    check(rig, "the same style in another size", true, |rig| {
        rig.state.editor.set_highlight_data(colors, large);
    });
    check(rig, "FerrisPad's own styles again", true, |rig| {
        rig.state.bind_active_buffer();
    });
}

fn the_font(rig: &mut Rig) {
    check(rig, "zoom", true, |rig| {
        assert!(rig.state.zoom(ZoomStep::In, &mut rig.split_panel));
    });
    check(rig, "font size", true, |rig| rig.state.set_font_size(24));
    check(rig, "font", true, |rig| {
        rig.state.editor.set_text_font(Font::Times);
        rig.state.highlight.set_font(Font::Times, 24);
        rig.state.bind_active_buffer();
    });
}

fn the_width_and_the_direction(rig: &mut Rig) {
    let resize = |rig: &mut Rig, w: i32| {
        rig.state.window.resize(0, 0, w, 740);
        rig.pump();
    };
    check(rig, "resize, with word wrap", true, |rig| resize(rig, 800));
    check(rig, "no word wrap", true, |rig| {
        rig.state.editor.wrap_mode(WrapMode::None, 0);
    });
    check(rig, "right-to-left paragraphs", true, |rig| {
        bidi::set_paragraph_rtl(&mut rig.state.editor, true);
    });
    check(rig, "resize, right to left", true, |rig| resize(rig, 900));
    check(rig, "each line's own direction", true, |rig| {
        bidi::set_paragraph_rtl(&mut rig.state.editor, false);
    });
}

/// A long line of source, without word wrap, is laid out in all its colors as
/// it is in one. The line itself and its directions decide who draws it, never
/// its styles: they can change while the text stays the same.
fn highlighted_source(rig: &mut Rig) {
    rig.state.editor.wrap_mode(WrapMode::None, 0);
    rig.state.set_font_size(16);
    let json = "{\"اسم\": \"محمد\", \"عمر\": 42}, ";
    let numbers = "\"مدينة\": 12, ";
    let rust = "(\"محمد\", 42), ";
    // Over the limit on the changes of direction: FLTK draws it in any style.
    let patchwork = "a ب ";
    for (name, line, laid_out) in [
        ("a.json", format!("[{}0]", json.repeat(40)), true),
        ("a.py", format!("x = {{{}}}", numbers.repeat(83)), true),
        ("a.rs", format!("let x = [{}];", rust.repeat(83)), true),
        ("b.py", format!("x = [{}]", patchwork.repeat(600)), false),
    ] {
        assert!(!laid_out || (1_450..1_600).contains(&line.len()));
        rig.load(name, &format!("\n{line}\n"));
        let letter = 1 + line.find(|c: char| c > '\u{590}').unwrap() as i32;
        let is_laid_out = |rig: &mut Rig, what: &str| {
            let editor = &rig.state.editor;
            // After a letter of a right-to-left word the cursor is to its left;
            // FLTK's own path puts it to its right.
            let step = editor.position_to_xy(letter + 2).0 - editor.position_to_xy(letter).0;
            assert_eq!(step < 0, laid_out, "{name}, {what}: {step}");
        };
        // The patchwork's one-letter words show no order: only the check that
        // nothing kept is old.
        let turn = |rig: &mut Rig, what: &str, event: &dyn Fn(&mut Rig)| {
            check(rig, &format!("{name}, {what}"), false, event);
            if laid_out {
                is_laid_out(rig, what);
            }
        };
        turn(rig, "highlighted", &|_| {});
        turn(rig, "highlighting off", &|rig| {
            rig.state.toggle_highlighting();
        });
        turn(rig, "highlighting on", &|rig| {
            rig.state.toggle_highlighting();
            while rig.state.highlight.highlighter().chunked_doc_id().is_some() {
                rig.state.continue_chunked_highlight();
            }
        });
    }
}

/// The bytes the C library's heap has handed out, FLTK's among them.
fn heap() -> usize {
    // SAFETY: only reads the allocator's own counters.
    let info = unsafe { libc::mallinfo2() };
    info.uordblks + info.hblkhd
}

/// Closing a tab frees the kept layouts, whether another tab is left or not.
/// Each tab is a piece of 32 bytes, so the page here takes 0.5 MB per line.
fn a_closed_tab_gives_them_back(rig: &mut Rig) {
    rig.state.editor.wrap_mode(WrapMode::None, 0);
    let first = rig.state.tab_manager.active_id().unwrap();
    let second = rig.state.tab_manager.add_untitled();
    for (id, last) in [(second, false), (first, true)] {
        rig.state.switch_to_document(id);
        let line = |i| format!("א{}{i}\n", "\t".repeat(15_000));
        rig.load("tabs.txt", &(0..20).map(line).collect::<String>());
        rig.state.editor.redraw();
        rig.pump();
        let full = heap();
        // So that no dialog asks about unsaved changes.
        rig.state.tab_manager.doc_by_id(id).unwrap().mark_clean();
        assert_eq!(rig.state.close_tab(id), last);
        let freed = full.saturating_sub(heap());
        assert!(freed > 7_000_000, "last tab: {last}, {freed} bytes freed");
    }
}
