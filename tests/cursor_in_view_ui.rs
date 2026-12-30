//! T0246: a zoom step and a word wrap switch keep the cursor in view when its
//! row was in view, and do not go to it when it was not. Whatever lays the
//! rows out again, the text at the top of the view stays there. A Save in the
//! Settings dialog does the same, and leaves the cursor where it is in the text.
//!
//! Real windows: like `tests/ui_dialogs.rs` it is skipped without a display
//! unless `FERRISPAD_REQUIRE_UI_TESTS=1`. X11 only, as its rig.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::ops::Range;

use ferris_pad::app::domain::settings::AppSettings;
use ferris_pad::app::domain::zoom::ZoomStep;
use fltk::prelude::*;
use fltk::text::PositionType;
use support::draw_timing::{Rig, rig};
use support::ui_layout::display_available;

#[derive(Clone, Copy, Debug)]
enum Step {
    Zoom(ZoomStep),
    WordWrap,
    LineNumbers,
    /// The Settings dialog's Save, with one setting changed or none.
    Settings(Change),
}

#[derive(Clone, Copy, Debug)]
enum Change {
    Nothing,
    WordWrap,
    /// On or off, from the other.
    LineNumbers(bool),
    FontFamily,
    FontSize,
    TabWidth,
}

const SETTINGS: [Step; 6] = [
    Step::Settings(Change::Nothing),
    Step::Settings(Change::WordWrap),
    Step::Settings(Change::FontSize),
    Step::Settings(Change::TabWidth),
    Step::Settings(Change::FontFamily),
    Step::Settings(Change::LineNumbers(true)),
];

const STEPS: [Step; 7] = [
    Step::Zoom(ZoomStep::In),
    Step::Zoom(ZoomStep::In),
    Step::Zoom(ZoomStep::In),
    Step::Zoom(ZoomStep::Out),
    Step::Zoom(ZoomStep::Reset),
    Step::WordWrap,
    Step::WordWrap,
];

#[test]
fn zoom_and_word_wrap_keep_the_cursor_in_view() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function. Keeps
    // AppState (themes, plugins, session, settings) away from the user's
    // real dirs.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if !display_available() {
        return;
    }
    let mut rig = rig();
    let plain = every_layout(&mut rig);
    // Again with higher rows: Arabic letters with vowel marks in the last line of
    // each file (T0234).
    ARABIC.set(true);
    let arabic = every_layout(&mut rig);
    let mut wrong = Vec::new();
    typing_makes_rows_higher(&mut rig, &mut wrong);
    assert!(
        plain.is_empty() && arabic.is_empty() && wrong.is_empty(),
        "the cursor or the view: {plain:#?}, with Arabic letters: {arabic:#?}, typing them: {wrong:#?}"
    );
}

thread_local! {
    /// Whether [`load`] puts an Arabic line at the end of a file.
    static ARABIC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
const LAST_LINE: &str = "إِيَّاكَ نَعْبُدُ\n";

/// Every kind of change, in every kind of file.
fn every_layout(rig: &mut Rig) -> Vec<String> {
    let mut wrong = Vec::new();
    // Lines of about three windows, and short ones between them, with tabs.
    let text: String = (0..100)
        .map(|n| format!("{n} {}\nshort\t{n}\n", "word\tand ".repeat(50)))
        .collect();
    load(rig, "lines.txt", &text);
    for wrap in [true, false] {
        for step in STEPS.into_iter().chain(SETTINGS) {
            // The cursor at the end of the last whole row in view, and at
            // the end of the text with the view near the start.
            for far in [false, true] {
                set_word_wrap(rig, wrap);
                line_numbers_before(rig, step);
                rig.state.editor.scroll(41, 0);
                draw(rig);
                let at = if far {
                    text.len() as i32
                } else {
                    last_row_end(rig)
                };
                rig.state.editor.set_insert_position(at);
                let mut buffer = rig.state.editor.buffer().unwrap();
                buffer.select(at - 3, at);
                assert_eq!(in_view(rig), !far, "the start, {step:?}, wrap {wrap}");
                let what = format!("{step:?}, word wrap {wrap}, far {far}");
                let first = first_row(rig);
                take(rig, step);
                draw(rig);
                if in_view(rig) == far {
                    wrong.push(what.clone());
                }
                wrong.extend(cursor_moved(rig, at, &what));
                if buffer.selection_position() != Some((at - 3, at)) {
                    wrong.push(format!("{what}: the selection is lost"));
                }
                if far {
                    wrong.extend(moved(rig, first, &what));
                }
            }
        }
        // Three steps in the same turn of the main loop, before any drawing.
        set_word_wrap(rig, wrap);
        let at = last_row_end(rig);
        rig.state.editor.set_insert_position(at);
        for step in &STEPS[..3] {
            take(rig, *step);
        }
        draw(rig);
        if !in_view(rig) {
            wrong.push(format!("three steps at once, word wrap {wrap}"));
        }
        take(rig, Step::Zoom(ZoomStep::Reset));
    }

    // Steps there and back, the cursor far away: rounding to the start of a
    // row does not add up.
    set_word_wrap(rig, true);
    rig.state.editor.set_insert_position(0);
    rig.state.editor.scroll(100, 0);
    draw(rig);
    let first = first_row(rig);
    for step in [ZoomStep::In, ZoomStep::In, ZoomStep::Out, ZoomStep::Out] {
        take(rig, Step::Zoom(step));
        draw(rig);
    }
    if first_row(rig) != first {
        wrong.push("zoom in twice and out twice: another row at the top".to_string());
    }

    // An edit above the view that makes no new row.
    let was = first_row(rig);
    let mut buffer = rig.state.editor.buffer().unwrap();
    buffer.insert(
        buffer.line_end(text.find('\n').unwrap() as i32 + 1),
        " and more",
    );
    draw(rig);
    if first_row(rig) != (was.start + 9..was.end + 9) {
        wrong.push("an edit above the view: other text at the top".to_string());
    }

    other_tabs(rig, &mut wrong);
    tab_width(rig, &mut wrong);
    full_rows(rig, &mut wrong);
    big_files(rig, &mut wrong);
    jumps(rig, &mut wrong);
    sideways(rig, &mut wrong);
    wrong
}

/// Settings saved with another tab width while a file is in a tab behind: its
/// cursor is where it was, in view, when its tab comes back.
fn other_tabs(rig: &mut Rig, wrong: &mut Vec<String>) {
    let behind = rig.state.tab_manager.active_id().unwrap();
    rig.state.tab_manager.active_doc().unwrap().mark_clean();
    let front = rig.state.tab_manager.add_untitled();
    rig.state.switch_to_document(front);
    rig.state.switch_to_document(behind);
    let at = rig.state.editor.buffer().unwrap().length() / 2;
    rig.state.editor.set_insert_position(at);
    rig.state.switch_to_document(front);
    take(rig, Step::Settings(Change::TabWidth));
    draw(rig);
    rig.state.switch_to_document(behind);
    draw(rig);
    wrong.extend(cursor_moved(rig, at, "a tab behind"));
    if !in_view(rig) {
        wrong.push("a tab behind: the cursor is not in view".to_string());
    }

    // Not an edit: the file is not modified, and Undo and Redo go on.
    let clean = |rig: &Rig| !rig.state.tab_manager.active_doc().unwrap().is_dirty();
    let mut kept = vec![clean(rig)];
    let mut buffer = rig.state.editor.buffer().unwrap();
    let length = buffer.length();
    rig.state.editor.insert("typed");
    rig.state.tab_manager.active_doc().unwrap().mark_clean();
    take(rig, Step::Settings(Change::TabWidth));
    draw(rig);
    kept.push(clean(rig));
    kept.push(buffer.undo().is_ok() && buffer.length() == length);
    take(rig, Step::Settings(Change::TabWidth));
    kept.push(buffer.redo().is_ok() && buffer.length() == length + 5);
    take(rig, Step::Settings(Change::TabWidth));
    if kept.contains(&false) {
        wrong.push(format!("another tab width taken for an edit: {kept:?}"));
    }
}

/// Another tab width is drawn: a tab is that many letters wide.
fn tab_width(rig: &mut Rig, wrong: &mut Vec<String>) {
    load(rig, "tab.txt", "\t|\n12345678\n");
    for _ in 0..2 {
        take(rig, Step::Settings(Change::TabWidth));
        draw(rig);
        let editor = &rig.state.editor;
        let width = rig.state.settings.borrow().tab_size as i32;
        let after_tab = editor.position_to_xy(1).0;
        // Line 2 starts at 3.
        let letters = editor.position_to_xy(3 + width).0;
        if (after_tab - letters).abs() > 1 {
            wrong.push(format!(
                "tab width {width}: the tab ends at x {after_tab}, {width} letters at {letters}"
            ));
        }
    }
}

/// Lines that just fill the window: when the line numbers take a part of it, or in
/// a font with wider letters, each takes two rows or more.
fn full_rows(rig: &mut Rig, wrong: &mut Vec<String>) {
    set_word_wrap(rig, true);
    for change in [Change::LineNumbers(true), Change::FontFamily] {
        let step = Step::Settings(change);
        if matches!(change, Change::FontFamily) {
            // From Helvetica to Courier.
            take(rig, step);
        }
        line_numbers_before(rig, step);
        load(rig, "full-rows.txt", &"i".repeat(20_000));
        let letters = row_start(rig, 1) as usize - 1;
        let text = format!("{}\n", "i".repeat(letters)).repeat(200);
        load(rig, "full-rows.txt", &text);
        rig.state.editor.scroll(41, 0);
        draw(rig);
        let at = last_row_end(rig);
        rig.state.editor.set_insert_position(at);
        assert!(in_view(rig), "the start, full rows, {step:?}");
        take(rig, step);
        draw(rig);
        wrong.extend(cursor_moved(rig, at, "full rows"));
        if !in_view(rig) {
            wrong.push(format!("full rows, {step:?}"));
        }
    }
}

/// Files over 16 KB, where FLTK estimates the numbers of the wrapped rows: the
/// view in the middle, and line numbers whose width changes with the zoom.
fn big_files(rig: &mut Rig, wrong: &mut Vec<String>) {
    let files = [
        ("580 bytes", 2_000, "some\ttext ", 50),
        ("200 bytes", 10_000, "some\ttext ", 12),
        ("two bytes a letter", 600, "слово\t", 80),
    ];
    for (name, lines, word, words) in files {
        let text: String = (0..lines)
            .map(|n| format!("{n} {}\n", word.repeat(words + n % 17)))
            .collect();
        load(rig, "big.txt", &text);
        let middle = text.match_indices('\n').nth(lines / 2).unwrap().0 as i32;
        for step in [
            Step::Zoom(ZoomStep::In),
            Step::Zoom(ZoomStep::Out),
            Step::WordWrap,
            Step::LineNumbers,
        ]
        .into_iter()
        .chain(SETTINGS[..4].iter().copied())
        {
            for far in [false, true] {
                let what = format!("{name}, {step:?}, far {far}");
                set_word_wrap(rig, true);
                take(rig, Step::Zoom(ZoomStep::Reset));
                rig.state.editor.set_insert_position(middle);
                rig.state.editor.show_insert_position();
                draw(rig);
                if !in_view(rig) {
                    wrong.push(format!("{what}: a jump to the cursor misses it"));
                    continue;
                }
                let gutter = rig.state.editor.linenumber_width();
                if far {
                    rig.state.editor.set_insert_position(0);
                }
                let first = first_row(rig);
                take(rig, step);
                draw(rig);
                let at = if far { 0 } else { middle };
                wrong.extend(cursor_moved(rig, at, &what));
                if lines >= 2_000 && matches!(step, Step::Zoom(_) | Step::LineNumbers) {
                    assert_ne!(rig.state.editor.linenumber_width(), gutter, "{what}");
                }
                // The line numbers' switch does not go to the cursor.
                if far || matches!(step, Step::LineNumbers) {
                    wrong.extend(moved(rig, first, &what));
                } else if !in_view(rig) {
                    wrong.push(what);
                }
                if matches!(step, Step::LineNumbers) {
                    take(rig, step);
                }
            }
        }
    }
    take(rig, Step::Zoom(ZoomStep::Reset));
}

/// The cursor shown at lines near and far, from the first row and from the last,
/// in texts with half the rows FLTK estimates, and with more of them.
fn jumps(rig: &mut Rig, wrong: &mut Vec<String>) {
    set_word_wrap(rig, true);
    let long_word = "x".repeat(60) + " ";
    for (name, line) in [
        ("two bytes a letter", "слово ".repeat(80)),
        ("long words", long_word.repeat(3)),
    ] {
        let text = format!("{line}\n").repeat(120);
        load(rig, "jumps.txt", &text);
        for from in [1, 100_000] {
            for n in (0..20).chain((20..120).step_by(20)) {
                rig.state.editor.scroll(from, 0);
                draw(rig);
                let at = n * (line.len() as i32 + 1);
                rig.state.editor.set_insert_position(at);
                rig.state.editor.show_insert_position();
                draw(rig);
                // The whole row, to its last pixel.
                let editor = &rig.state.editor;
                let y = editor.position_to_xy(at).1;
                if !in_view(rig) || y + row_height(rig) > editor.y() + editor.h() {
                    wrong.push(format!(
                        "{name}: a jump from row {from} to line {n} misses it"
                    ));
                }
            }
        }
    }
}

/// Word wrap off, and the view scrolled sideways.
fn sideways(rig: &mut Rig, wrong: &mut Vec<String>) {
    set_word_wrap(rig, false);
    // The cursor in the middle of the window, with text on both sides.
    load(
        rig,
        "long-lines.txt",
        &format!("{}\n", "x".repeat(400)).repeat(200),
    );
    for step in [ZoomStep::In, ZoomStep::Out] {
        take(rig, Step::Zoom(ZoomStep::Reset));
        rig.state.editor.scroll(41, 600);
        draw(rig);
        let editor = &rig.state.editor;
        let (x, y) = (editor.x() + editor.w() / 2, editor.y() + editor.h() / 2);
        let at = editor.xy_to_position(x, y, PositionType::Cursor);
        rig.state.editor.set_insert_position(at);
        take(rig, Step::Zoom(step));
        draw(rig);
        let col = rig.state.editor.scroll_col();
        if !in_view(rig) || col != 600 {
            wrong.push(format!("{step:?}, scrolled 600 sideways, now {col}"));
        }
    }
    take(rig, Step::Zoom(ZoomStep::Reset));

    // Settings saved with nothing changed: not to the cursor at the lines' start.
    rig.state.editor.scroll(41, 600);
    draw(rig);
    let at = row_start(rig, 5);
    let at = rig.state.editor.buffer().unwrap().line_start(at);
    rig.state.editor.set_insert_position(at);
    let settings = AppSettings {
        word_wrap_enabled: false,
        ..rig.state.settings.borrow().clone()
    };
    rig.state.apply_settings(settings, false);
    draw(rig);
    if rig.state.editor.scroll_col() != 600 {
        wrong.push("the same settings saved again: the view moved".to_string());
    }

    // Short lines pasted above a long one, the cursor at its start: the rows in
    // view are too short for the sideways offset, and the cursor's is not.
    rig.state.editor.scroll(1, 0);
    draw(rig);
    rig.state.editor.scroll(1, 600);
    draw(rig);
    assert_eq!(rig.state.editor.scroll_col(), 600);
    let pasted = "short line\n".repeat(100);
    rig.state.editor.set_insert_position(0);
    rig.state.editor.insert(&pasted);
    rig.state.editor.show_insert_position();
    draw(rig);
    assert_eq!(rig.state.editor.insert_position(), pasted.len() as i32);
    if !in_view(rig) {
        let (x, _) = rig.state.editor.position_to_xy(pasted.len() as i32);
        wrong.push(format!(
            "lines pasted, scrolled sideways: the cursor at x {x}"
        ));
    }

    // Only the first row is that wide.
    let text = format!("{}\n{}", "x".repeat(300), "short line\n".repeat(200));
    load(rig, "one-long-line.txt", &text);
    for page_down in [false, true] {
        // First to the long row: FLTK limits the offset by the rows in view.
        rig.state.editor.scroll(1, 0);
        draw(rig);
        rig.state.editor.scroll(1, 40);
        draw(rig);
        assert_eq!(rig.state.editor.scroll_col(), 40);
        let at = last_row_end(rig);
        rig.state.editor.set_insert_position(at);
        assert!(in_view(rig), "the start, scrolled sideways");
        if page_down {
            rig.state.editor.kf_page_down();
        } else {
            take(rig, Step::Zoom(ZoomStep::In));
        }
        draw(rig);
        if !in_view(rig) {
            wrong.push(format!("scrolled sideways, Page Down {page_down}"));
        }
        take(rig, Step::Zoom(ZoomStep::Reset));
    }
}

/// Loads `text` with its line count, as opening a file does: the width of the
/// line numbers depends on it.
fn load(rig: &mut Rig, name: &str, text: &str) {
    let last = if ARABIC.get() { LAST_LINE } else { "" };
    rig.load(name, &format!("{text}{last}"));
    let doc = rig.state.tab_manager.active_doc_mut().unwrap();
    doc.cached_line_count = text.lines().count();
    rig.state.bind_active_buffer();
    rig.state.editor.set_insert_position(0);
    draw(rig);
}

fn draw(rig: &mut Rig) {
    fltk::app::flush();
    rig.wait();
}

fn set_word_wrap(rig: &mut Rig, on: bool) {
    if rig.state.view.word_wrap != on {
        rig.state.view.toggle_word_wrap();
    }
    draw(rig);
}

/// The line numbers shown, but for a step that switches them on.
fn line_numbers_before(rig: &mut Rig, step: Step) {
    let on = !matches!(step, Step::Settings(Change::LineNumbers(true)));
    if rig.state.view.show_linenumbers != on {
        rig.state.view.toggle_line_numbers(&rig.state.tab_manager);
    }
    draw(rig);
}

fn take(rig: &mut Rig, step: Step) {
    match step {
        Step::Zoom(step) => {
            rig.state.zoom(step, &mut rig.split_panel);
        }
        Step::WordWrap => rig.state.view.toggle_word_wrap(),
        Step::Settings(change) => {
            let mut settings = AppSettings {
                word_wrap_enabled: rig.state.view.word_wrap,
                line_numbers_enabled: rig.state.view.show_linenumbers,
                ..rig.state.settings.borrow().clone()
            };
            match change {
                Change::Nothing => {}
                Change::WordWrap => settings.word_wrap_enabled ^= true,
                Change::LineNumbers(on) => settings.line_numbers_enabled = on,
                Change::FontFamily => {
                    let other = ["Courier", "Helvetica"];
                    settings.font = other[usize::from(settings.font == other[0])].to_string();
                }
                // 16 and 20, 4 and 8: there and back.
                Change::FontSize => settings.font_size = 36 - settings.font_size,
                Change::TabWidth => settings.tab_size = 12 - settings.tab_size,
            }
            rig.state.apply_settings(settings, false);
        }
        Step::LineNumbers => rig.state.view.toggle_line_numbers(&rig.state.tab_manager),
    }
}

/// The text area's bottom: with word wrap off a horizontal scrollbar is there.
fn bottom(rig: &Rig) -> i32 {
    let editor = &rig.state.editor;
    let scrollbar = if rig.state.view.word_wrap {
        0
    } else {
        fltk::app::scrollbar_size()
    };
    editor.y() + editor.h() - scrollbar
}

/// The last position in the window's width on the last whole row in view.
fn last_row_end(rig: &Rig) -> i32 {
    let editor = &rig.state.editor;
    let y = bottom(rig) - 3 * row_height(rig) / 2;
    let x = editor.x() + editor.w() - 2 * fltk::app::scrollbar_size();
    editor.xy_to_position(x, y, PositionType::Cursor)
}

/// Where the row at place `n` in the window starts in the text.
fn row_start(rig: &Rig, n: i32) -> i32 {
    let editor = &rig.state.editor;
    let y = editor.y() + editor.text_size() / 2 + n * row_height(rig);
    // Just right of the line numbers and the margin: further left FLTK gives a
    // place inside the row.
    let x = editor.x() + editor.linenumber_width() + 4;
    editor.xy_to_position(x, y, PositionType::Cursor)
}

fn row_height(rig: &Rig) -> i32 {
    let editor = &rig.state.editor;
    let x = editor.x() + editor.linenumber_width() + 4;
    let top = |y| {
        editor
            .position_to_xy(editor.xy_to_position(x, y, PositionType::Cursor))
            .1
    };
    let first = top(editor.y() + editor.text_size() / 2);
    let second = (first..).step_by(2).map(top).find(|&y| y > first);
    second.expect("a second row") - first
}

/// The part of the text that is in the first row in view.
fn first_row(rig: &Rig) -> Range<i32> {
    row_start(rig, 0)..row_start(rig, 1)
}

/// What is wrong when the first row in view shares no text with `was`, the
/// first row before.
fn moved(rig: &Rig, was: Range<i32>, what: &str) -> Option<String> {
    let now = first_row(rig);
    let line = |at| rig.state.editor.buffer().unwrap().count_lines(0, at);
    (now.end <= was.start || was.end <= now.start).then(|| {
        format!(
            "{what}: line {} was at the top, now line {}",
            line(was.start),
            line(now.start)
        )
    })
}

/// What is wrong when a step moved the cursor in the text.
fn cursor_moved(rig: &Rig, was: i32, what: &str) -> Option<String> {
    let now = rig.state.editor.insert_position();
    (now != was).then(|| format!("{what}: the cursor went from {was} to {now}"))
}

/// Whether the cursor's row is whole in the window, and the cursor in it.
fn in_view(rig: &Rig) -> bool {
    let editor = &rig.state.editor;
    let (x, y) = editor.position_to_xy(editor.insert_position());
    (editor.x() + editor.linenumber_width()..=editor.x() + editor.w()).contains(&x)
        && (editor.y()..=bottom(rig) - editor.text_size()).contains(&y)
}

/// The first Arabic letter and its marks, typed in a wrapped text between two
/// zooms: the cursor's row stays where it is on screen, to half a row, and there and
/// back does not add up. Far from the cursor, the text at the top stays.
fn typing_makes_rows_higher(rig: &mut Rig, wrong: &mut Vec<String>) {
    ARABIC.set(false);
    let text: String = (0..150)
        .map(|n| format!("{n} {}\n", "some words ".repeat(30 + n % 7)))
        .collect();
    load(rig, "typed.txt", &text);
    set_word_wrap(rig, true);
    take(rig, Step::Zoom(ZoomStep::Reset));
    let y = |rig: &Rig| {
        rig.state
            .editor
            .position_to_xy(rig.state.editor.insert_position())
            .1
    };
    for zoom in [ZoomStep::In, ZoomStep::Out] {
        rig.state.editor.scroll(200, 0);
        draw(rig);
        take(rig, Step::Zoom(zoom)); // the text at the top is remembered
        draw(rig);
        let at = row_start(rig, 6);
        rig.state.editor.set_insert_position(at);
        let (start, low) = (y(rig), row_height(rig));
        for _ in 0..3 {
            for letter in ["ب", "ٍ", "ّ"] {
                rig.state.editor.insert(letter);
                rig.state.editor.show_insert_position();
                draw(rig);
                let (moved, row) = ((y(rig) - start).abs(), row_height(rig));
                if 2 * moved > row + 1 {
                    wrong.push(format!(
                        "{zoom:?}, {letter:?}: moved by {moved}, rows of {row}"
                    ));
                }
            }
            if row_height(rig) <= low {
                wrong.push(format!("{zoom:?}: the rows are not higher"));
            }
            rig.state.editor.buffer().unwrap().remove(at, at + 6);
            draw(rig);
        }
        if y(rig) != start {
            wrong.push(format!("{zoom:?}: back, moved by {}", y(rig) - start));
        }
        // The rows change far from the view and the cursor; then zoom steps.
        rig.state.editor.set_insert_position(0);
        rig.state.editor.scroll(200, 0);
        draw(rig);
        let first = first_row(rig);
        let mut buffer = rig.state.editor.buffer().unwrap();
        let end = buffer.length();
        buffer.insert(end, LAST_LINE);
        draw(rig);
        let what = format!("{zoom:?}, a letter at the end");
        if row_height(rig) <= low {
            wrong.push(format!("{what}: the rows are not higher"));
        }
        wrong.extend(moved(rig, first.clone(), &what));
        for step in [ZoomStep::In, ZoomStep::In, ZoomStep::Out, ZoomStep::Out] {
            take(rig, Step::Zoom(step));
            draw(rig);
        }
        if first_row(rig) != first {
            wrong.push(format!(
                "{what}, zoom there and back: another row at the top"
            ));
        }
        // Both in one turn of the main loop, before any drawing.
        let at = row_start(rig, 6);
        rig.state.editor.set_insert_position(at);
        buffer.remove(end, buffer.length());
        rig.state.editor.show_insert_position();
        take(rig, Step::Zoom(ZoomStep::In));
        draw(rig);
        if !in_view(rig) {
            wrong.push(format!(
                "{what} deleted, and a zoom at once: the cursor is not in view"
            ));
        }
        take(rig, Step::Zoom(ZoomStep::Reset));
    }
}
