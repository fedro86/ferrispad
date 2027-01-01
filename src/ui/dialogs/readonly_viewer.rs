//! Read-only viewer for files too large to edit.
//!
//! Uses memory-mapped file access to view files larger than 1.8GB
//! without loading them entirely into memory. Supports navigation
//! by page, line number, and search.

use fltk::{
    app, draw,
    enums::{Align, CallbackTrigger, Damage, Event, Font, FrameType, Key, Shortcut},
    frame::Frame,
    group::Flex,
    prelude::*,
    text::{TextBuffer, TextDisplay, WrapMode},
    window::Window,
};
use memmap2::Mmap;
use std::cell::RefCell;
use std::fs::File;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

use super::{DialogTheme, SCROLLBAR_SIZE, show_themed_message};
use crate::app::services::file_size::format_size;
use crate::app::services::viewer_lines::{last_line, line_at, line_offset, whole_lines};
use crate::ui::scrollbar::{style_scrollbars, text_display_vscroll_value};

/// Size of each page in bytes (1MB chunks for smooth scrolling)
const PAGE_SIZE: usize = 1024 * 1024;

/// A page with a longer line (in bytes) opens at its start on Prev Page
/// too: FLTK wraps a line again from its start for each row it steps back,
/// so the page's end took about 0.03 s more than its start with 10 KB
/// lines, 0.2 s more with 30 KB lines and 7 s more with one line (T0240).
const LONG_LINE: usize = 16 * 1024;

/// Shared state for the viewer
struct ViewerState {
    mmap: Mmap,
    file_size: usize,
    total_pages: usize,
    current_page: usize,
    /// The bytes of the match found last, where the next search starts;
    /// empty, at the file's start, before the first one (T0244).
    current_match: Range<usize>,
    /// First line number of the currently displayed content (1-based)
    current_start_line: usize,
    /// Its last line number: the line holding its last byte (T0210).
    current_end_line: usize,
    /// The bytes shown: a page, or the whole lines of a range. Its first
    /// byte is on `current_start_line`, so the next page's line is counted
    /// from there (T0214). Open widens it to whole lines (T0210).
    current_span: (usize, usize),
    /// Width of the line-number prefix (digits + separator) for current page
    current_prefix_width: usize,
    /// A text was loaded and may not be laid out yet: until it is, FLTK's rows
    /// and scrollbar can still be the old text's (T0245).
    just_loaded: bool,
}

impl ViewerState {
    fn new(mmap: Mmap, file_size: usize) -> Self {
        let total_pages = file_size.div_ceil(PAGE_SIZE);
        Self {
            mmap,
            file_size,
            total_pages,
            current_page: 0,
            current_match: 0..0,
            current_start_line: 1,
            current_end_line: 1,
            current_span: (0, 0),
            current_prefix_width: 0,
            just_loaded: false,
        }
    }

    fn load_current_page(&mut self, view: View, display: &mut TextDisplay, pos_label: &mut Frame) {
        let Some((start, end)) = self.select_current_page() else {
            return;
        };
        let (start_line, end_line) = (self.current_start_line, self.current_end_line);

        // Get the slice from memory map
        let slice = &self.mmap[start..end];

        // Convert to string (lossy for binary files): shown only, never
        // saved (Open reads whole lines again, T0210).
        let text = String::from_utf8_lossy(slice);

        // Prepend real line numbers to each line
        let prefixed = Self::prepend_line_numbers(&text, start_line, end_line);
        show_text(display, &prefixed, view);
        self.just_loaded = true;

        pos_label.set_label(&format!(
            "Page {}/{} | Lines {}-{}{}",
            self.current_page + 1,
            self.total_pages,
            start_line,
            end_line,
            page_line_ending_label(&self.mmap, start, end),
        ));
    }

    /// Make `current_page` the bytes shown: its span, and its first and
    /// last line, counted from the bytes shown before (T0214). Returns the
    /// span, or `None` past the file's end.
    fn select_current_page(&mut self) -> Option<(usize, usize)> {
        let start = self.current_page * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(self.file_size);
        if start >= self.file_size {
            return None;
        }
        let known = (self.current_span.0, self.current_start_line);
        self.current_start_line = line_at(&self.mmap, start, known);
        self.current_end_line = last_line(&self.mmap, start, end, self.current_start_line);
        self.current_span = (start, end);
        self.current_prefix_width = Self::line_number_prefix_width(self.current_end_line);
        Some(self.current_span)
    }

    /// Show `page` from its start.
    fn go_to_page(&mut self, page: usize, display: &mut TextDisplay, pos_label: &mut Frame) {
        if page < self.total_pages {
            self.current_page = page;
            self.load_current_page(View::Start, display, pos_label);
        }
    }

    /// Show the page before at its end, so that reading backwards goes on
    /// just above. A page with a `LONG_LINE` opens at its start. From a range,
    /// as Page Up: the lines before it.
    fn prev_page(&mut self, display: &mut TextDisplay, pos_label: &mut Frame) {
        let start = self.current_span.0;
        if !start.is_multiple_of(PAGE_SIZE) {
            self.read_back(display, pos_label);
        } else if start > 0 {
            self.current_page = start / PAGE_SIZE - 1;
            self.load_current_page(View::QuickEnd, display, pos_label);
        }
    }

    /// The next page, or from a range the lines after it, as Page Down.
    fn next_page(&mut self, display: &mut TextDisplay, pos_label: &mut Frame) {
        if self.current_span.1 < self.file_size {
            self.read_on(display, pos_label);
        }
    }

    /// Go on from the end of the bytes shown, at the next page or at the line
    /// after a range.
    fn read_on(&mut self, display: &mut TextDisplay, pos_label: &mut Frame) {
        let end = self.current_span.1;
        if end.is_multiple_of(PAGE_SIZE) {
            self.go_to_page(end / PAGE_SIZE, display, pos_label);
        } else {
            self.go_to_line(self.current_end_line + 1, display, pos_label);
        }
    }

    /// Go on just above the start of the bytes shown, at the end of the page
    /// before, or at the line before a range.
    fn read_back(&mut self, display: &mut TextDisplay, pos_label: &mut Frame) {
        let start = self.current_span.0;
        self.current_page = (start - 1) / PAGE_SIZE;
        let page_start = self.current_page * PAGE_SIZE;
        let view = if start.is_multiple_of(PAGE_SIZE) {
            View::End
        } else {
            // The newline before the range.
            self.select_current_page();
            let page = &self.mmap[page_start..start];
            let at = shown_position(page, page.len() - 1, self.current_prefix_width);
            View::UpTo(at as i32)
        };
        self.load_current_page(view, display, pos_label);
    }

    /// The keys that turn the page (T0245). True when `key` did; the others,
    /// and Page Up and Page Down inside the page, are FLTK's, which scrolls.
    /// FLTK handles all the presses of a held key before it draws, so one with
    /// nothing left to do must not load or lay out a page.
    fn page_key(&mut self, key: Key, display: &mut TextDisplay, pos_label: &mut Frame) -> bool {
        // Unless a draw did it since.
        if std::mem::take(&mut self.just_loaded) && display.damage() {
            lay_out(display);
        }
        let ctrl = app::event_state().contains(Shortcut::Ctrl);
        match key {
            Key::PageDown if self.current_span.1 < self.file_size && at_end(display) => {
                self.read_on(display, pos_label);
                true
            }
            Key::PageUp if self.current_span.0 > 0 && at_start(display) => {
                self.read_back(display, pos_label);
                true
            }
            Key::Home if ctrl => {
                if !self.shows(0, 0, display) {
                    self.go_to_page(0, display, pos_label);
                }
                true
            }
            Key::End if ctrl => {
                let last = self.total_pages - 1;
                if !self.shows(last, text_end(display), display) {
                    self.current_page = last;
                    self.load_current_page(View::End, display, pos_label);
                }
                true
            }
            _ => false,
        }
    }

    /// Whether the whole of `page` is loaded, with `position` in view and no
    /// scroll waiting.
    fn shows(&self, page: usize, position: i32, display: &TextDisplay) -> bool {
        let start = page * PAGE_SIZE;
        self.current_span == (start, (start + PAGE_SIZE).min(self.file_size))
            && no_scroll_waits(display)
            && in_view(display, position)
    }

    fn go_to_line(&mut self, target_line: usize, display: &mut TextDisplay, pos_label: &mut Frame) {
        if target_line == 0 {
            return;
        }
        let byte_offset = line_offset(&self.mmap, target_line);
        // Past the end: the last page, on its last line.
        self.current_page = (byte_offset / PAGE_SIZE).min(self.total_pages - 1);
        self.select_current_page();
        let line = target_line.min(self.current_end_line);
        let row = line.saturating_sub(self.current_start_line) + 1;
        self.load_current_page(View::Line(row as i32), display, pos_label);
    }

    /// What the Open button hands to the editor: the whole lines shown,
    /// read again as Open Lines reads them (T0210). Their ends are searched
    /// here, once, and not at every page turn: a line can be as long as the
    /// file (T0214).
    fn open_request(&self) -> ViewerOpenRequest {
        let (start, end) = whole_lines(&self.mmap, self.current_span.0, self.current_span.1);
        ViewerOpenRequest {
            first: self.current_start_line,
            last: self.current_end_line,
            len: (end - start) as u64,
        }
    }

    /// Load a specific line range into the display (for chunk-based viewing)
    fn load_line_range(
        &mut self,
        start_line: usize,
        end_line: usize,
        display: &mut TextDisplay,
        pos_label: &mut Frame,
    ) {
        let Some(end_line) = self.select_lines(start_line, end_line) else {
            return;
        };
        let (start_offset, end_offset) = self.current_span;
        let text = String::from_utf8_lossy(&self.mmap[start_offset..end_offset]);

        // Prepend real line numbers
        let prefixed = Self::prepend_line_numbers(&text, start_line, end_line);
        show_text(display, &prefixed, View::Start);
        self.just_loaded = true;

        pos_label.set_label(&self.range_label(start_line, end_line));
    }

    /// The position label for lines `start_line..=end_line` shown by Go to
    /// Line: the lines, then the line ending of their bytes (T0220).
    fn range_label(&self, start_line: usize, end_line: usize) -> String {
        let (start, end) = self.current_span;
        format!(
            "Lines {}-{}{}",
            start_line,
            end_line,
            page_line_ending_label(&self.mmap, start, end),
        )
    }

    /// Make lines `start_line..=end_line` the ones shown: their byte span,
    /// their first and last line (at most the file's last), and the page
    /// holding their start. Returns the last line shown, or `None` when
    /// there is nothing to show (no such line, or a reversed range).
    fn select_lines(&mut self, start_line: usize, end_line: usize) -> Option<usize> {
        if start_line == 0 || end_line < start_line {
            return None;
        }

        let start_offset = line_offset(&self.mmap, start_line);
        if start_offset >= self.file_size {
            return None;
        }

        // From the first line on, so its search is not done twice (T0214).
        let lines = (end_line - start_line).saturating_add(2); // Include end line
        let end_offset = start_offset + line_offset(&self.mmap[start_offset..], lines);
        // A range past the file's end stops at its last line, the line
        // holding the span's last byte (ferrispad-a0's review): Open gives
        // that line last, and the tab's name says so.
        let end_line = end_line.min(last_line(&self.mmap, start_offset, end_offset, start_line));
        self.current_start_line = start_line;
        self.current_end_line = end_line;
        self.current_span = (start_offset, end_offset);
        self.current_prefix_width = Self::line_number_prefix_width(end_line);
        // Update current page to match start
        self.current_page = start_offset / PAGE_SIZE;
        Some(end_line)
    }

    fn search(
        &mut self,
        query: &str,
        from_start: bool,
        pos_label: &mut Frame,
        display: &mut TextDisplay,
    ) -> bool {
        if query.is_empty() {
            return false;
        }

        let query_bytes = query.as_bytes();
        let search_start = if from_start {
            0
        } else {
            self.current_match.end
        };

        if search_start >= self.file_size {
            return false;
        }

        // Simple byte search
        let slice = &self.mmap[search_start..];
        if let Some(rel_pos) = slice
            .windows(query_bytes.len())
            .position(|w| w == query_bytes)
        {
            let found = search_start + rel_pos;
            self.show_match(found..found + query_bytes.len(), display, pos_label);
            return true;
        }
        false
    }

    fn search_backward(
        &mut self,
        query: &str,
        pos_label: &mut Frame,
        display: &mut TextDisplay,
    ) -> bool {
        if query.is_empty() {
            return false;
        }

        let query_bytes = query.as_bytes();
        // Find the LAST occurrence before the current match by scanning backward
        let slice = &self.mmap[..self.current_match.start];
        if let Some(found) = slice
            .windows(query_bytes.len())
            .rposition(|w| w == query_bytes)
        {
            self.show_match(found..found + query_bytes.len(), display, pos_label);
            return true;
        }
        false
    }

    /// Put the cursor on `found`, the match at these bytes of the file, and
    /// bring it into view: a match in view does not move (T0244).
    fn show_match(
        &mut self,
        found: Range<usize>,
        display: &mut TextDisplay,
        pos_label: &mut Frame,
    ) {
        let shown = self.current_span;
        self.current_page = found.start / PAGE_SIZE;
        let Some((start, end)) = self.select_current_page() else {
            return;
        };
        let page = &self.mmap[start..end];
        let at = shown_position(page, found.start - start, self.current_prefix_width) as i32;
        if shown != (start, end) || display.position_to_xy(at).1 == 0 {
            let row = line_at(&self.mmap, found.start, (start, 1));
            self.load_current_page(View::Line(row as i32), display, pos_label);
        }
        show_cursor_at(display, at);
        self.current_match = found;
    }

    /// Calculate the byte width of a line-number prefix for a given max line number.
    /// Format: "{number}│ " where number is right-aligned to the width of max_line.
    fn line_number_prefix_width(max_line: usize) -> usize {
        let digits = if max_line == 0 {
            1
        } else {
            ((max_line as f64).log10().floor() as usize) + 1
        };
        // digits + "│ " (│ is 3 bytes in UTF-8, space is 1)
        digits + 4
    }

    /// Prepend line numbers to each line of text.
    /// Returns a new string with "NNNNN│ " prefixed to each line.
    fn prepend_line_numbers(text: &str, start_line: usize, end_line: usize) -> String {
        let digits = if end_line == 0 {
            1
        } else {
            ((end_line as f64).log10().floor() as usize) + 1
        };

        let lines: Vec<&str> = text.split('\n').collect();
        let mut result = String::with_capacity(text.len() + lines.len() * (digits + 4));

        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                result.push('\n');
            }
            let line_num = start_line + i;
            // Right-align the line number, then box-drawing separator
            result.push_str(&format!("{:>width$}│ ", line_num, width = digits));
            result.push_str(line);
        }

        result
    }
}

/// Where byte `at` of `page`, the first byte of a character, is in the text
/// shown for the page: after the line-number prefixes, `prefix_width` bytes
/// each, of its line and of the lines before, and with U+FFFD, three bytes,
/// for each sequence that is not UTF-8, as `from_utf8_lossy` has it (T0244).
fn shown_position(page: &[u8], at: usize, prefix_width: usize) -> usize {
    let before = &page[..at];
    let newlines = before.iter().filter(|b| **b == b'\n').count();
    let text: usize = before
        .utf8_chunks()
        .map(|chunk| match chunk.invalid() {
            [] => chunk.valid().len(),
            _ => chunk.valid().len() + char::REPLACEMENT_CHARACTER.len_utf8(),
        })
        .sum();
    text + (newlines + 1) * prefix_width
}

/// What a new text shows first (T0240).
#[derive(Clone, Copy)]
enum View {
    /// Its first row.
    Start,
    /// Its last windowful, with the cursor at its end.
    End,
    /// The windowful whose last row holds this position, with the cursor at
    /// it, or the first one when it is in that.
    UpTo(i32),
    /// Its last windowful, or its first row when it holds a `LONG_LINE`.
    QuickEnd,
    /// This line of the text (1-based) on the first row, or the last
    /// windowful when less than one is left from there.
    Line(i32),
}

/// Show `text` in the viewer's `display`, scrolled to `view`. When a wrapped
/// text is replaced, FLTK wraps both the old and the new one to count their
/// lines, a few hundred ms for a page of short lines. So the text is
/// replaced unwrapped, and wrapped once (T0214).
///
/// In a wrapped text over 16 KB FLTK only estimates the number of a row, so
/// a line cannot be scrolled to by its row (T0240). Unwrapped, a row is a
/// line and its number is exact. So the display is scrolled to the line
/// among blank ones, quick to lay out. FLTK keeps the line's number when the
/// text replaces them, and its first character when the text is wrapped.
fn show_text(display: &mut TextDisplay, text: &str, view: View) {
    let view = match view {
        View::Line(..=1) => View::Start,
        View::QuickEnd if text.split('\n').any(|line| line.len() > LONG_LINE) => View::Start,
        view => view,
    };
    display.wrap_mode(WrapMode::None, 0);
    if let Some(mut buffer) = display.buffer() {
        if let View::Line(line) = view {
            // A windowful after the line: FLTK shows no empty rows.
            let blank = line as usize + display.h().max(0) as usize;
            buffer.set_text(&"\n".repeat(blank));
            display.scroll(line, 0);
            lay_out(display);
            // FLTK counts no last line without its newline.
            buffer.set_text(&format!("{text}\n"));
            buffer.remove(text.len() as i32, buffer.length());
        } else {
            buffer.set_text(text);
        }
    }
    display.wrap_mode(WrapMode::AtBounds, 0);
    match view {
        View::Start => display.scroll(1, 0),
        View::QuickEnd => show_end(display),
        View::End | View::UpTo(_) => {
            // By the cursor: quicker than `show_end` in a very long line. FLTK
            // stops with it on the last row when it comes from above.
            lay_out(display);
            let end = text.len() as i32;
            show_cursor_at(display, if let View::UpTo(at) = view { at } else { end });
        }
        View::Line(_) => {
            hold_first_row(display);
            let row = display.scroll_row();
            lay_out(display);
            if display.scroll_row() < row {
                // Less than a windowful was left: FLTK scrolled up to fill
                // it, by an estimate that can put the line below it. Laid out
                // for Find, which looks where its match is.
                show_end(display);
                lay_out(display);
            }
        }
    }
}

/// Show the text's last windowful. FLTK first goes to its estimate of the
/// end, and counts the rows near it; the second scroll, at the next draw,
/// goes by that count.
fn show_end(display: &mut TextDisplay) {
    display.scroll(i32::MAX, 0);
    lay_out(display);
    display.scroll(i32::MAX, 0);
}

/// The position of the text's end.
fn text_end(display: &TextDisplay) -> i32 {
    display.buffer().map_or(0, |buffer| buffer.length())
}

/// Whether the text's end is in view, on a row not cut by the window's edge.
fn at_end(display: &mut TextDisplay) -> bool {
    in_view_laid_out(display, text_end(display))
}

/// Whether the text's first row is in view.
fn at_start(display: &mut TextDisplay) -> bool {
    in_view_laid_out(display, 0)
}

/// Whether `position` is in view, also after a scroll not drawn yet: keys that
/// are held down come faster than the window is drawn (T0245).
fn in_view_laid_out(display: &mut TextDisplay, position: i32) -> bool {
    in_view(display, position)
        && (no_scroll_waits(display) || {
            lay_out(display);
            in_view(display, position)
        })
}

/// Whether the rows in view are the ones the scrollbar is at: FLTK moves the
/// scrollbar at once, and the rows at the next draw.
fn no_scroll_waits(display: &TextDisplay) -> bool {
    text_display_vscroll_value(display) as i32 == display.scroll_row()
}

/// Whether `position` is on a row in view, not cut by the window's edge.
fn in_view(display: &TextDisplay, position: i32) -> bool {
    let (_, y) = display.position_to_xy(position);
    draw::set_font(display.text_font(), display.text_size());
    y > 0 && y + draw::height() <= display.y() + display.h()
}

/// Keep the first row in view after `wrap_mode`, which estimates its number
/// anew, as each draw does: when the number to scroll to is another, the
/// draw scrolls by the difference.
fn hold_first_row(display: &mut TextDisplay) {
    display.scroll(display.scroll_row(), 0);
}

/// Put the cursor at `position`, and scroll until it is on a row in view, not
/// cut by the window's edge (T0244). Nothing is laid out when it already is.
/// FLTK scrolls to a row out of view, but it can stop with it cut on the last
/// row, or, near the end of a very long line, miss it: it counts back from the
/// text's end, by an estimate. From nearer, the next scroll finds it.
fn show_cursor_at(display: &mut TextDisplay, position: i32) {
    display.set_insert_position(position);
    for _ in 0..4 {
        let (_, y) = display.position_to_xy(position);
        draw::set_font(display.text_font(), display.text_size());
        if y == 0 {
            display.show_insert_position();
        } else if y + draw::height() > display.y() + display.h() {
            display.scroll(display.scroll_row() + 1, 0);
        } else {
            break;
        }
        lay_out(display);
    }
}

/// Scroll `display` now, as its next draw would, without a trace on the
/// screen: FLTK lays a text out only when it draws it. The offscreen is 2x2
/// because FLTK's zoom shrinks it, to no less than half: 1x1 would be 0x0.
fn lay_out(display: &mut TextDisplay) {
    if let (Some(parent), Some(offscreen)) = (display.parent(), draw::Offscreen::new(2, 2)) {
        offscreen.begin();
        // Not `Damage::All`: that lays the text out twice, and the second
        // time from another estimate.
        display.clear_damage();
        display.set_damage_type(Damage::Child);
        parent.update_child(display);
        offscreen.end();
    }
    display.redraw();
}

/// Data returned when the user clicks "Open" in the read-only viewer: the
/// whole lines shown, which the editor reads again as Open Lines does
/// (T0210).
#[derive(Debug, Clone, Copy)]
pub struct ViewerOpenRequest {
    /// The first line shown (1-based).
    pub first: usize,
    /// The last line shown.
    pub last: usize,
    /// The bytes of those whole lines: more than the editor can hold is
    /// refused before it is read.
    pub len: u64,
}

/// The read-only viewer's window and widgets, built but not shown (a seam
/// for the layout tests). The text and the position label stay empty until
/// a page is loaded.
pub struct ReadonlyViewerUi {
    pub window: Window,
    pub buffer: TextBuffer,
    pub display: TextDisplay,
    pub page_input: fltk::input::Input,
    pub page_btn: fltk::button::Button,
    pub goto_input: fltk::input::Input,
    pub goto_btn: fltk::button::Button,
    pub search_input: fltk::input::Input,
    pub search_btn: fltk::button::Button,
    pub search_prev_btn: fltk::button::Button,
    pub search_next_btn: fltk::button::Button,
    pub position_label: Frame,
    pub prev_btn: fltk::button::Button,
    pub next_btn: fltk::button::Button,
    pub open_btn: fltk::button::Button,
    pub close_btn: fltk::button::Button,
}

/// Build the read-only viewer for `filename` of `file_size` bytes, its text
/// in `code_font` at `code_font_size`.
pub fn build_readonly_viewer(
    theme: &DialogTheme,
    filename: &str,
    file_size: usize,
    code_font: Font,
    code_font_size: i32,
) -> ReadonlyViewerUi {
    let title = format!("{} (Read-Only Viewer)", filename);
    // Built top-level even if another group is current (T0058).
    let top_level = super::TopLevelScope::new();
    // Button widths measured from their labels (T0110), never below the old
    // fixed widths; the spacers in each row give up the difference. Buttons
    // use FLTK's default label size.
    let button_w =
        |labels: &[&str], old: i32| super::max_label_width(labels, app::font_size()).max(old);
    let page_btn_w = button_w(&["Go to Page"], 90);
    let goto_btn_w = button_w(&["Go to Line"], 80);
    let page_nav_w = button_w(&["@<  Prev Page", "Next Page  @>"], 110);

    let mut window = Window::new(100, 100, 900, 700, None);
    window.set_label(&title);
    window.set_color(theme.bg);

    let mut main_flex = Flex::new(5, 5, 890, 690, None);
    main_flex.set_type(fltk::group::FlexType::Column);
    main_flex.set_spacing(5);

    // Top toolbar (navigation + search — page prev/next moved to bottom)
    let mut toolbar = Flex::default();
    toolbar.set_type(fltk::group::FlexType::Row);
    toolbar.set_spacing(5);

    let mut page_input = theme.input();
    page_input.set_tooltip("Page number (e.g., 5)");
    toolbar.fixed(&page_input, 60);

    let page_btn = theme.button().with_label("Go to Page");
    toolbar.fixed(&page_btn, page_btn_w);

    let mut spacer_page = Frame::default();
    spacer_page.set_frame(FrameType::FlatBox);
    spacer_page.set_color(theme.bg);

    let mut goto_input = theme.input();
    goto_input.set_tooltip("Line number or range (e.g., 100 or 100-200)");
    toolbar.fixed(&goto_input, 100);

    let goto_btn = theme.button().with_label("Go to Line");
    toolbar.fixed(&goto_btn, goto_btn_w);

    let mut spacer2 = Frame::default();
    spacer2.set_frame(FrameType::FlatBox);
    spacer2.set_color(theme.bg);

    let mut search_input = theme.input();
    search_input.set_tooltip("Search text");
    toolbar.fixed(&search_input, 150);

    let mut search_btn = theme.button().with_label("Find");
    search_btn.set_tooltip("Find from start");
    toolbar.fixed(&search_btn, 60);

    let mut search_prev_btn = theme.button().with_label("@<");
    search_prev_btn.set_tooltip("Find previous (Shift+F3)");
    toolbar.fixed(&search_prev_btn, 30);

    let mut search_next_btn = theme.button().with_label("@>");
    search_next_btn.set_tooltip("Find next (F3)");
    toolbar.fixed(&search_next_btn, 30);

    toolbar.end();
    main_flex.fixed(&toolbar, 30);

    // Text display area with line numbers
    let mut display = theme.text_display();
    let buffer = TextBuffer::default();
    display.set_buffer(buffer.clone());
    display.set_text_font(code_font);
    display.set_text_size(code_font_size.clamp(6, 96));
    // Word wrap is enabled after scrollbar styling below to eliminate the
    // horizontal scrollbar (FLTK re-shows it when content is loaded).
    // Line numbers are prepended as text, so disable the built-in gutter
    display.set_linenumber_width(0);
    display.set_frame(FrameType::FlatBox);
    display.set_color(theme.input_bg);
    display.set_text_color(theme.text);
    display.set_scrollbar_size(SCROLLBAR_SIZE);
    // Style both scrollbars, then enable word wrap to eliminate the
    // horizontal scrollbar entirely (FLTK re-shows hidden scrollbars
    // when content is loaded, so hiding alone doesn't stick).
    style_scrollbars(&display, theme.scroll_track, theme.scroll_thumb);
    display.wrap_mode(WrapMode::AtBounds, 0);

    // Status bar
    let mut status_flex = Flex::default();
    status_flex.set_type(fltk::group::FlexType::Row);

    let mut position_label = Frame::default();
    position_label.set_align(Align::Left | Align::Inside);
    position_label.set_label_color(theme.text_dim);
    position_label.set_frame(FrameType::FlatBox);
    position_label.set_color(theme.bg);
    status_flex.fixed(&position_label, 500);

    let mut size_label = Frame::default();
    size_label.set_align(Align::Right | Align::Inside);
    size_label.set_label(&format!("Total: {}", format_size(file_size as u64)));
    size_label.set_label_color(theme.text_dim);
    size_label.set_frame(FrameType::FlatBox);
    size_label.set_color(theme.bg);

    status_flex.end();
    main_flex.fixed(&status_flex, 25);

    // Bottom row: [<< Prev] [Next >>] ... [Open (lines X-Y)] ... [Close]
    let mut btn_row = Flex::default();
    btn_row.set_type(fltk::group::FlexType::Row);
    btn_row.set_spacing(5);

    let mut prev_btn = theme.button().with_label("@<  Prev Page");
    prev_btn.set_tooltip(
        "Previous page (Page Up at the start of a page)\nCtrl+Home: start of the file",
    );
    btn_row.fixed(&prev_btn, page_nav_w);

    let mut next_btn = theme.button().with_label("Next Page  @>");
    next_btn.set_tooltip("Next page (Page Down at the end of a page)\nCtrl+End: end of the file");
    btn_row.fixed(&next_btn, page_nav_w);

    let mut spacer_left = Frame::default();
    spacer_left.set_frame(FrameType::FlatBox);
    spacer_left.set_color(theme.bg);

    let mut open_btn = theme.button().with_label("Open (editable)");
    open_btn.set_tooltip("Open the whole lines shown as an editable chunk");
    btn_row.fixed(&open_btn, 140);

    let mut spacer_right = Frame::default();
    spacer_right.set_frame(FrameType::FlatBox);
    spacer_right.set_color(theme.bg);

    let close_btn = theme.secondary_button().with_label("Close");
    btn_row.fixed(&close_btn, 100);

    btn_row.end();
    main_flex.fixed(&btn_row, 35);

    main_flex.end();
    window.end();
    drop(top_level);
    ReadonlyViewerUi {
        window,
        buffer,
        display,
        page_input,
        page_btn,
        goto_input,
        goto_btn,
        search_input,
        search_btn,
        search_prev_btn,
        search_next_btn,
        position_label,
        prev_btn,
        next_btn,
        open_btn,
        close_btn,
    }
}

/// Open a read-only viewer for a large file.
///
/// This creates a modal window with:
/// - Memory-mapped file access (no full load into RAM)
/// - Page-based navigation
/// - Go to line number
/// - Search functionality
/// - Display of current position/total size
///
/// Returns a `ViewerOpenRequest` if the user clicked "Open" to edit the
/// currently displayed lines, or `None` if the viewer was simply closed.
pub fn show_readonly_viewer(
    path: &Path,
    theme_bg: (u8, u8, u8),
    code_font: Font,
    code_font_size: i32,
) -> Option<ViewerOpenRequest> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) => {
            show_themed_message(
                theme_bg,
                "Read-Only Viewer",
                &format!("Failed to open file: {}", e),
            );
            return None;
        }
    };

    let metadata = match file.metadata() {
        Ok(m) => m,
        Err(e) => {
            show_themed_message(
                theme_bg,
                "Read-Only Viewer",
                &format!("Failed to read file metadata: {}", e),
            );
            return None;
        }
    };

    let file_size = metadata.len() as usize;
    if file_size == 0 {
        show_themed_message(theme_bg, "Read-Only Viewer", "File is empty.");
        return None;
    }

    // Memory-map the file
    // SAFETY: We open the file read-only and don't modify it while mapped.
    // The file remains open for the duration of the viewer window.
    let mmap = match unsafe { Mmap::map(&file) } {
        Ok(m) => m,
        Err(e) => {
            show_themed_message(
                theme_bg,
                "Read-Only Viewer",
                &format!("Failed to memory-map file: {}", e),
            );
            return None;
        }
    };

    let filename = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");

    // Create shared state
    let state = Rc::new(RefCell::new(ViewerState::new(mmap, file_size)));

    // Create viewer window
    let theme = DialogTheme::from_theme_bg(theme_bg);

    let ReadonlyViewerUi {
        mut window,
        buffer: _,
        display,
        page_input,
        mut page_btn,
        goto_input,
        mut goto_btn,
        search_input,
        mut search_btn,
        mut search_prev_btn,
        mut search_next_btn,
        position_label,
        mut prev_btn,
        mut next_btn,
        mut open_btn,
        mut close_btn,
    } = build_readonly_viewer(&theme, filename, file_size, code_font, code_font_size);
    window.make_modal(true);

    // Track the open request (set by the Open button)
    let open_request: Rc<RefCell<Option<ViewerOpenRequest>>> = Rc::new(RefCell::new(None));

    window.show();
    theme.apply_titlebar(&window);

    // Load initial page
    {
        let mut display = display.clone();
        let mut pos_label = position_label.clone();
        state
            .borrow_mut()
            .load_current_page(View::Start, &mut display, &mut pos_label);
    }

    // Close button
    let mut win_close = window.clone();
    close_btn.set_callback(move |_| {
        win_close.hide();
    });

    // Previous page button
    let state_prev = Rc::clone(&state);
    let mut display_prev = display.clone();
    let mut pos_label_prev = position_label.clone();
    prev_btn.set_callback(move |_| {
        state_prev
            .borrow_mut()
            .prev_page(&mut display_prev, &mut pos_label_prev);
    });

    // Next page button
    let state_next = Rc::clone(&state);
    let mut display_next = display.clone();
    let mut pos_label_next = position_label.clone();
    next_btn.set_callback(move |_| {
        state_next
            .borrow_mut()
            .next_page(&mut display_next, &mut pos_label_next);
    });

    // Go to page button
    let state_page = Rc::clone(&state);
    let mut display_page = display.clone();
    let mut pos_label_page = position_label.clone();
    let page_input_val = page_input.clone();
    page_btn.set_callback(move |_| {
        if let Ok(page_num) = page_input_val.value().trim().parse::<usize>()
            && page_num >= 1
        {
            state_page.borrow_mut().go_to_page(
                page_num - 1,
                &mut display_page,
                &mut pos_label_page,
            );
        }
    });

    // Go to line button (supports single line or range like "100-200")
    let state_goto = Rc::clone(&state);
    let mut display_goto = display.clone();
    let mut pos_label_goto = position_label.clone();
    let goto_input_val = goto_input.clone();
    goto_btn.set_callback(move |_| {
        let line_str = goto_input_val.value();
        // Check for range format (100-200 or 100:200)
        if let Some((start, end)) = line_str
            .split_once('-')
            .or_else(|| line_str.split_once(':'))
        {
            if let (Ok(start_line), Ok(end_line)) =
                (start.trim().parse::<usize>(), end.trim().parse::<usize>())
            {
                state_goto.borrow_mut().load_line_range(
                    start_line,
                    end_line,
                    &mut display_goto,
                    &mut pos_label_goto,
                );
            }
        } else if let Ok(target_line) = line_str.parse::<usize>() {
            state_goto
                .borrow_mut()
                .go_to_line(target_line, &mut display_goto, &mut pos_label_goto);
        }
    });

    // Search button (from start)
    let state_search = Rc::clone(&state);
    let mut pos_label_search = position_label.clone();
    let mut display_search = display.clone();
    let search_input_val = search_input.clone();
    search_btn.set_callback(move |_| {
        let query = search_input_val.value();
        let found = state_search.borrow_mut().search(
            &query,
            true,
            &mut pos_label_search,
            &mut display_search,
        );
        if !found {
            show_themed_message(theme_bg, "Search", "Text not found.");
        }
    });

    // Search next button
    let state_search_next = Rc::clone(&state);
    let mut pos_label_search_next = position_label.clone();
    let mut display_search_next = display.clone();
    let search_input_next = search_input.clone();
    search_next_btn.set_callback(move |_| {
        let query = search_input_next.value();
        let found = state_search_next.borrow_mut().search(
            &query,
            false,
            &mut pos_label_search_next,
            &mut display_search_next,
        );
        if !found {
            show_themed_message(theme_bg, "Search", "No more matches found.");
            state_search_next.borrow_mut().current_match = 0..0;
        }
    });

    // Search previous button
    let state_search_prev = Rc::clone(&state);
    let mut pos_label_search_prev = position_label.clone();
    let mut display_search_prev = display.clone();
    let search_input_prev = search_input.clone();
    search_prev_btn.set_callback(move |_| {
        let query = search_input_prev.value();
        let found = state_search_prev.borrow_mut().search_backward(
            &query,
            &mut pos_label_search_prev,
            &mut display_search_prev,
        );
        if !found {
            show_themed_message(theme_bg, "Search", "No previous matches found.");
        }
    });

    // Open button — extract current page content from mmap and return it
    let state_open = Rc::clone(&state);
    let open_req = Rc::clone(&open_request);
    let mut win_open = window.clone();
    open_btn.set_callback(move |_| {
        *open_req.borrow_mut() = Some(state_open.borrow().open_request());
        win_open.hide();
    });

    // Enter in a field clicks its button (T0245). The text then has the focus,
    // for the page keys.
    for (mut field, mut button) in [
        (page_input.clone(), page_btn),
        (goto_input, goto_btn),
        (search_input, search_btn),
    ] {
        let mut display = display.clone();
        field.set_trigger(CallbackTrigger::EnterKeyAlways);
        field.set_callback(move |_| {
            button.do_callback();
            let _ = display.take_focus();
        });
    }

    // The page keys (T0245). The text gets them first when it has the focus,
    // as it does from the start; the window, when a button has it. A field
    // keeps them. A digit typed in the text is a page number: it goes to the
    // field of Go to Page, with the focus.
    let state_key = Rc::clone(&state);
    let mut pos_label_key = position_label.clone();
    let mut display_key = display.clone();
    let mut page_input_key = page_input.clone();
    // Before FLTK's own handler: a key that turns the page does not scroll too.
    display_key.super_handle_first(false);
    display_key.handle(move |display, ev| {
        if ev != Event::KeyDown {
            return false;
        }
        if let Some(digit) = typed_digit() {
            let _ = page_input_key.take_focus();
            page_input_key.set_value(&digit);
            return true;
        }
        state_key
            .borrow_mut()
            .page_key(app::event_key(), display, &mut pos_label_key)
    });
    let _ = display_key.take_focus();
    window.handle(move |_, ev| {
        // A key the text had and did not use comes here too: not again.
        if ev != Event::KeyDown || display_key.has_focus() {
            return false;
        }
        let ctrl = app::event_state().contains(Shortcut::Ctrl);
        match app::event_key() {
            Key::PageUp | Key::PageDown => display_key.handle_event(ev),
            Key::Home | Key::End if ctrl => display_key.handle_event(ev),
            _ => false,
        }
    });

    // Run the dialog event loop (shared modal loop with quit handling, T0017)
    super::run_dialog(&window);

    open_request.borrow_mut().take()
}

/// The digit of the key pressed, if it is one, without Ctrl, Alt or Meta.
fn typed_digit() -> Option<String> {
    let state = app::event_state();
    let modified = [Shortcut::Ctrl, Shortcut::Alt, Shortcut::Meta]
        .into_iter()
        .any(|modifier| state.contains(modifier));
    let text = app::event_text();
    (!modified && text.len() == 1 && text.as_bytes()[0].is_ascii_digit()).then_some(text)
}

/// " | Windows (CRLF)", the line ending of the page `[start, end)` of
/// `bytes` (T0220), for the viewer's position label; empty for a page
/// without one. A CRLF cut by the page's edge counts as the CRLF it is:
/// the byte across the edge is read too.
fn page_line_ending_label(bytes: &[u8], start: usize, end: usize) -> String {
    use crate::app::services::line_endings::{LineEnding, LineEndingCounts, LineEndingStyle};
    let end = end.min(bytes.len());
    let start = start.min(end);
    let from = if start > 0 && start < end && bytes[start - 1] == b'\r' && bytes[start] == b'\n' {
        start - 1
    } else {
        start
    };
    let to = if end > start && bytes[end - 1] == b'\r' && bytes.get(end) == Some(&b'\n') {
        end + 1
    } else {
        end
    };
    match LineEndingCounts::of(&bytes[from..to]).style() {
        LineEndingStyle::None => String::new(),
        style => format!(" | {}", style.label(LineEnding::platform())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::controllers::file::viewer_part;

    /// T0220: the viewer names its page's line ending; a CRLF cut by the
    /// page's edge, on either side, is one CRLF, not a CR and an LF.
    #[test]
    fn line_ending_of_a_viewer_page() {
        let crlf = b"one\r\ntwo\r\nthree\r\n";
        assert_eq!(
            page_line_ending_label(crlf, 0, crlf.len()),
            " | Windows (CRLF)"
        );
        for cut in 1..crlf.len() {
            for (start, end) in [(0, cut), (cut, crlf.len())] {
                let label = page_line_ending_label(crlf, start, end);
                assert!(
                    label.is_empty() || label == " | Windows (CRLF)",
                    "{start}..{end}: {label:?}"
                );
            }
        }
        assert_eq!(page_line_ending_label(b"a\nb\n", 0, 4), " | Unix (LF)");
        assert_eq!(page_line_ending_label(b"a\rb\n", 0, 4), " | Mixed");
        assert_eq!(page_line_ending_label(b"one long line", 0, 13), "");
        assert_eq!(page_line_ending_label(b"", 0, 0), "");
        assert_eq!(page_line_ending_label(b"ab", 5, 9), "");
    }
    use crate::app::services::file_size::save_partial;

    impl ViewerState {
        /// The first and last line of the bytes `start..end`, and the bytes
        /// of those whole lines, as the page and its Open give them.
        fn page_lines(&self, start: usize, end: usize) -> (usize, usize, (usize, usize)) {
            let first = line_at(&self.mmap, start, (0, 1));
            let last = last_line(&self.mmap, start, end, first);
            (first, last, whole_lines(&self.mmap, start, end))
        }
    }

    /// A scratch file holding `bytes`, and the viewer on it at `page`, as
    /// the page buttons leave it.
    fn viewer_at(
        name: &str,
        bytes: &[u8],
        page: usize,
    ) -> (tempfile::TempDir, std::path::PathBuf, ViewerState) {
        let dir = tempfile::tempdir().expect("scratch dir");
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).expect("fixture");
        let file = std::fs::File::open(&path).expect("the fixture");
        // SAFETY: the test owns the file and does not change it while the
        // map is read.
        let mmap = unsafe { Mmap::map(&file) }.expect("map the fixture");
        let mut state = ViewerState::new(mmap, bytes.len());
        state.current_page = page;
        state.select_current_page();
        (dir, path, state)
    }

    /// Lines of ASCII up to byte `boundary - cut` (the last one cut short
    /// by it), then `ch`, whose first `cut` bytes fall before `boundary`,
    /// then a few short lines.
    fn char_across(boundary: usize, ch: char, cut: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut n = 0;
        while bytes.len() + 20 < boundary - cut {
            bytes.extend_from_slice(format!("line {n:08}\n").as_bytes());
            n += 1;
        }
        bytes.resize(boundary - cut, b'a');
        bytes.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
        for i in 0..5 {
            bytes.extend_from_slice(format!("after {i}\n").as_bytes());
        }
        bytes
    }

    /// What Open puts in the tab must be whole lines of the file, holding
    /// every byte of the page, and save back unedited byte for byte.
    fn check_open(what: &str, bytes: &[u8], page: usize, failures: &mut Vec<String>) {
        let (_dir, path, state) = viewer_at("big.txt", bytes, page);
        let page_start = page * PAGE_SIZE;
        let page_end = (page_start + PAGE_SIZE).min(bytes.len());
        let (text, part) = match viewer_part(&path, state.open_request(), u64::MAX) {
            Ok(opened) => opened,
            Err(e) => {
                failures.push(format!("{what}: not opened: {e}"));
                return;
            }
        };
        let (start, end) = (part.start as usize, part.end as usize);
        if text.contains('\u{FFFD}') {
            failures.push(format!("{what}: opened with U+FFFD"));
        }
        if start > page_start || end < page_end {
            failures.push(format!(
                "{what}: {start}..{end} misses the page {page_start}..{page_end}"
            ));
        }
        if !(start == 0 || bytes[start - 1] == b'\n')
            || !(end == bytes.len() || bytes[end - 1] == b'\n')
        {
            failures.push(format!("{what}: {start}..{end} cuts a line"));
        }
        if text.as_bytes() != &bytes[start.min(end)..end] {
            failures.push(format!("{what}: the text is not the bytes {start}..{end}"));
        }
        if let Err(e) = save_partial(&path, &text, &part) {
            failures.push(format!("{what}: the unedited save failed: {e:?}"));
        } else if std::fs::read(&path).expect("the file") != bytes {
            failures.push(format!("{what}: the unedited save changed the file"));
        }
    }

    /// T0210, red first: a page whose 1 MiB edge falls inside a 2-, 3- or
    /// 4-byte character, at its start or its end, opens as whole lines,
    /// with no U+FFFD, and saves back unedited byte for byte.
    #[test]
    fn the_viewers_open_never_cuts_a_character() {
        let mut failures = Vec::new();
        for ch in ['è', '€', '😀'] {
            for cut in 1..ch.len_utf8() {
                let bytes = char_across(PAGE_SIZE, ch, cut);
                for page in [0, 1] {
                    check_open(
                        &format!("{ch:?} cut at {cut}, page {}", page + 1),
                        &bytes,
                        page,
                        &mut failures,
                    );
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// T0210, red first: a page whose edge falls inside a line opens that
    /// whole line, on both pages.
    #[test]
    fn the_viewers_open_never_cuts_a_line() {
        let mut failures = Vec::new();
        let bytes = char_across(PAGE_SIZE, 'a', 0);
        for page in [0, 1] {
            check_open(
                &format!("ASCII, page {}", page + 1),
                &bytes,
                page,
                &mut failures,
            );
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// T0210, red first: a page holding a byte that is not UTF-8 is refused,
    /// as Open Lines refuses such lines (T0208), and the file is untouched.
    #[test]
    fn the_viewers_open_refuses_a_byte_that_is_not_utf8() {
        let mut bytes = char_across(PAGE_SIZE, 'a', 0);
        bytes.splice(10..10, [0xE9]);
        let (_dir, path, state) = viewer_at("big.txt", &bytes, 0);
        let req = state.open_request();
        let opened = viewer_part(&path, req, u64::MAX);
        let refused = opened.as_ref().map(|_| ()).map_err(String::as_str);
        let expected = format!(
            "Lines {}-{} of 'big.txt' hold bytes that are not UTF-8, so they were not opened for editing.",
            req.first, req.last
        );
        assert!(req.first < req.last, "the page holds several lines");
        assert_eq!(refused, Err(expected.as_str()), "the page was opened");
        assert_eq!(std::fs::read(&path).expect("the file"), bytes);

        // The user's review: one line is "Line N".
        let one = b"Order 4821: caff\xe9\n".to_vec();
        let (_dir, path, state) = viewer_at("one.txt", &one, 0);
        let refused = viewer_part(&path, state.open_request(), u64::MAX).err();
        assert_eq!(
            refused.as_deref(),
            Some(
                "Line 1 of 'one.txt' holds bytes that are not UTF-8, so it was not opened for editing."
            ),
            "one line"
        );
    }

    /// T0210: whole lines longer than the editor takes are refused before
    /// they are read, with what to do instead; at the limit they open.
    #[test]
    fn the_viewers_open_refuses_lines_longer_than_the_editor_takes() {
        // One line of 1.5 MiB: page 1 shows its start.
        let mut bytes = vec![b'a'; PAGE_SIZE * 3 / 2];
        bytes.push(b'\n');
        let (_dir, path, state) = viewer_at("long.txt", &bytes, 0);
        let len = bytes.len() as u64;
        let refused = viewer_part(&path, state.open_request(), len - 1);
        let message = refused.err().unwrap_or_default();
        // The user's review: one line is "Line N", several "Lines A-B".
        assert!(
            message.starts_with("Line 1 of 'long.txt' holds")
                && message.contains("at once, so it was not opened.")
                && message.ends_with("Use Open Lines with a smaller range."),
            "the refusal: {message:?}"
        );
        // The size is the whole line's, not the page's (T0214).
        assert_ne!(format_size(len), format_size(PAGE_SIZE as u64));
        assert!(
            message.contains(&format!("holds {}, more than", format_size(len))),
            "the size: {message:?}"
        );
        let opened = viewer_part(&path, state.open_request(), len);
        assert_eq!(opened.map(|(t, _)| t.len() as u64), Ok(len), "at the limit");

        let two = b"0123456789\nabcdefghij\n";
        let (_dir, path, state) = viewer_at("two.txt", two, 0);
        let message = viewer_part(&path, state.open_request(), 10)
            .err()
            .unwrap_or_default();
        assert!(
            message.starts_with("Lines 1-2 of 'two.txt' hold ")
                && message.contains("at once, so they were not opened."),
            "two lines: {message:?}"
        );
    }

    /// T0210, red first (ferrispad-a0's review): Go to Line with a range
    /// past the file's end shows up to its last line, and Open gives that
    /// line as the last one, not the line asked for: the tab and the Save
    /// As name say "(lines 2-5)", not "(lines 2-999999)". With or without
    /// a newline at the end.
    #[test]
    fn the_viewers_lines_past_the_end_end_at_the_last_line() {
        for (what, bytes) in [
            (
                "a newline at the end",
                &b"one\ntwo\nthree\nfour\nfive\n"[..],
            ),
            ("no newline at the end", &b"one\ntwo\nthree\nfour\nfive"[..]),
        ] {
            let (_dir, path, mut state) = viewer_at("five.txt", bytes, 0);
            assert_eq!(state.select_lines(2, 999_999), Some(5), "{what}: shown");
            let req = state.open_request();
            assert_eq!((req.first, req.last), (2, 5), "{what}: the request");
            let (text, _) = viewer_part(&path, req, u64::MAX).expect("the lines");
            assert_eq!(text.as_bytes(), &bytes[4..], "{what}: the text");
            assert_eq!(state.select_lines(3, 4), Some(4), "{what}: inside the file");
            assert_eq!(state.select_lines(6, 9), None, "{what}: past the end");
            // Refused by Open Lines too (T0215).
            assert_eq!(state.select_lines(4, 2), None, "{what}: reversed");
            assert_eq!(state.select_lines(0, 2), None, "{what}: from line 0");
            let req = state.open_request();
            assert_eq!((req.first, req.last), (3, 4), "{what}: the view stays");
        }
    }

    /// T0215: a file cut by another program while the viewer shows it. Open
    /// says how many lines are left when the ones shown are all gone, and
    /// names the ones that are left otherwise.
    #[test]
    fn the_viewers_open_of_lines_cut_meanwhile_says_so() {
        let (_dir, path, mut state) = viewer_at("cut.txt", b"1\n2\n3\n4\n5\n", 0);
        state.select_lines(3, 5).expect("lines 3-5");
        let req = state.open_request();
        // The map goes first: a page past the new end cannot be read.
        drop(state);
        std::fs::write(&path, "1\n2\n").expect("cut the file");
        assert_eq!(
            viewer_part(&path, req, u64::MAX).err().as_deref(),
            Some("'cut.txt' has 2 lines, so lines 3-5 were not opened.")
        );
        std::fs::write(&path, "1\n2\n3\n4\n").expect("write it again");
        let (text, part) = viewer_part(&path, req, u64::MAX).expect("lines 3-4");
        assert_eq!(
            (text.as_str(), part.kind.label().as_str()),
            ("3\n4\n", "lines 3-4")
        );
    }

    /// T0214, red first (the review of #470): a range up to the largest
    /// number ends at the file's last line. The line count of the range
    /// overflowed. From line 1 it is the largest there is.
    #[test]
    fn the_viewers_lines_up_to_the_largest_number_end_at_the_last_line() {
        let bytes = b"one\ntwo\nthree\n";
        for (first, start) in [(1, 0), (2, 4), (3, 8)] {
            let (_dir, _path, mut state) = viewer_at("three.txt", bytes, 0);
            assert_eq!(state.select_lines(first, usize::MAX), Some(3), "{first}-");
            assert_eq!(state.current_span, (start, bytes.len()), "{first}-");
        }
    }

    /// T0214 (the review of #470): each page's line numbers, counted from
    /// whatever was shown before, are those of a count from the file's
    /// start: the next page, the one before, a far one, and after a range.
    #[test]
    fn the_viewers_pages_count_their_lines_from_any_page() {
        // Lines of 0 to 96 bytes: pages of different line counts, with
        // edges inside a line.
        let mut bytes = Vec::new();
        for n in 0.. {
            if bytes.len() > 5 * PAGE_SIZE + PAGE_SIZE / 2 {
                break;
            }
            bytes.resize(bytes.len() + n * 31 % 97, b'a');
            bytes.push(b'\n');
        }
        let line_of = |byte: usize| 1 + bytes[..byte].iter().filter(|b| **b == b'\n').count();
        let (_dir, _path, mut state) = viewer_at("pages.txt", &bytes, 0);
        assert_eq!(state.total_pages, 6);
        let turn = |state: &mut ViewerState, page: usize, what: &str| {
            state.current_page = page;
            let span = (page * PAGE_SIZE, ((page + 1) * PAGE_SIZE).min(bytes.len()));
            assert_eq!(state.select_current_page(), Some(span), "{what}");
            assert_eq!(
                (state.current_start_line, state.current_end_line),
                (line_of(span.0), line_of(span.1 - 1)),
                "{what}: page {page}"
            );
        };
        for page in [0, 1, 2, 3, 2, 1, 5, 4, 0, 5, 1] {
            turn(&mut state, page, "from a page");
        }
        let far = line_of(4 * PAGE_SIZE + 1000);
        for page in [0, 3, 4, 5] {
            assert_eq!(state.select_lines(far, far + 10), Some(far + 10));
            assert_eq!(line_of(state.current_span.0), far, "the range's start");
            turn(&mut state, page, "from a range");
        }
        state.current_page = 6;
        assert_eq!(state.select_current_page(), None, "past the end");
    }

    /// Review of #452: Go to Line keeps the line ending in its label.
    #[test]
    fn the_viewers_line_range_label_names_the_line_ending() {
        let bytes = b"one\r\ntwo\r\nthree\r\nfour\r\n";
        let (_dir, _path, mut state) = viewer_at("crlf.txt", bytes, 0);
        let last = state.select_lines(2, 3).expect("lines 2-3");
        assert_eq!(state.range_label(2, last), "Lines 2-3 | Windows (CRLF)");
    }

    /// Find's match is at the same place in the shown text as in the page,
    /// whatever bytes that are not UTF-8 come before it (T0244).
    #[test]
    fn a_match_is_where_the_shown_text_has_it() {
        let mut failures = Vec::new();
        for (what, before) in [
            ("the page's start", &b""[..]),
            ("UTF-8", "caf\u{e9} \u{20ac}\n\u{1f600} ".as_bytes()),
            ("U+FFFD itself", "\u{fffd}\n\u{fffd}".as_bytes()),
            ("Latin-1", b"caf\xe9 1\ncaf\xe9\xe9 2\n\xe9"),
            ("a page from inside a character", b"\x82\xac euro\n"),
            ("a character cut short", b"\xe2\x82\n\xf0\x9f\x98"),
            ("bytes in no character", b"\xff\xc0\xaf\n\xed\xa0\x80"),
        ] {
            let page = [before, b"match\n\xe9 after"].concat();
            let last = 98 + page.iter().filter(|b| **b == b'\n').count();
            let text = String::from_utf8_lossy(&page);
            let shown = ViewerState::prepend_line_numbers(&text, 98, last);
            let width = ViewerState::line_number_prefix_width(last);
            let position = shown_position(&page, before.len(), width);
            let expected = shown.find("match").unwrap();
            if position != expected {
                failures.push(format!("{what}: {position}, not {expected}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// T0210, red first: the label's last line is the line holding the
    /// page's last byte, the line Open gives last: a page that ends with a
    /// newline ends at that line, not one after it.
    #[test]
    fn the_viewers_label_ends_at_the_pages_last_line() {
        let mut bytes = Vec::new();
        while bytes.len() < PAGE_SIZE {
            bytes.extend_from_slice(b"0123456789abcde\n");
        }
        bytes.extend_from_slice(b"page 2\n");
        let in_page_1 = PAGE_SIZE / 16;
        let (_dir, _path, state) = viewer_at("lines.txt", &bytes, 0);
        assert_eq!(
            state.page_lines(0, PAGE_SIZE),
            (1, in_page_1, (0, PAGE_SIZE)),
            "page 1, ending with a newline"
        );
        assert_eq!(
            state.page_lines(PAGE_SIZE, bytes.len()),
            (in_page_1 + 1, in_page_1 + 1, (PAGE_SIZE, bytes.len())),
            "page 2"
        );
        assert_eq!(
            state.page_lines(8, PAGE_SIZE - 8),
            (1, in_page_1, (0, PAGE_SIZE)),
            "inside a line at both ends"
        );
    }
}
