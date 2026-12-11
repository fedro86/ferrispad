//! Terminal panel UI for embedded terminal emulation.
//!
//! Provides a PTY-backed terminal widget with VTE parsing.
//! Lazy-loaded: zero PTY/grid/parser until first show().
//! Plugin-driven via the Widget API.

use crate::ui::color::fltk_rgb;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use fltk::{
    app::Sender,
    button::Button,
    enums::{Align, Color, Event, Font, FrameType, Key},
    frame::Frame,
    group::Flex,
    prelude::*,
};

use super::dialogs::DialogTheme;
use super::divider::{self, DragAxis};
use super::theme::{PanelTheme, Themeable};
use crate::app::Message;
use crate::app::plugins::widgets::TerminalViewRequest;
use crate::app::services::terminal::grid::{Cell, TerminalGrid};
use crate::app::services::terminal::pty::PtySession;

/// Height of the terminal panel header
const HEADER_HEIGHT: i32 = 32;

/// Default width of the terminal panel (right-side position)
const DEFAULT_WIDTH: i32 = 550;

/// Default font/size for terminal content. Overridden at runtime by
/// `TerminalPanel::set_code_font` so the terminal follows the user's chosen
/// editor font.
const DEFAULT_TERM_FONT_SIZE: i32 = 14;
const DEFAULT_TERM_FONT: Font = Font::Courier;

/// Internal padding around the terminal content (px)
const TERM_PAD: i32 = 4;

/// Colors derived from the editor theme for terminal rendering.
#[derive(Clone, Copy)]
struct TerminalTheme {
    /// Terminal content background (slightly darker than editor)
    bg: Color,
}

impl TerminalTheme {
    /// Readable text on dark backgrounds
    const TEXT_ON_DARK: Color = fltk_rgb(220, 220, 220);
    /// Readable text on light backgrounds
    const TEXT_ON_LIGHT: Color = fltk_rgb(30, 30, 30);

    fn from_theme(is_dark: bool, theme_bg: (u8, u8, u8)) -> Self {
        let (r, g, b) = theme_bg;
        let bg = if is_dark {
            fltk_rgb(
                r.saturating_sub(10),
                g.saturating_sub(10),
                b.saturating_sub(10),
            )
        } else {
            fltk_rgb(
                r.saturating_sub(15),
                g.saturating_sub(15),
                b.saturating_sub(15),
            )
        };
        Self { bg }
    }

    /// Compute the effective fg color for a cell, applying contrast adjustment.
    /// Used for both text rendering and cursor block color.
    fn effective_fg(cell_fg: Color, cell_bg: Color, terminal_bg: Color) -> Color {
        let effective_bg = if cell_bg != Color::TransparentBg {
            cell_bg
        } else {
            terminal_bg
        };
        let (br, bg_g, bb) = effective_bg.to_rgb();
        let bg_bright = (br as u32 + bg_g as u32 + bb as u32) / 3;
        let (fr, fg_g, fb) = cell_fg.to_rgb();
        let fg_bright = (fr as u32 + fg_g as u32 + fb as u32) / 3;

        if bg_bright < 100 && fg_bright < 80 {
            Self::TEXT_ON_DARK
        } else if bg_bright > 160 && fg_bright > 180 {
            Self::TEXT_ON_LIGHT
        } else {
            cell_fg
        }
    }
}

/// Snapshot of grid state for the draw callback (avoids lifetime issues)
struct GridSnapshot {
    cells: Vec<Vec<Cell>>,
    rows: usize,
    cols: usize,
    cursor_row: usize,
    cursor_col: usize,
    cursor_visible: bool,
    /// Scrollback lines (oldest first) for scroll-up viewing
    scrollback: Vec<Vec<Cell>>,
}

/// Terminal panel widget for embedded terminal emulation
pub struct TerminalPanel {
    /// The outer container (Flex column)
    pub container: Flex,
    /// Header frame showing title
    header: Frame,
    /// Close button in header
    close_btn: Button,
    /// Canvas frame for custom-drawn terminal surface
    canvas: Frame,
    /// Message sender
    sender: Sender<Message>,
    /// Current session ID
    session_id: Option<u32>,
    /// Whether the panel is visible
    visible: bool,
    /// Optional divider frame for resizing
    pub divider: Option<Frame>,
    /// Terminal state (lazy-loaded: None until first show). Shared with the
    /// canvas's resize callback, which refits the grid during a live resize
    /// (T0142).
    state: TermState,
    /// Shared output buffer — reader thread pushes, FLTK event loop drains
    output_buf: Arc<Mutex<Vec<u8>>>,
    /// Whether the terminal is in dark mode
    is_dark: bool,
    /// Editor theme background (r, g, b) — used to derive terminal bg
    theme_bg: (u8, u8, u8),
    /// Shared grid snapshot for the draw callback
    snapshot: Arc<Mutex<Option<GridSnapshot>>>,
    /// Scroll offset from bottom (0 = at bottom, shared with draw callback)
    scroll_offset: Arc<Mutex<usize>>,
    /// Code font + size, shared with the draw callback so font changes
    /// (via `set_code_font`) are picked up on the next redraw without
    /// rebuilding the closure.
    font: Arc<Mutex<(Font, i32)>>,
}

/// The terminal state shared by the panel and its canvas callbacks.
type TermState = Rc<RefCell<Option<Box<TerminalState>>>>;

/// Internal terminal state, created lazily on first show
struct TerminalState {
    grid: TerminalGrid,
    /// Shared (UI-thread only) so the canvas input closure can hold a `Weak` to
    /// it and never dereference freed memory after `close()` drops this state
    /// (T0003). `Rc`, not `Arc`: the PTY never leaves the UI thread.
    pty: Rc<PtySession>,
    parser: vte::Parser,
    _reader_thread: JoinHandle<()>,
}

impl TerminalPanel {
    /// Create a new terminal panel (container + header + canvas only, no PTY).
    pub fn new(sender: Sender<Message>) -> Self {
        let mut container = Flex::default().column();
        container.set_margin(0);
        container.set_pad(0);

        // Header row
        let mut header_row = Flex::default().row();
        header_row.set_margin(0);
        header_row.set_pad(0);

        let mut header = Frame::default();
        header.set_frame(FrameType::FlatBox);
        header.set_label("Terminal");
        header.set_label_size(13);
        header.set_align(Align::Left | Align::Inside);

        let mut close_btn = Button::default().with_label("\u{2715}");
        close_btn.set_frame(FrameType::FlatBox);
        close_btn.set_label_size(14);
        header_row.fixed(&close_btn, 30);

        header_row.end();
        container.fixed(&header_row, HEADER_HEIGHT);

        // Canvas for terminal rendering
        let mut canvas = Frame::default();
        let state: TermState = Rc::new(RefCell::new(None));
        let snapshot = Arc::new(Mutex::new(None));
        let scroll_offset = Arc::new(Mutex::new(0));
        let font = Arc::new(Mutex::new((DEFAULT_TERM_FONT, DEFAULT_TERM_FONT_SIZE)));
        // Refit the grid inside FLTK's resize itself, not from a queued
        // Message: during a macOS live resize the main loop does not run
        // until the mouse is released (T0142).
        canvas.resize_callback({
            let state = Rc::clone(&state);
            let snapshot = Arc::clone(&snapshot);
            let scroll_offset = Arc::clone(&scroll_offset);
            let font = Arc::clone(&font);
            move |canvas, _x, _y, w, h| {
                if fit_grid(&state, &font, w, h) {
                    write_snapshot(&state, &snapshot, &scroll_offset);
                    canvas.redraw();
                }
            }
        });

        container.end();
        container.hide();

        // Close button callback
        {
            let s = sender;
            close_btn.set_callback(move |_| {
                s.send(Message::TerminalViewHide(0));
            });
        }

        Self {
            container,
            header,
            close_btn,
            canvas,
            sender,
            session_id: None,
            visible: false,
            divider: None,
            state,
            output_buf: Arc::new(Mutex::new(Vec::new())),
            is_dark: true,
            theme_bg: (40, 44, 52),
            snapshot,
            scroll_offset,
            font,
        }
    }

    /// Update the code font + size used to render terminal content.
    /// Picked up on the next redraw.
    pub fn set_code_font(&mut self, font: Font, size: i32) {
        if let Ok(mut f) = self.font.lock() {
            *f = (font, size.clamp(6, 96));
        }
        self.canvas.redraw();
    }

    /// Create a draggable divider frame (call before `new()` in layout).
    pub fn new_divider(sender: Sender<Message>) -> Frame {
        divider::new_divider(sender, DragAxis::X, Message::TerminalViewResize)
    }

    /// Show a terminal from a plugin request. Lazy-initializes PTY on first call.
    pub fn show_request(&mut self, session_id: u32, request: &TerminalViewRequest) {
        self.session_id = Some(session_id);

        // Update header
        self.header
            .set_label(&crate::ui::dialogs::plugin_text_label(&request.title));

        // If we already have a live terminal state, just show the container
        if self.state.borrow().is_some() {
            self.container.show();
            self.visible = true;
            self.update_snapshot();
            self.canvas.redraw();
            return;
        }

        // Lazy init: calculate grid dimensions from canvas size (minus padding)
        let canvas_w = if self.canvas.w() > 0 {
            self.canvas.w() - TERM_PAD * 2
        } else {
            DEFAULT_WIDTH - 10
        };
        let canvas_h = if self.canvas.h() > 0 {
            self.canvas.h() - TERM_PAD * 2
        } else {
            400
        };

        let (char_w, char_h) = self.char_metrics();
        let cols = (canvas_w / char_w).max(20) as usize;
        let rows = (canvas_h / char_h).max(5) as usize;

        // Spawn PTY
        let pty_result = PtySession::spawn(
            request.command.as_deref(),
            &request.args,
            request.working_dir.as_deref(),
            cols as u16,
            rows as u16,
        );

        match pty_result {
            Ok((pty, reader)) => {
                let grid = TerminalGrid::new(cols, rows);
                let parser = vte::Parser::new();

                // Start background reader thread
                let output_buf = Arc::clone(&self.output_buf);
                let sender = self.sender;
                let reader_thread = std::thread::spawn(move || {
                    Self::reader_loop(reader, output_buf, sender);
                });

                *self.state.borrow_mut() = Some(Box::new(TerminalState {
                    grid,
                    pty: Rc::new(pty),
                    parser,
                    _reader_thread: reader_thread,
                }));

                // Set up canvas draw callback and input handling
                self.setup_draw_callback();
                self.setup_input_handler();

                self.container.show();
                self.visible = true;
            }
            Err(e) => {
                eprintln!("[terminal] Failed to spawn PTY: {}", e);
                self.header.set_label(&format!(
                    "{} (error)",
                    crate::ui::dialogs::plugin_text_label(&request.title)
                ));
                self.container.show();
                self.visible = true;
            }
        }
    }

    /// Background reader thread: reads PTY output, buffers it, wakes FLTK
    fn reader_loop(
        mut reader: Box<dyn std::io::Read + Send>,
        output_buf: Arc<Mutex<Vec<u8>>>,
        sender: Sender<Message>,
    ) {
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if let Ok(mut ob) = output_buf.lock() {
                        ob.extend_from_slice(&buf[..n]);
                    }
                    sender.send(Message::TerminalOutput(Vec::new())); // Signal only
                    fltk::app::awake();
                }
            }
        }
        sender.send(Message::TerminalExited);
        fltk::app::awake();
    }

    /// Process buffered output from the reader thread
    pub fn process_output(&mut self) {
        let data = {
            let mut ob = match self.output_buf.lock() {
                Ok(ob) => ob,
                Err(_) => return,
            };
            if ob.is_empty() {
                return;
            }
            std::mem::take(&mut *ob)
        };

        let parsed = match self.state.try_borrow_mut() {
            Ok(mut guard) => match guard.as_mut() {
                Some(ts) => {
                    let mut handler =
                        crate::app::services::terminal::vte_handler::VteHandler::new(&mut ts.grid);
                    ts.parser.advance(&mut handler, &data);
                    true
                }
                None => false,
            },
            Err(_) => false,
        };
        if parsed {
            self.update_snapshot();
            self.canvas.redraw();
        }
    }

    /// Update the shared snapshot with current grid state
    fn update_snapshot(&self) {
        write_snapshot(&self.state, &self.snapshot, &self.scroll_offset);
    }

    /// Set up the canvas draw callback using a shared snapshot
    fn setup_draw_callback(&mut self) {
        let snapshot = Arc::clone(&self.snapshot);
        let scroll_offset = Arc::clone(&self.scroll_offset);
        let font = Arc::clone(&self.font);
        let term_theme = TerminalTheme::from_theme(self.is_dark, self.theme_bg);
        let bg_color = term_theme.bg;

        self.canvas.draw(move |f| {
            let x = f.x();
            let y = f.y();
            let w = f.w();
            let h = f.h();

            // Fill background
            fltk::draw::set_draw_color(bg_color);
            fltk::draw::draw_rectf(x, y, w, h);

            let snap = match snapshot.lock() {
                Ok(s) => s,
                Err(_) => return,
            };
            let grid = match snap.as_ref() {
                Some(g) => g,
                None => return,
            };

            let offset = scroll_offset.lock().map(|g| *g).unwrap_or(0);

            let (term_font, term_font_size) = font
                .lock()
                .map(|f| *f)
                .unwrap_or((DEFAULT_TERM_FONT, DEFAULT_TERM_FONT_SIZE));
            fltk::draw::set_font(term_font, term_font_size);
            let char_w = fltk::draw::width("M") as i32;
            let char_h = fltk::draw::height();

            // Build a combined view: scrollback + visible grid
            // When offset=0, show the bottom (normal view = just grid.cells)
            // When offset>0, shift up into scrollback
            let sb_len = grid.scrollback.len();
            let total_lines = sb_len + grid.rows;

            // First visible line index in the combined buffer
            let first_visible = total_lines.saturating_sub(grid.rows + offset);

            let ox = x + TERM_PAD;
            let oy = y + TERM_PAD;

            for screen_row in 0..grid.rows {
                let py = oy + (screen_row as i32) * char_h;
                if py + char_h < y || py > y + h {
                    continue;
                }

                let line_idx = first_visible + screen_row;
                let line: Option<&[Cell]> = if line_idx < sb_len {
                    Some(&grid.scrollback[line_idx])
                } else {
                    let grid_row = line_idx - sb_len;
                    if grid_row < grid.cells.len() {
                        Some(&grid.cells[grid_row])
                    } else {
                        None
                    }
                };

                let Some(line) = line else { continue };

                for col in 0..grid.cols {
                    let px = ox + (col as i32) * char_w;
                    if px > x + w {
                        break;
                    }
                    if col >= line.len() {
                        continue;
                    }
                    let cell = &line[col];

                    if cell.bg != Color::TransparentBg {
                        fltk::draw::set_draw_color(cell.bg);
                        fltk::draw::draw_rectf(px, py, char_w, char_h);
                    }

                    if cell.ch != ' ' {
                        let fg = TerminalTheme::effective_fg(cell.fg, cell.bg, bg_color);
                        fltk::draw::set_draw_color(fg);
                        // Bold cells are rendered in regular weight: FLTK only has
                        // bold variants for its 16 built-in fonts, and we now allow
                        // arbitrary system fonts where no bold variant is reachable
                        // by name lookup.
                        let mut buf = [0u8; 4];
                        let s = cell.ch.encode_utf8(&mut buf);
                        fltk::draw::draw_text2(
                            s,
                            px,
                            py,
                            char_w,
                            char_h,
                            Align::Left | Align::Inside,
                        );
                    }
                }
            }

            // Draw VT cursor when visible. TUI apps that hide the cursor
            // (CSI ?25l) render their own via reverse video (SGR 7).
            if offset == 0
                && grid.cursor_visible
                && grid.cursor_row < grid.rows
                && grid.cursor_col < grid.cols
                && grid.cursor_row < grid.cells.len()
                && grid.cursor_col < grid.cells[grid.cursor_row].len()
            {
                let cx = ox + (grid.cursor_col as i32) * char_w;
                let cy = oy + (grid.cursor_row as i32) * char_h;
                let cell = &grid.cells[grid.cursor_row][grid.cursor_col];
                let cursor_color = TerminalTheme::effective_fg(cell.fg, cell.bg, bg_color);
                fltk::draw::set_draw_color(cursor_color);
                fltk::draw::draw_rectf(cx, cy, char_w, char_h);

                if cell.ch != ' ' {
                    fltk::draw::set_draw_color(bg_color);
                    let mut buf = [0u8; 4];
                    let s = cell.ch.encode_utf8(&mut buf);
                    fltk::draw::draw_text2(s, cx, cy, char_w, char_h, Align::Left | Align::Inside);
                }
            }
        });
    }

    /// Set up input handler to forward key events to PTY
    fn setup_input_handler(&mut self) {
        let state = self.state.borrow();
        if let Some(ts) = state.as_ref() {
            // Hold a Weak handle to the PTY, never a raw pointer. Once close()
            // drops TerminalState (and with it the only Rc<PtySession>), this
            // handle upgrades to None and the write path becomes a safe no-op
            // instead of dereferencing freed memory (T0003).
            let writer = PtyWriteHandle {
                pty: Rc::downgrade(&ts.pty),
            };
            let scroll_offset = Arc::clone(&self.scroll_offset);
            let snapshot = Arc::clone(&self.snapshot);

            let canvas_for_paste = self.canvas.clone();
            self.canvas.handle(move |f, ev| match ev {
                Event::Push => {
                    let _ = f.take_focus();
                    true
                }
                Event::Focus | Event::Unfocus => true,
                Event::MouseWheel => {
                    let dy = fltk::app::event_dy();
                    if let Ok(mut off) = scroll_offset.lock() {
                        let max_scroll = snapshot
                            .lock()
                            .ok()
                            .and_then(|s| s.as_ref().map(|g| g.scrollback.len()))
                            .unwrap_or(0);
                        match dy {
                            fltk::app::MouseWheel::Up => {
                                *off = (*off + 3).min(max_scroll);
                            }
                            fltk::app::MouseWheel::Down => {
                                *off = off.saturating_sub(3);
                            }
                            _ => {}
                        }
                    }
                    f.redraw();
                    true
                }
                Event::Paste => {
                    // Clipboard paste: FLTK delivers clipboard content via event_text()
                    let clip = fltk::app::event_text();
                    if !clip.is_empty() {
                        writer.write(clip.as_bytes());
                    }
                    true
                }
                Event::KeyDown => {
                    let key = fltk::app::event_key();
                    let text = fltk::app::event_text();
                    let state = fltk::app::event_state();

                    // Ctrl+Shift+V: paste from clipboard (terminal convention)
                    if state.contains(fltk::enums::Shortcut::Ctrl)
                        && state.contains(fltk::enums::Shortcut::Shift)
                        && (key == fltk::enums::Key::from_char('v')
                            || key == fltk::enums::Key::from_char('V'))
                    {
                        fltk::app::paste_text(&canvas_for_paste);
                    } else {
                        let bytes = encode_key(key, &text);
                        if !bytes.is_empty() {
                            writer.write(&bytes);
                        }
                    }
                    // Snap to bottom on keypress
                    if let Ok(mut off) = scroll_offset.lock() {
                        *off = 0;
                    }
                    true
                }
                _ => false,
            });
        }
    }

    /// Get character metrics for the current terminal font/size.
    fn char_metrics(&self) -> (i32, i32) {
        char_metrics_of(&self.font)
    }

    /// Hide the terminal panel
    pub fn hide(&mut self) {
        self.container.hide();
        self.visible = false;
    }

    /// Close the terminal — kill the child, drop state, let the reader end.
    pub fn close(&mut self) {
        let closed = self.state.borrow_mut().take();
        if let Some(ts) = closed {
            // Kill the child so the PTY reaches EOF, then drop TerminalState.
            // Dropping it releases the only strong Rc<PtySession>, so any Weak
            // handle in the canvas input closure now upgrades to None (no UAF).
            // The reader thread observes EOF and exits on its own; its
            // JoinHandle is intentionally detached on drop rather than joined
            // here, so close() never blocks the UI thread.
            ts.pty.kill();
        }
        self.session_id = None;
        if let Ok(mut snap) = self.snapshot.lock() {
            *snap = None;
        }
        self.hide();
    }
}

impl Themeable for TerminalPanel {
    /// Apply theme colors
    fn apply_theme(&mut self, panel_theme: PanelTheme) {
        let PanelTheme {
            is_dark,
            bg: theme_bg,
        } = panel_theme;
        self.is_dark = is_dark;
        self.theme_bg = theme_bg;
        let theme = DialogTheme::from_theme_bg(theme_bg);

        self.header.set_color(theme.bg);
        self.header.set_label_color(theme.text);
        // The header's ✕, as the tree panel's (T0179).
        theme.style_icon_button(&mut self.close_btn);

        if let Some(ref mut div) = self.divider {
            div.set_color(super::theme::divider_color_from_bg(theme_bg));
        }

        // Re-set the draw callback with updated dark mode
        if self.state.borrow().is_some() {
            self.setup_draw_callback();
        }

        if self.visible {
            self.canvas.redraw();
        }
    }

    /// Re-themed by its show path, so a hidden panel is skipped.
    fn wants_retheme(&self) -> bool {
        self.is_visible()
    }
}

impl TerminalPanel {
    /// Get the container widget
    pub fn widget(&self) -> &Flex {
        &self.container
    }

    /// Check if visible
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Get the current session ID
    #[allow(dead_code)]
    pub fn session_id(&self) -> Option<u32> {
        self.session_id
    }

    /// Get the current width
    /// The terminal grid's (columns, rows), if a terminal runs (T0142).
    pub fn grid_size(&self) -> Option<(usize, usize)> {
        let state = self.state.try_borrow().ok()?;
        state.as_ref().map(|ts| (ts.grid.cols, ts.grid.rows))
    }

    pub fn current_width(&self) -> i32 {
        if self.container.w() > 0 {
            self.container.w()
        } else {
            DEFAULT_WIDTH
        }
    }

    /// Handle resize — recalculate grid dimensions and notify PTY
    /// Fit the grid to the canvas. The canvas's resize callback does it on
    /// every resize (T0142); this is for a caller that changed the font.
    pub fn handle_resize(&mut self) {
        if fit_grid(&self.state, &self.font, self.canvas.w(), self.canvas.h()) {
            self.update_snapshot();
            self.canvas.redraw();
        }
    }

    /// Send raw input bytes to the terminal PTY (as if typed by the user).
    pub fn send_input(&self, data: &[u8]) {
        if let Ok(state) = self.state.try_borrow()
            && let Some(ts) = state.as_ref()
        {
            ts.pty.write(data);
        }
    }
}

/// The width and height of one cell in the terminal's font.
fn char_metrics_of(font: &Mutex<(Font, i32)>) -> (i32, i32) {
    let (font, size) = font
        .lock()
        .map(|f| *f)
        .unwrap_or((DEFAULT_TERM_FONT, DEFAULT_TERM_FONT_SIZE));
    fltk::draw::set_font(font, size);
    let char_w = fltk::draw::width("M") as i32;
    let char_h = fltk::draw::height();
    (char_w.max(1), char_h.max(1))
}

/// Fit a running terminal's grid and PTY to a `canvas_w` × `canvas_h`
/// canvas (T0142). True when the grid changed. Does nothing (false) when no
/// terminal runs, the size has not crossed a cell, or the state is borrowed
/// elsewhere: a resize can come from inside another relayout, and the next
/// resize catches up.
fn fit_grid(state: &TermState, font: &Mutex<(Font, i32)>, canvas_w: i32, canvas_h: i32) -> bool {
    let (char_w, char_h) = char_metrics_of(font);
    if canvas_w <= 0 || canvas_h <= 0 {
        return false;
    }
    let Ok(mut guard) = state.try_borrow_mut() else {
        return false;
    };
    let Some(ts) = guard.as_mut() else {
        return false;
    };
    let usable_w = canvas_w - TERM_PAD * 2;
    let usable_h = canvas_h - TERM_PAD * 2;
    let new_cols = (usable_w / char_w).max(10) as usize;
    let new_rows = (usable_h / char_h).max(3) as usize;
    if new_cols == ts.grid.cols && new_rows == ts.grid.rows {
        return false;
    }
    ts.grid.resize(new_cols, new_rows);
    ts.pty.resize(new_cols as u16, new_rows as u16);
    true
}

/// Copy the grid into the snapshot the draw callback reads, and scroll it
/// to the bottom.
fn write_snapshot(
    state: &TermState,
    snapshot: &Mutex<Option<GridSnapshot>>,
    scroll_offset: &Mutex<usize>,
) {
    if let Ok(guard) = state.try_borrow()
        && let Some(ts) = guard.as_ref()
        && let Ok(mut snap) = snapshot.lock()
    {
        let mut scrollback = Vec::with_capacity(ts.grid.scrollback_len());
        for i in 0..ts.grid.scrollback_len() {
            if let Some(line) = ts.grid.scrollback_line(i) {
                scrollback.push(line.to_vec());
            }
        }
        *snap = Some(GridSnapshot {
            cells: ts.grid.cells.clone(),
            rows: ts.grid.rows,
            cols: ts.grid.cols,
            cursor_row: ts.grid.cursor_row,
            cursor_col: ts.grid.cursor_col,
            cursor_visible: ts.grid.cursor_visible,
            scrollback,
        });
    }
    // New output arrives → snap to bottom
    if let Ok(mut off) = scroll_offset.lock() {
        *off = 0;
    }
}

/// Encode an FLTK key event into terminal bytes.
///
/// Supports modifier-aware sequences:
/// - Ctrl+Arrow: word jumping (ESC[1;5X)
/// - Shift+Arrow: selection (ESC[1;2X)
/// - Ctrl+Backspace: delete word backward (0x17)
/// - Ctrl+Delete: delete word forward (ESC[3;5~)
fn encode_key(key: Key, text: &str) -> Vec<u8> {
    let state = fltk::app::event_state();
    let ctrl = state.contains(fltk::enums::Shortcut::Ctrl);

    match key {
        Key::Enter => vec![b'\r'],
        Key::BackSpace => {
            if ctrl {
                vec![0x17] // Ctrl+Backspace: delete word backward (ETB)
            } else {
                vec![0x7f]
            }
        }
        Key::Tab => {
            if state.contains(fltk::enums::Shortcut::Shift) {
                b"\x1b[Z".to_vec() // Shift+Tab (reverse tab / back tab)
            } else {
                vec![b'\t']
            }
        }
        Key::Escape => vec![0x1b],
        // Arrow keys: modifier-aware
        Key::Up | Key::Down | Key::Right | Key::Left => {
            let dir = match key {
                Key::Up => b'A',
                Key::Down => b'B',
                Key::Right => b'C',
                Key::Left => b'D',
                _ => unreachable!(),
            };
            if ctrl {
                // Ctrl+Arrow: word jumping
                format!("\x1b[1;5{}", dir as char).into_bytes()
            } else {
                vec![0x1b, b'[', dir]
            }
        }
        // Home/End: modifier-aware
        Key::Home => {
            if ctrl {
                b"\x1b[1;5H".to_vec()
            } else {
                b"\x1b[H".to_vec()
            }
        }
        Key::End => {
            if ctrl {
                b"\x1b[1;5F".to_vec()
            } else {
                b"\x1b[F".to_vec()
            }
        }
        Key::Insert => b"\x1b[2~".to_vec(),
        Key::Delete => {
            if ctrl {
                b"\x1b[3;5~".to_vec() // Ctrl+Delete: delete word forward
            } else {
                b"\x1b[3~".to_vec()
            }
        }
        Key::PageUp => b"\x1b[5~".to_vec(),
        Key::PageDown => b"\x1b[6~".to_vec(),
        Key::F1 => b"\x1bOP".to_vec(),
        Key::F2 => b"\x1bOQ".to_vec(),
        Key::F3 => b"\x1bOR".to_vec(),
        Key::F4 => b"\x1bOS".to_vec(),
        Key::F5 => b"\x1b[15~".to_vec(),
        Key::F6 => b"\x1b[17~".to_vec(),
        Key::F7 => b"\x1b[18~".to_vec(),
        Key::F8 => b"\x1b[19~".to_vec(),
        Key::F9 => b"\x1b[20~".to_vec(),
        Key::F10 => b"\x1b[21~".to_vec(),
        Key::F11 => b"\x1b[23~".to_vec(),
        Key::F12 => b"\x1b[24~".to_vec(),
        _ => {
            // Ctrl+letter combinations (Ctrl+C=0x03, Ctrl+D=0x04, etc.)
            if ctrl && !text.is_empty() {
                let ch = text.bytes().next().unwrap_or(0);
                if ch.is_ascii_lowercase() {
                    return vec![ch - b'a' + 1];
                }
                if ch.is_ascii_uppercase() {
                    return vec![ch - b'A' + 1];
                }
            }
            // Regular text input
            if !text.is_empty() {
                text.as_bytes().to_vec()
            } else {
                Vec::new()
            }
        }
    }
}

/// Write handle held by the canvas input closure.
///
/// Holds a `Weak<PtySession>` so that once `close()` drops `TerminalState` and
/// its `Rc<PtySession>`, `write()` upgrades to `None` and silently drops the
/// input — instead of dereferencing freed memory the way the old raw-pointer
/// handle did (T0003). The PTY is only ever touched on the UI thread.
struct PtyWriteHandle {
    pty: Weak<PtySession>,
}

impl PtyWriteHandle {
    /// Forward bytes to the live PTY, or no-op if the terminal has been closed.
    fn write(&self, bytes: &[u8]) {
        if let Some(pty) = self.pty.upgrade() {
            pty.write(bytes);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Regression (T0003, UI audit): the canvas input closure must hold a
    /// handle that becomes a safe no-op once `close()` drops `TerminalState`.
    /// This models that lifetime contract directly: while the state holds the
    /// `Arc<PtySession>` the handle reaches the PTY; after the `Arc` is dropped
    /// (what `close()` does) the handle upgrades to `None` and `write()` no-ops,
    /// instead of dereferencing freed memory like the old `*const PtySession`.
    #[test]
    fn write_handle_noops_after_pty_state_dropped() {
        let (pty, _reader) =
            PtySession::spawn(Some("cat"), &[], None, 80, 24).expect("spawn PTY for test");
        let pty = Rc::new(pty);
        let handle = PtyWriteHandle {
            pty: Rc::downgrade(&pty),
        };

        // While TerminalState would hold the strong Arc, the handle is live.
        assert!(
            handle.pty.upgrade().is_some(),
            "handle must reach the PTY while state holds it"
        );
        handle.write(b"echo\n");

        // close() drops TerminalState → the only strong Arc<PtySession>.
        drop(pty);

        // The handle is now dangling-free: upgrade yields None, write no-ops.
        assert!(
            handle.pty.upgrade().is_none(),
            "after the PTY state is dropped the handle must not reach freed memory"
        );
        handle.write(b"must not deref freed memory");
    }
}
