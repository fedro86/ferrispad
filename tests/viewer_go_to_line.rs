//! T0240: in the read-only viewer of large files, the first line asked for
//! is in view after Go to Line, Next Page shows the page's start and Prev
//! Page the end of the page before (its start, when it holds a very long
//! line), wherever the text shown before was scrolled to and however its
//! lines wrap. T0244: Find puts the cursor on the match, in view. T0245: the
//! page keys turn the pages.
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
use std::ffi::{c_int, c_void};
use std::fmt::Write;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ferris_pad::ui::dialogs::readonly_viewer::show_readonly_viewer;
use fltk::{
    app,
    button::Button,
    draw,
    enums::Font,
    input::Input,
    prelude::*,
    text::{PositionType, TextDisplay},
    window::Window,
};
use support::ui_layout::display_available;
use support::x11;

/// The viewer's widgets, found in its window as built.
struct Viewer {
    window: Window,
    display: TextDisplay,
    goto_input: Input,
    search_input: Input,
    failures: Vec<String>,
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
        let input = |tooltip: &str| {
            all.iter()
                .find(|w| w.tooltip().is_some_and(|t| t.starts_with(tooltip)))
                .and_then(Input::from_dyn_widget)
                .expect("the field")
        };
        let goto_input = input("Line number or");
        let search_input = input("Search text");
        Self {
            window,
            display,
            goto_input,
            search_input,
            failures: Vec::new(),
        }
    }

    fn click(&self, label: &str) {
        self.press(label);
        settle();
    }

    /// Click, without the draw that follows.
    fn press(&self, label: &str) {
        descendants(&self.window)
            .iter()
            .filter_map(Button::from_dyn_widget)
            .find(|b| b.label() == label)
            .unwrap_or_else(|| panic!("no button {label:?}"))
            .do_callback();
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

    /// The lines whose first row is in view, from the top. The first one
    /// is `None` when the top row is inside a line.
    fn starts_in_view(&self) -> Vec<Option<usize>> {
        let d = &self.display;
        let buffer = d.buffer().expect("the buffer");
        let mut starts = Vec::new();
        for y in (d.y() + 5..d.y() + d.h() - 20).step_by(8) {
            let pos = d.xy_to_position(d.x() + 5, y, PositionType::Cursor);
            if pos == buffer.line_start(pos) {
                let number = buffer.text_range(pos, (pos + 12).min(buffer.length()));
                let number = number.unwrap_or_default();
                let number = number.split('│').next().unwrap_or_default().trim();
                starts.push(number.parse().ok());
            } else if starts.is_empty() {
                starts.push(None);
            }
        }
        starts.dedup();
        starts
    }

    /// The text's last position is in view, on a row not cut by the
    /// window's edge.
    fn end_in_view(&self) -> bool {
        let d = &self.display;
        let (_, y) = d.position_to_xy(d.buffer().expect("the buffer").length());
        y > 0 && y + d.text_size() <= d.y() + d.h()
    }

    /// `line` starts on the first row, or it starts in the text's last
    /// windowful, and still does after the window is drawn again.
    fn check(&mut self, what: &str, line: usize) {
        self.check_drawn(what, &format!("line {line}"), |viewer| {
            let starts = viewer.starts_in_view();
            match starts.iter().position(|s| *s == Some(line)) {
                Some(0) => true,
                Some(_) => viewer.end_in_view(),
                None => false,
            }
        });
    }

    /// The text's end is in view, and `line` too, and still are after the
    /// window is drawn again.
    fn check_end(&mut self, what: &str, line: usize) {
        self.check_drawn(what, &format!("the end, from line {line}"), |viewer| {
            viewer.end_in_view() && viewer.starts_in_view().contains(&Some(line))
        });
    }

    /// Click `button` to find `query`: the cursor is on the match in `line`
    /// and in view, on a row not cut by the window's edge, and still is
    /// after the window is drawn again. `shown` is what the page holds of
    /// the match.
    fn find_match(&mut self, button: &str, query: &str, line: usize, shown: &str) {
        self.search_input.set_value(query);
        self.press(button);
        let d = &self.display;
        let buffer = d.buffer().expect("the buffer");
        let at = d.insert_position();
        if d.position_to_xy(at).1 == 0 {
            // A later draw may find it, after one of the wrong rows.
            let first = format!("{button} {query:?}: not in view at the first draw");
            self.failures.push(first);
        }
        settle();
        let row = buffer.line_text(at);
        let number = row.split('│').next().unwrap_or_default().trim();
        let end = (at + shown.len() as i32).min(buffer.length());
        let text = buffer.text_range(at, end).unwrap_or_default();
        if number != line.to_string() || text != shown {
            self.failures.push(format!(
                "{button} {query:?}: the cursor is on {text:?} in line {number}, not in line {line}"
            ));
        }
        self.check_drawn(
            &format!("{button} {query:?}"),
            &format!("line {line}"),
            |viewer| {
                let d = &viewer.display;
                let (_, y) = d.position_to_xy(at);
                draw::set_font(d.text_font(), d.text_size());
                y > 0 && y + draw::height() <= d.y() + d.h()
            },
        );
    }

    fn check_drawn(&mut self, what: &str, wanted: &str, seen: impl Fn(&Self) -> bool) {
        for drawn in ["", ", drawn again"] {
            if !seen(self) {
                let starts = self.starts_in_view();
                self.failures.push(format!(
                    "{what}{drawn}: {wanted} asked for, {:?} to {:?} in view, the end {}",
                    starts.first().copied().flatten(),
                    starts.last().copied().flatten(),
                    if self.end_in_view() { "too" } else { "not" },
                ));
            }
            self.window.redraw();
            settle();
        }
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
    for _ in 0..3 {
        app::wait_for(0.01).unwrap();
    }
}

/// Open `bytes` in the viewer, drive it with `steps`, and return what went
/// wrong.
fn drive(bytes: &[u8], steps: impl FnOnce(&mut Viewer) + 'static) -> Vec<String> {
    drive_at(14, bytes, steps)
}

/// The same with a text of `size` points.
fn drive_at(size: i32, bytes: &[u8], steps: impl FnOnce(&mut Viewer) + 'static) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rows.txt");
    std::fs::write(&path, bytes).unwrap();
    let failures = Rc::new(RefCell::new(None));
    let seen = failures.clone();
    let mut steps = Some(steps);
    app::add_timeout3(0.2, move |_| {
        let mut viewer = Viewer::find();
        // On a busy machine the first draw can take longer than the timeout,
        // and nothing is laid out before it (T0245).
        for _ in 0..1000 {
            if viewer.display.position_to_xy(0).1 > 0 {
                break;
            }
            app::wait_for(0.01).unwrap();
        }
        settle();
        steps.take().expect("one run")(&mut viewer);
        *seen.borrow_mut() = Some(std::mem::take(&mut viewer.failures));
        viewer.window.hide();
    });
    let opened = show_readonly_viewer(&path, (30, 30, 30), Font::Courier, size);
    assert!(opened.is_none());
    failures.take().expect("the viewer was driven to the end")
}

/// The line holding byte `at` of `bytes`.
fn line_at(bytes: &[u8], at: usize) -> usize {
    1 + bytes[..at].iter().filter(|b| **b == b'\n').count()
}

/// Log lines of about `len` bytes, `total` bytes in all: long words, so a
/// row breaks well before the window's edge.
fn log_lines(len: usize, total: usize) -> Vec<u8> {
    let mut text = String::new();
    let mut n = 0;
    while text.len() < total {
        n += 1;
        let end = text.len() + len;
        write!(text, "{{\"id\":{n}").unwrap();
        while text.len() < end {
            let word = 20 + (n * 7 + text.len()) % 41;
            write!(text, ", \"{}\"", "k".repeat(word)).unwrap();
        }
        text.push_str("}\n");
    }
    text.into_bytes()
}

const PAGE: usize = 1 << 20;

const XK_HOME: u64 = 0xff50;
const XK_PAGE_UP: u64 = 0xff55;
const XK_PAGE_DOWN: u64 = 0xff56;
const XK_END: u64 = 0xff57;

impl Viewer {
    /// A real press of the key `keysym` with `state` held.
    fn key(&self, keysym: u64, state: u32) {
        x11::key(self.window.raw_handle() as u64, keysym, state);
        x11::sync();
        settle();
    }

    /// The position label, up to its first " | ": "Page 1/3".
    fn page(&self) -> String {
        descendants(&self.window)
            .iter()
            .map(|w| w.label())
            .find(|label| label.starts_with("Page ") || label.starts_with("Lines "))
            .and_then(|label| label.split(" | ").next().map(str::to_string))
            .unwrap_or_default()
    }

    fn check_page(&mut self, what: &str, page: &str) {
        let shown = self.page();
        if shown != page {
            self.failures.push(format!("{what}: {shown}, not {page}"));
        }
    }

    /// The first and the last byte in view, in the text shown.
    fn bytes_in_view(&self) -> (i32, i32) {
        let d = &self.display;
        let at = |y| d.xy_to_position(d.x() + 5, y, PositionType::Cursor);
        // The last row not cut by the window's edge.
        draw::set_font(d.text_font(), d.text_size());
        let last_row = at(d.y() + d.h() - 2 * draw::height());
        let end = d.buffer().expect("the buffer").length();
        let last = if self.end_in_view() { end } else { last_row };
        (at(d.y() + 5), last)
    }

    /// Press Page Down or Page Up until the page changes: no row between two
    /// views is left out, and the last one before the page's edge shows it.
    fn read_page(&mut self, down: bool) {
        let (key, what) = if down {
            (XK_PAGE_DOWN, "Page Down")
        } else {
            (XK_PAGE_UP, "Page Up")
        };
        let page = self.page();
        let mut view = self.bytes_in_view();
        for _ in 0..200 {
            self.key(key, 0);
            let next = self.bytes_in_view();
            if self.page() != page {
                let end = self.display.buffer().expect("the buffer").length();
                let at_edge = if down { next.0 == 0 } else { next.1 == end };
                if !at_edge {
                    let row = format!("{what} from {page}: opens at {next:?} of {end}");
                    self.failures.push(row);
                }
                return;
            }
            let skipped = if down {
                next.0 > view.1
            } else {
                next.1 < view.0
            };
            if skipped || next == view {
                let wrong = format!("{what} in {page}: from {view:?} to {next:?}");
                self.failures.push(wrong);
                return;
            }
            view = next;
        }
        self.failures.push(format!("{what}: still {page}"));
    }
}

/// Page Up, Page Down, Ctrl+Home and Ctrl+End, with the focus on the text
/// (T0245).
fn page_keys(failures: &mut Vec<String>) {
    let short = b"0123456789abcde\n".repeat(5 * PAGE / 2 / 16);
    let long_line = [&b"word ".repeat(12_000)[..], b"\n"].concat();
    let mut long_last = log_lines(300, 2 * PAGE);
    long_last.extend(&long_line);
    let files = [
        ("short lines", short),
        ("300 bytes a line", log_lines(300, 5 * PAGE / 2)),
        ("10 KB a line", log_lines(10_000, 5 * PAGE / 2)),
        ("a very long last line", long_last),
    ];
    for (name, bytes) in files {
        let last = line_at(&bytes, bytes.len() - 1);
        // A few windows before the page's end.
        let near_the_end = line_at(&bytes, PAGE - 12_000);
        let wrong = drive(&bytes, move |viewer| {
            viewer.display.take_focus().expect("the focus");
            viewer.key(XK_END, x11::CONTROL_MASK);
            viewer.check_page("Ctrl+End", "Page 3/3");
            viewer.check_drawn(
                "Ctrl+End",
                &format!("the end, line {last}"),
                Viewer::end_in_view,
            );
            viewer.key(XK_HOME, x11::CONTROL_MASK);
            viewer.check_page("Ctrl+Home", "Page 1/3");
            viewer.check("Ctrl+Home", 1);
            viewer.go_to(&near_the_end.to_string());
            viewer.read_page(true);
            viewer.check_page("Page Down", "Page 2/3");
            viewer.read_page(false);
            viewer.check_page("Page Up", "Page 1/3");
            // At the file's two ends there is no page to turn to.
            viewer.key(XK_HOME, x11::CONTROL_MASK);
            viewer.key(XK_PAGE_UP, 0);
            viewer.check_page("Page Up at the file's start", "Page 1/3");
            viewer.check("Page Up at the file's start", 1);
            viewer.key(XK_END, x11::CONTROL_MASK);
            viewer.key(XK_PAGE_DOWN, 0);
            viewer.check_page("Page Down at the file's end", "Page 3/3");
        });
        failures.extend(wrong.iter().map(|w| format!("{name}: {w}")));
    }
    // To the end of a page of very long lines too, where the button shows
    // the start.
    failures.extend(drive(&long_line.repeat(20), |viewer| {
        viewer.click("Next Page  @>");
        viewer.key(XK_PAGE_UP, 0);
        viewer.check_page("Page Up, 60 KB a line", "Page 1/2");
        viewer.check_drawn("Page Up, 60 KB a line", "the end", Viewer::end_in_view);
    }));
}

/// The keys go on from the lines of a range, at both its ends, from a button
/// too, and when they come faster than the window is drawn (T0245).
fn page_keys_from_a_range(failures: &mut Vec<String>) {
    let bytes = b"0123456789abcde\n".repeat(5 * PAGE / 2 / 16);
    failures.extend(drive(&bytes, |viewer| {
        viewer.check_page("At first", "Page 1/3");
        viewer.key(XK_END, x11::CONTROL_MASK);
        viewer.check_page("Ctrl+End, nothing clicked", "Page 3/3");
        viewer.go_to("20000-20040");
        for _ in 0..5 {
            viewer.key(XK_PAGE_DOWN, 0);
        }
        viewer.check_page("Page Down from a range", "Page 1/3");
        let seen = viewer.starts_in_view();
        if !(Some(20_041)..Some(20_300)).contains(&seen[0]) {
            let wrong = format!("Page Down from a range: {seen:?} in view");
            viewer.failures.push(wrong);
        }
        viewer.go_to("20000-20040");
        viewer.key(XK_PAGE_UP, 0);
        viewer.check_page("Page Up from a range", "Page 1/3");
        let seen = viewer.starts_in_view();
        if seen[0] >= Some(19_990) || seen.last() < Some(&Some(19_999)) {
            let wrong = format!("Page Up from a range: {seen:?} in view");
            viewer.failures.push(wrong);
        }
        // Page Up, then Page Down before the window is drawn.
        viewer.go_to("65536");
        viewer.key(XK_PAGE_DOWN, 0);
        viewer.go_to("65536");
        let window = viewer.window.raw_handle() as u64;
        x11::key(window, XK_PAGE_UP, 0);
        x11::key(window, XK_PAGE_DOWN, 0);
        x11::sync();
        settle();
        viewer.check_page("Page Up and Page Down at once", "Page 1/3");
        // The page turns, and one more press before the window is drawn.
        x11::key(window, XK_PAGE_DOWN, 0);
        x11::key(window, XK_PAGE_DOWN, 0);
        x11::sync();
        settle();
        viewer.check_page("Page Down twice at once", "Page 2/3");
        let row = viewer.display.scroll_row();
        if !(2..100).contains(&row) {
            let wrong = format!("Page Down twice at once: at row {row} of the page");
            viewer.failures.push(wrong);
        }
        // From a button.
        let button = descendants(&viewer.window)
            .iter()
            .filter_map(Button::from_dyn_widget)
            .find(|b| b.label() == "Close");
        button.expect("Close").take_focus().expect("the focus");
        viewer.key(XK_HOME, x11::CONTROL_MASK);
        viewer.check_page("Ctrl+Home from a button", "Page 1/3");
        viewer.key(XK_PAGE_DOWN, 0);
        viewer.check_page("Page Down from a button", "Page 1/3");
        if !(2..100).contains(&viewer.display.scroll_row()) {
            viewer
                .failures
                .push("Page Down from a button: no scroll".to_string());
        }
    }));
}

/// In the fields the keys are the field's own: no page turns, and Ctrl+Home
/// and Ctrl+End move in the field (T0245).
fn page_keys_in_the_fields(failures: &mut Vec<String>) {
    let bytes = b"0123456789abcde\n".repeat(5 * PAGE / 2 / 16);
    failures.extend(drive(&bytes, |viewer| {
        viewer.go_to("100000");
        viewer.check_page("Go to Line", "Page 2/3");
        for mut field in [viewer.search_input.clone(), viewer.goto_input.clone()] {
            field.set_value("12345");
            field.take_focus().expect("the focus");
            let row = viewer.display.scroll_row();
            for (key, state, cursor) in [
                (XK_HOME, x11::CONTROL_MASK, 0),
                (XK_END, x11::CONTROL_MASK, 5),
                (XK_PAGE_UP, 0, 5),
                (XK_PAGE_DOWN, 0, 5),
            ] {
                viewer.key(key, state);
                let what = format!("{key:#x} in a field");
                viewer.check_page(&what, "Page 2/3");
                if field.position() != cursor || viewer.display.scroll_row() != row {
                    let wrong = format!(
                        "{what}: at {}, not {cursor}, the text at row {}, not {row}",
                        field.position(),
                        viewer.display.scroll_row()
                    );
                    viewer.failures.push(wrong);
                }
            }
        }
    }));
}

/// Lines of one or two rows, some with a byte that is not UTF-8.
fn short_lines(failures: &mut Vec<String>) {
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
    let page_2 = line_at(&bytes, PAGE);
    failures.extend(drive(&bytes, move |viewer| {
        viewer.scroll(30);
        viewer.go_to("20000-20040");
        viewer.check("a range", 20_000);
        viewer.scroll(12);
        viewer.go_to("300:4000");
        viewer.check("a range after a range", 300);
        for line in [20_000, 777] {
            viewer.go_to(&line.to_string());
            viewer.check("one line", line);
        }
        // Less than a windowful is left after it.
        viewer.go_to("39998");
        viewer.check("one of the last lines", 39_998);
        viewer.go_to("999999999999999999");
        viewer.check("past the end", 40_000);
        // A match already in view does not move.
        viewer.go_to("200");
        viewer.search_input.set_value("row 000210");
        viewer.click("Find");
        viewer.check("Find", 200);
        viewer.go_to("1");
        viewer.scroll(500);
        viewer.click("Next Page  @>");
        viewer.check("the next page", page_2);
    }));
}

/// Lines of several rows each, whose number FLTK only estimates.
fn long_lines(failures: &mut Vec<String>) {
    let bytes = log_lines(300, 5 * PAGE / 2);
    let [page_2, page_3] = [1, 2].map(|page| line_at(&bytes, page * PAGE));
    let last = line_at(&bytes, bytes.len() - 1);
    failures.extend(drive(&bytes, move |viewer| {
        for line in [page_2 / 2, (page_2 + page_3) / 2, 1, page_2 - 1, last] {
            viewer.go_to(&line.to_string());
            viewer.check("300 bytes a line", line);
        }
        for page in [page_3, page_2] {
            viewer.click("@<  Prev Page");
            viewer.check_end("Prev Page", page - 1);
        }
    }));
}

/// A first line of 200 KB, then log lines, the last without a newline.
fn a_very_long_first_line(failures: &mut Vec<String>) {
    let mut bytes = b"word ".repeat(40_000);
    bytes.push(b'\n');
    bytes.extend(log_lines(300, PAGE));
    bytes.pop();
    let last = line_at(&bytes, bytes.len());
    failures.extend(drive(&bytes, move |viewer| {
        for line in [500, 2] {
            viewer.go_to(&line.to_string());
            viewer.check("after a 200 KB line", line);
        }
        viewer.go_to(&last.to_string());
        viewer.check("a last line without a newline", last);
        // The page's end would take seconds to find in a long line.
        viewer.click("@<  Prev Page");
        viewer.check("Prev Page to a page with a very long line", 1);
    }));
}

/// A file that ends where a page does, and the lines past its end.
fn whole_pages(failures: &mut Vec<String>) {
    let bytes = b"0123456789abcde\n".repeat(2 * PAGE / 16);
    failures.extend(drive(&bytes, |viewer| {
        viewer.go_to("999999");
        viewer.check("past the end of whole pages", 2 * PAGE / 16);
    }));
}

/// Find in a Latin-1 file, a letter that is not UTF-8 in each line (T0244).
fn find_in_latin1(failures: &mut Vec<String>) {
    let mut bytes = Vec::new();
    for n in 1..=100_000 {
        bytes.extend(b"caf\xe9 row ");
        bytes.extend(format!("{n}\n").bytes());
    }
    failures.extend(drive(&bytes, |viewer| {
        viewer.find_match("Find", "row 20000", 20_000, "row 20000");
        viewer.find_match("@>", "row 90000", 90_000, "row 90000");
        viewer.find_match("@<", "row 60000", 60_000, "row 60000");
        // On the page shown, far above: its line is the first one in view.
        viewer.find_match("@<", "row 58000", 58_000, "row 58000");
        let top = viewer.starts_in_view().first().copied().flatten();
        if top != Some(58_000) {
            let other = format!("a match out of view: line {top:?} is at the top, not 58000");
            viewer.failures.push(other);
        }
        // In view: the text does not move.
        let row = viewer.display.scroll_row();
        viewer.find_match("@>", "row 58003", 58_003, "row 58003");
        let now = viewer.display.scroll_row();
        if now != row {
            let moved = format!("a match in view: scrolled from {row} to {now}");
            viewer.failures.push(moved);
        }
    }));
}

/// A match that begins on one page and ends on the next, which begins
/// inside a character.
fn find_across_pages(failures: &mut Vec<String>) {
    let mut bytes = b"0123456789abcde\n".repeat(3 * PAGE / 16);
    let euro = "\u{20ac}\u{20ac}\u{20ac}\u{20ac}\u{20ac}\u{20ac}\u{20ac}\u{20ac}\u{20ac}\u{20ac}";
    // Page 2 begins at the second byte of the second one.
    bytes[PAGE - 4..PAGE - 4 + euro.len()].copy_from_slice(euro.as_bytes());
    bytes[PAGE + 200..PAGE + 206].copy_from_slice(b"needle");
    let line = line_at(&bytes, PAGE - 4);
    let needle = line_at(&bytes, PAGE + 200);
    failures.extend(drive(&bytes, move |viewer| {
        viewer.find_match("Find", "\u{20ac}\u{20ac}\u{20ac}", line, "\u{20ac}");
        viewer.find_match("@>", "needle", needle, "needle");
        viewer.find_match(
            "@<",
            "\u{20ac}\u{20ac}\u{20ac}",
            line,
            "\u{20ac}\u{20ac}\u{20ac}",
        );
        // On another page, where the text in view has other lines.
        viewer.go_to("1");
        viewer.find_match("Find", "needle", needle, "needle");
    }));
}

/// Find Previous and Find Next go from the match the cursor is on, to the
/// one that ends where it begins and back: none is skipped, none found twice.
fn find_from_match_to_match(failures: &mut Vec<String>) {
    let mut bytes = b"0123456789abcde\n".repeat(1000);
    let at = |line: usize| (line - 1) * 16;
    // Two more than looked for: with none left, a message would wait.
    for line in [20, 50, 100, 300, 500] {
        bytes[at(line)..at(line) + 6].copy_from_slice(b"needle");
    }
    // Two that touch, in line 300.
    bytes[at(300) + 6..at(300) + 12].copy_from_slice(b"needle");
    failures.extend(drive(&bytes, move |viewer| {
        for (button, line, column) in [
            ("Find", 20, 0),
            ("@>", 50, 0),
            ("@>", 100, 0),
            ("@>", 300, 0),
            ("@>", 300, 6),
            ("@>", 500, 0),
            ("@<", 300, 6),
            ("@<", 300, 0),
            ("@<", 100, 0),
            ("@>", 300, 0),
        ] {
            viewer.find_match(button, "needle", line, "needle");
            let d = &viewer.display;
            let start = d
                .buffer()
                .expect("the buffer")
                .line_start(d.insert_position());
            // After the line's number, four digits, and "│ ".
            let found = d.insert_position() - start - 8;
            if found != column {
                let other = format!("{button}: the match at {found} of line {line}, not {column}");
                viewer.failures.push(other);
            }
        }
    }));
}

/// Find in lines of several rows, whose number FLTK only estimates, and far
/// along a very long line, in letters of two bytes too.
fn find_in_long_lines(failures: &mut Vec<String>) {
    let bytes = log_lines(300, 5 * PAGE / 2);
    failures.extend(drive(&bytes, |viewer| {
        for (button, n) in [("Find", 1713), ("@>", 3000), ("@>", 8000), ("@<", 5000)] {
            let query = format!("{{\"id\":{n},");
            viewer.find_match(button, &query, n, &query);
        }
    }));
    for word in [&b"word "[..], b"caf\xe9 ", "\u{434}\u{430} ".as_bytes()] {
        let mut bytes = log_lines(300, PAGE / 4);
        let line = line_at(&bytes, bytes.len());
        for part in ["one", "two", "three"] {
            bytes.extend(word.repeat(20_000));
            bytes.extend(format!("needle {part} ").bytes());
        }
        bytes.push(b'\n');
        bytes.extend(log_lines(300, PAGE / 4));
        failures.extend(drive(&bytes, move |viewer| {
            for (button, part) in [("Find", "one"), ("@>", "three"), ("@<", "two")] {
                let query = format!("needle {part}");
                viewer.find_match(button, &query, line, &query);
            }
        }));
    }
}

/// Find near the end of a very long line with few lines after it: FLTK goes
/// there by counting back from its estimate of the text's end.
fn find_near_the_end(failures: &mut Vec<String>) {
    let mut bytes = b"word ".repeat(34_000);
    let needles = ["one", "two", "three"];
    for needle in needles {
        bytes.extend(b"word ".repeat(2_000));
        bytes.extend(format!("needle {needle} ").bytes());
    }
    // A word a row, where FLTK's estimate has a row full.
    let long_words = format!("\n{}", format!("{} ", "k".repeat(60)).repeat(5));
    bytes.extend(long_words.repeat(200).bytes());
    failures.extend(drive(&bytes, move |viewer| {
        for needle in needles {
            // From the page's start each time.
            viewer.go_to("1");
            let query = format!("needle {needle}");
            viewer.find_match("Find", &query, 1, &query);
        }
    }));
}

/// Find in long records of long words: where the window's last whole row
/// breaks inside a word, FLTK scrolls by no row to a match on the cut row
/// after it. Which records break there depends on the font, so a match is
/// looked for in many, at two sizes.
fn find_on_the_cut_row(failures: &mut Vec<String>) {
    let letters = "0123456789abcdefABCDEFghijklmnopqrstuvwxyz";
    let mut text = String::new();
    for n in 0..12 * 40 {
        let token: String = letters
            .chars()
            .cycle()
            .skip(n * 7 % 40)
            .take(150 + n * 11 % 97)
            .collect();
        let end = if n % 40 == 39 { "}\n" } else { ", " };
        write!(text, "\"key{n:04}\": {{\"token\": \"{token}\"}}{end}").unwrap();
    }
    for size in [14, 33] {
        failures.extend(drive_at(size, text.as_bytes(), |viewer| {
            for record in 0..12 {
                // From the page's start each time.
                viewer.go_to("1");
                // Farther in the record than a windowful.
                let query = format!("key{:04}", record * 40 + 30);
                viewer.find_match("Find", &query, 1 + record, &query);
            }
            // A few rows into its record, which is on the first row.
            viewer.go_to("1");
            viewer.find_match("Find", "key0162", 5, "key0162");
            let top = viewer.starts_in_view().first().copied().flatten();
            if top != Some(5) {
                let other = format!("a match in a long line: line {top:?} is at the top, not 5");
                viewer.failures.push(other);
            }
        }));
    }
}

/// The X errors FLTK's calls made: it only prints them.
static X_ERRORS: AtomicUsize = AtomicUsize::new(0);

extern "C" fn count_x_error(_display: *mut c_void, _event: *mut c_void) -> c_int {
    X_ERRORS.fetch_add(1, Ordering::Relaxed);
    0
}

unsafe extern "C" {
    // Xlib, which FLTK links.
    fn XSetErrorHandler(
        handler: Option<extern "C" fn(*mut c_void, *mut c_void) -> c_int>,
    ) -> *const c_void;
}

/// FLTK's own zoom (Ctrl+-) below 100 %, which makes a 1x1 offscreen 0x0.
fn zoomed_out(failures: &mut Vec<String>) {
    // SAFETY: the display is open, and the handler matches Xlib's type.
    unsafe { XSetErrorHandler(Some(count_x_error)) };
    app::set_screen_scale(0, 0.5);
    failures.extend(drive(&log_lines(300, PAGE), |viewer| {
        viewer.go_to("1713");
        viewer.check("at 50 %", 1713);
    }));
    app::set_screen_scale(0, 1.0);
    let errors = X_ERRORS.load(Ordering::Relaxed);
    if errors > 0 {
        failures.push(format!("at 50 %: {errors} X errors"));
    }
}

#[test]
fn the_line_asked_for_is_in_view() {
    if !display_available() {
        return;
    }
    let mut failures = Vec::new();
    page_keys(&mut failures);
    page_keys_from_a_range(&mut failures);
    page_keys_in_the_fields(&mut failures);
    short_lines(&mut failures);
    long_lines(&mut failures);
    a_very_long_first_line(&mut failures);
    whole_pages(&mut failures);
    find_in_latin1(&mut failures);
    find_across_pages(&mut failures);
    find_in_long_lines(&mut failures);
    find_near_the_end(&mut failures);
    find_on_the_cut_row(&mut failures);
    find_from_match_to_match(&mut failures);
    zoomed_out(&mut failures);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
