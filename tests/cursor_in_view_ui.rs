//! T0246: a zoom step and a word wrap switch keep the cursor in view when its
//! row was in view, and do not go to it when it was not.
//!
//! Real windows: like `tests/ui_dialogs.rs` it is skipped without a display
//! unless `FERRISPAD_REQUIRE_UI_TESTS=1`. X11 only, as its rig.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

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
    /// Settings, saved with word wrap the other way.
    SettingsWordWrap,
}

const STEPS: [Step; 9] = [
    Step::Zoom(ZoomStep::In),
    Step::Zoom(ZoomStep::In),
    Step::Zoom(ZoomStep::In),
    Step::Zoom(ZoomStep::Out),
    Step::Zoom(ZoomStep::Reset),
    Step::WordWrap,
    Step::WordWrap,
    Step::SettingsWordWrap,
    Step::SettingsWordWrap,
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
    let mut wrong = Vec::new();
    // Lines of about three windows, and short ones between them.
    let text: String = (0..300)
        .map(|n| format!("{n} {}\nshort {n}\n", "word ".repeat(90)))
        .collect();
    rig.load("lines.txt", &text);
    for wrap in [true, false] {
        for step in STEPS {
            // The cursor at the end of the last whole row in view, and at
            // the end of the text with the view near the start.
            for far in [false, true] {
                set_word_wrap(&mut rig, wrap);
                rig.state.editor.scroll(41, 0);
                draw(&mut rig);
                let at = if far {
                    text.len() as i32
                } else {
                    last_row_end(&rig)
                };
                rig.state.editor.set_insert_position(at);
                assert_eq!(in_view(&rig), !far, "the start, {step:?}, wrap {wrap}");
                let first = first_line(&rig);
                take(&mut rig, step);
                draw(&mut rig);
                if in_view(&rig) == far {
                    wrong.push(format!("{step:?}, word wrap {wrap}, far {far}"));
                }
                if far && first_line(&rig) != first {
                    let now = first_line(&rig);
                    wrong.push(format!(
                        "{step:?}, word wrap {wrap}: line {first} was at the top, now line {now}"
                    ));
                }
            }
        }
        // Three steps in the same turn of the main loop, before any drawing.
        set_word_wrap(&mut rig, wrap);
        let at = last_row_end(&rig);
        rig.state.editor.set_insert_position(at);
        for step in &STEPS[..3] {
            take(&mut rig, *step);
        }
        draw(&mut rig);
        if !in_view(&rig) {
            wrong.push(format!("three steps at once, word wrap {wrap}"));
        }
        take(&mut rig, Step::Zoom(ZoomStep::Reset));
    }

    // Scrolled sideways, and only the first row is that wide.
    let text = format!("{}\n{}", "x".repeat(300), "short line\n".repeat(200));
    rig.load("one-long-line.txt", &text);
    set_word_wrap(&mut rig, false);
    rig.state.editor.scroll(1, 40);
    draw(&mut rig);
    let at = last_row_end(&rig);
    rig.state.editor.set_insert_position(at);
    assert!(in_view(&rig), "the start, scrolled sideways");
    take(&mut rig, Step::Zoom(ZoomStep::In));
    draw(&mut rig);
    if !in_view(&rig) {
        wrong.push("zoom in, scrolled sideways".to_string());
    }
    assert!(wrong.is_empty(), "the cursor or the view: {wrong:#?}");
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

fn take(rig: &mut Rig, step: Step) {
    match step {
        Step::Zoom(step) => {
            rig.state.zoom(step, &mut rig.split_panel);
        }
        Step::WordWrap => rig.state.view.toggle_word_wrap(),
        Step::SettingsWordWrap => {
            let settings = AppSettings {
                word_wrap_enabled: !rig.state.view.word_wrap,
                ..rig.state.settings.borrow().clone()
            };
            rig.state.apply_settings(settings, false);
        }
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
    let y = bottom(rig) - 2 * editor.text_size();
    let x = editor.x() + editor.w() - 2 * fltk::app::scrollbar_size();
    editor.xy_to_position(x, y, PositionType::Cursor)
}

/// The line that the first row in view is a part of.
fn first_line(rig: &Rig) -> i32 {
    let editor = &rig.state.editor;
    let at = editor.xy_to_position(editor.x(), editor.y(), PositionType::Cursor);
    editor.buffer().unwrap().count_lines(0, at)
}

/// Whether the cursor's row is whole in the window, and the cursor in it.
fn in_view(rig: &Rig) -> bool {
    let editor = &rig.state.editor;
    let (x, y) = editor.position_to_xy(editor.insert_position());
    (editor.x() + editor.linenumber_width()..=editor.x() + editor.w()).contains(&x)
        && (editor.y()..=bottom(rig) - editor.text_size()).contains(&y)
}
