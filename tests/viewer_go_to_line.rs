//! T0240: in the read-only viewer of large files, the first line asked for
//! is in view after Go to Line, and a page turn shows the page's start,
//! wherever the text shown before was scrolled to.
//!
//! Runs the real `show_readonly_viewer` with its modal loop. Needs a
//! display: like `tests/ui_dialogs.rs` it is skipped without one unless
//! `FERRISPAD_REQUIRE_UI_TESTS=1` (the gates and CI run it under `xvfb-run`,
//! on a private display). Linux only, as CI's macOS and Windows jobs give
//! it no private display.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::cell::RefCell;
use std::fmt::Write;
use std::rc::Rc;

use ferris_pad::ui::dialogs::readonly_viewer::show_readonly_viewer;
use fltk::{
    app,
    button::Button,
    enums::Font,
    input::Input,
    prelude::*,
    text::{PositionType, TextDisplay},
    window::Window,
};
use support::ui_layout::display_available;

/// The viewer's widgets, found in its window as built.
struct Viewer {
    window: Window,
    display: TextDisplay,
    goto_input: Input,
}

impl Viewer {
    fn find() -> Self {
        let window = app::windows()
            .unwrap_or_default()
            .into_iter()
            .find(|w| w.label().ends_with("(Read-Only Viewer)"))
            .and_then(|w| Window::from_dyn_widget(&w))
            .expect("the viewer's window");
        let all = descendants(&window);
        let display = all
            .iter()
            .find_map(TextDisplay::from_dyn_widget)
            .expect("the text");
        let goto_input = all
            .iter()
            .find(|w| w.tooltip().is_some_and(|t| t.starts_with("Line number or")))
            .and_then(Input::from_dyn_widget)
            .expect("Go to Line's field");
        Self {
            window,
            display,
            goto_input,
        }
    }

    fn click(&self, label: &str) {
        descendants(&self.window)
            .iter()
            .filter_map(Button::from_dyn_widget)
            .find(|b| b.label() == label)
            .unwrap_or_else(|| panic!("no button {label:?}"))
            .do_callback();
        settle();
    }

    fn go_to(&mut self, lines: &str) {
        self.goto_input.set_value(lines);
        self.click("Go to Line");
    }

    fn scroll(&mut self, row: i32) {
        self.display.scroll(row, 0);
        settle();
        assert_eq!(self.display.scroll_row(), row, "scrolled");
    }

    /// The line numbers at the top and the bottom of the text in view.
    fn in_view(&self) -> (usize, usize) {
        let d = &self.display;
        let line_at = |y: i32| {
            let pos = d.xy_to_position(d.x() + 5, y, PositionType::Cursor);
            let buffer = d.buffer().expect("the buffer");
            let text = buffer.line_text(pos);
            let number = text.split('│').next().unwrap_or_default().trim();
            number.parse().unwrap_or_else(|_| panic!("{text:?}"))
        };
        (line_at(d.y() + 5), line_at(d.y() + d.h() - 40))
    }
}

fn descendants(group: &impl GroupExt) -> Vec<fltk::widget::Widget> {
    let mut all = Vec::new();
    for child in (0..group.children()).filter_map(|i| group.child(i)) {
        if let Some(g) = child.as_group() {
            all.extend(descendants(&g));
        }
        all.push(child.as_base_widget());
    }
    all
}

/// Let FLTK lay out and draw what changed.
fn settle() {
    for _ in 0..5 {
        app::wait_for(0.02).unwrap();
    }
}

#[test]
fn the_line_asked_for_is_in_view() {
    if !display_available() {
        return;
    }
    // About 3 MB in three pages, every third line wrapped, and bytes that
    // are not UTF-8, shown as a longer U+FFFD.
    let mut text = String::new();
    for n in 1..=40_000 {
        let tail = if n % 3 == 0 {
            "long enough to wrap "
        } else {
            ""
        };
        writeln!(text, "row {n:06} caff# {}", tail.repeat(9)).unwrap();
    }
    let bytes: Vec<u8> = text
        .bytes()
        .map(|b| if b == b'#' { 0xE9 } else { b })
        .collect();
    let page_2 = 1 + bytes[..1 << 20].iter().filter(|b| **b == b'\n').count();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rows.txt");
    std::fs::write(&path, bytes).unwrap();

    let failures = Rc::new(RefCell::new(Vec::new()));
    let done = Rc::new(RefCell::new(false));
    let (seen, finished) = (failures.clone(), done.clone());
    app::add_timeout3(0.2, move |_| {
        settle();
        let mut viewer = Viewer::find();
        let check = |viewer: &Viewer, what: &str, top: Option<usize>, line: usize| {
            let view = viewer.in_view();
            if top.is_some_and(|top| view.0 != top) || !(view.0..=view.1).contains(&line) {
                let mut seen = seen.borrow_mut();
                seen.push(format!("{what}: line {line} asked for, {view:?} in view"));
            }
        };

        viewer.scroll(30);
        viewer.go_to("20000-20040");
        check(&viewer, "a range", Some(20_000), 20_000);
        viewer.scroll(12);
        viewer.go_to("300:4000");
        check(&viewer, "a range after a range", Some(300), 300);
        viewer.scroll(900);
        viewer.go_to("5-7");
        check(&viewer, "a short range", Some(5), 5);

        for line in [20_000, 20_003, 1, 777] {
            viewer.go_to(&line.to_string());
            check(&viewer, "one line", Some(line), line);
        }
        // Less than a windowful is left after these.
        for line in [39_998, 40_000] {
            viewer.go_to(&line.to_string());
            check(&viewer, "one of the last lines", None, line);
        }
        viewer.go_to("999999999999999999");
        check(&viewer, "past the end", None, 40_000);

        viewer.go_to("1");
        viewer.scroll(500);
        viewer.click("Next Page  @>");
        check(&viewer, "the next page", Some(page_2), page_2);
        viewer.scroll(500);
        viewer.click("@<  Prev Page");
        check(&viewer, "the page before", Some(1), 1);

        *finished.borrow_mut() = true;
        viewer.window.hide();
    });
    let opened = show_readonly_viewer(&path, (30, 30, 30), Font::Courier, 14);
    assert!(opened.is_none());
    assert!(*done.borrow(), "the viewer was driven to the end");
    let failures = failures.borrow();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
