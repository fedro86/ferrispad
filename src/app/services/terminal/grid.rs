//! Terminal screen buffer (grid of cells).
//!
//! Stores the visible terminal content as a 2D grid of cells,
//! each with a character and color attributes. Includes a scrollback
//! ring buffer for history.

use std::collections::VecDeque;

use fltk::enums::Color;

/// Maximum scrollback lines
const MAX_SCROLLBACK: usize = 10_000;

/// The foreground of a cell no program colored: SGR 39, SGR 0 and blank
/// cells. The panel draws it in the theme's terminal text color, so the
/// default text keeps its look; every color a program sets is drawn at a
/// readable contrast instead (T0181). Never drawn as it is: its bits are
/// no FLTK color the palette or an RGB code produces (those end in `00`,
/// or are palette indexes with the top bytes clear).
pub const DEFAULT_FG: Color = Color::from_rgbi(0xFFFF_FFFE);

/// A single cell in the terminal grid
#[derive(Debug, Clone, Copy)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: DEFAULT_FG,
            bg: Color::TransparentBg,
            bold: false,
        }
    }
}

/// Terminal screen buffer.
///
/// Invariant: `rows >= 1 && cols >= 1`. `new` and `resize` clamp a zero
/// dimension to 1, so methods may assume row 0 and column 0 exist.
pub struct TerminalGrid {
    /// Visible grid: rows × cols
    pub cells: Vec<Vec<Cell>>,
    /// Current cursor row (0-indexed)
    pub cursor_row: usize,
    /// Current cursor col (0-indexed)
    pub cursor_col: usize,
    /// Number of visible columns
    pub cols: usize,
    /// Number of visible rows
    pub rows: usize,
    /// Current default foreground color for new chars
    pub current_fg: Color,
    /// Current default background color for new chars
    pub current_bg: Color,
    /// Current bold state
    pub current_bold: bool,
    /// Scrollback ring buffer (oldest at the front). `VecDeque` so trimming the
    /// oldest line is O(1) `pop_front`, not an O(n) `Vec::remove(0)` memmove.
    scrollback: VecDeque<Vec<Cell>>,
    /// Scroll offset from bottom (0 = at bottom, >0 = scrolled up)
    pub scroll_offset: usize,
    /// Scroll region top (inclusive, 0-indexed)
    scroll_top: usize,
    /// Scroll region bottom (inclusive, 0-indexed)
    scroll_bottom: usize,
    /// Whether cursor is visible (tracked from CSI ?25h/l)
    pub cursor_visible: bool,
    /// Current reverse video state (SGR 7)
    pub current_reverse: bool,
    /// Saved cursor position (for DECSC/DECRC)
    saved_cursor: Option<(usize, usize)>,
}

impl TerminalGrid {
    /// Create a new terminal grid with the given dimensions (each at least 1).
    pub fn new(cols: usize, rows: usize) -> Self {
        let (cols, rows) = (cols.max(1), rows.max(1));
        let cells = vec![vec![Cell::default(); cols]; rows];
        Self {
            cells,
            cursor_row: 0,
            cursor_col: 0,
            cols,
            rows,
            current_fg: DEFAULT_FG,
            current_bg: Color::TransparentBg,
            current_bold: false,
            scrollback: VecDeque::new(),
            scroll_offset: 0,
            scroll_top: 0,
            scroll_bottom: rows.saturating_sub(1),
            cursor_visible: true,
            current_reverse: false,
            saved_cursor: None,
        }
    }

    /// Put a character at the current cursor position and advance
    pub fn put_char(&mut self, ch: char) {
        if self.cursor_col >= self.cols {
            // Auto-wrap
            self.cursor_col = 0;
            self.newline();
        }
        if self.cursor_row < self.rows && self.cursor_col < self.cols {
            let (fg, bg) = if self.current_reverse {
                // Reverse video: swap fg and bg
                let visual_bg = if self.current_bg == Color::TransparentBg {
                    Color::XtermBlack
                } else {
                    self.current_bg
                };
                // The default foreground fills as ANSI 7, as it always has.
                let visual_fg = if self.current_fg == DEFAULT_FG {
                    Color::XtermWhite
                } else {
                    self.current_fg
                };
                (visual_bg, visual_fg)
            } else {
                (self.current_fg, self.current_bg)
            };
            self.cells[self.cursor_row][self.cursor_col] = Cell {
                ch,
                fg,
                bg,
                bold: self.current_bold,
            };
            self.cursor_col += 1;
        }
    }

    /// Move to the next line, scrolling if necessary
    pub fn newline(&mut self) {
        if self.cursor_row == self.scroll_bottom {
            self.scroll_up(1);
        } else if self.cursor_row < self.rows.saturating_sub(1) {
            self.cursor_row += 1;
        }
    }

    /// Carriage return — move cursor to column 0
    pub fn carriage_return(&mut self) {
        self.cursor_col = 0;
    }

    /// Scroll the screen up by n lines within the scroll region
    pub fn scroll_up(&mut self, n: usize) {
        // Clamp a hostile repeat count (`ESC[65535S`) before the loop: scrolling
        // a region by more than its height only feeds blank lines, so no real
        // program needs more than `region_height` iterations. Without this a
        // single sequence loops up to 65 535 times (audit M8).
        let region_height = self.scroll_bottom.saturating_sub(self.scroll_top) + 1;
        for _ in 0..n.min(region_height) {
            // Move top line to scrollback (ring buffer: O(1) trim, not remove(0))
            if self.scroll_top == 0 {
                let line = self.cells[0].clone();
                self.scrollback.push_back(line);
                if self.scrollback.len() > MAX_SCROLLBACK {
                    self.scrollback.pop_front();
                }
            }
            // Shift lines up within scroll region
            for r in self.scroll_top..self.scroll_bottom {
                self.cells[r] = self.cells[r + 1].clone();
            }
            // Clear bottom line of scroll region
            self.cells[self.scroll_bottom] = vec![Cell::default(); self.cols];
        }
    }

    /// Scroll the screen down by n lines within the scroll region
    pub fn scroll_down(&mut self, n: usize) {
        // Clamp as in `scroll_up`: past `region_height` the region is all blank.
        let region_height = self.scroll_bottom.saturating_sub(self.scroll_top) + 1;
        for _ in 0..n.min(region_height) {
            for r in (self.scroll_top + 1..=self.scroll_bottom).rev() {
                self.cells[r] = self.cells[r - 1].clone();
            }
            self.cells[self.scroll_top] = vec![Cell::default(); self.cols];
        }
    }

    /// Clear from cursor to end of line
    pub fn clear_line_from_cursor(&mut self) {
        if self.cursor_row < self.rows {
            for c in self.cursor_col..self.cols {
                self.cells[self.cursor_row][c] = Cell::default();
            }
        }
    }

    /// Clear from start of line to cursor
    pub fn clear_line_to_cursor(&mut self) {
        if self.cursor_row < self.rows {
            for c in 0..self.cursor_col.saturating_add(1).min(self.cols) {
                self.cells[self.cursor_row][c] = Cell::default();
            }
        }
    }

    /// Clear entire current line
    pub fn clear_line(&mut self) {
        if self.cursor_row < self.rows {
            self.cells[self.cursor_row] = vec![Cell::default(); self.cols];
        }
    }

    /// Clear from cursor to end of screen
    pub fn clear_screen_from_cursor(&mut self) {
        self.clear_line_from_cursor();
        for r in (self.cursor_row + 1)..self.rows {
            self.cells[r] = vec![Cell::default(); self.cols];
        }
    }

    /// Clear from start of screen to cursor
    pub fn clear_screen_to_cursor(&mut self) {
        self.clear_line_to_cursor();
        for r in 0..self.cursor_row {
            self.cells[r] = vec![Cell::default(); self.cols];
        }
    }

    /// Clear entire screen
    pub fn clear_screen(&mut self) {
        for r in 0..self.rows {
            self.cells[r] = vec![Cell::default(); self.cols];
        }
    }

    /// Set cursor position (1-indexed input, stored 0-indexed)
    pub fn set_cursor(&mut self, row: usize, col: usize) {
        self.cursor_row = row.saturating_sub(1).min(self.rows.saturating_sub(1));
        self.cursor_col = col.saturating_sub(1).min(self.cols.saturating_sub(1));
    }

    /// Move cursor up by n rows
    pub fn cursor_up(&mut self, n: usize) {
        self.cursor_row = self.cursor_row.saturating_sub(n);
    }

    /// Move cursor down by n rows
    pub fn cursor_down(&mut self, n: usize) {
        self.cursor_row = (self.cursor_row + n).min(self.rows.saturating_sub(1));
    }

    /// Move cursor forward by n columns
    pub fn cursor_forward(&mut self, n: usize) {
        self.cursor_col = (self.cursor_col + n).min(self.cols.saturating_sub(1));
    }

    /// Move cursor backward by n columns
    pub fn cursor_backward(&mut self, n: usize) {
        self.cursor_col = self.cursor_col.saturating_sub(n);
    }

    /// Set scroll region (1-indexed input)
    pub fn set_scroll_region(&mut self, top: usize, bottom: usize) {
        let t = top.saturating_sub(1).min(self.rows.saturating_sub(1));
        let b = bottom.saturating_sub(1).min(self.rows.saturating_sub(1));
        if t < b {
            self.scroll_top = t;
            self.scroll_bottom = b;
        }
    }

    /// Reset scroll region to full screen
    pub fn reset_scroll_region(&mut self) {
        self.scroll_top = 0;
        self.scroll_bottom = self.rows.saturating_sub(1);
    }

    /// Save cursor position
    pub fn save_cursor(&mut self) {
        self.saved_cursor = Some((self.cursor_row, self.cursor_col));
    }

    /// Restore cursor position
    pub fn restore_cursor(&mut self) {
        if let Some((r, c)) = self.saved_cursor {
            self.cursor_row = r.min(self.rows.saturating_sub(1));
            self.cursor_col = c.min(self.cols.saturating_sub(1));
        }
    }

    /// Delete n characters at cursor position, shifting remaining chars left
    pub fn delete_chars(&mut self, n: usize) {
        if self.cursor_row < self.rows {
            let row = &mut self.cells[self.cursor_row];
            // Clamp: deleting more than `cols` chars leaves the row all blank.
            for _ in 0..n.min(self.cols) {
                if self.cursor_col < row.len() {
                    row.remove(self.cursor_col);
                    row.push(Cell::default());
                }
            }
        }
    }

    /// Insert n blank characters at cursor position, shifting existing chars right
    pub fn insert_chars(&mut self, n: usize) {
        if self.cursor_row < self.rows {
            let row = &mut self.cells[self.cursor_row];
            // Clamp: inserting more than `cols` blanks leaves the row all blank.
            for _ in 0..n.min(self.cols) {
                if self.cursor_col < row.len() {
                    row.insert(self.cursor_col, Cell::default());
                    row.truncate(self.cols);
                }
            }
        }
    }

    /// Insert n blank lines at cursor row, shifting existing lines down
    pub fn insert_lines(&mut self, n: usize) {
        // Clamp: inserting more than `rows` lines blanks the whole scroll region.
        for _ in 0..n.min(self.rows) {
            if self.cursor_row <= self.scroll_bottom {
                // Remove bottom line of scroll region
                if self.scroll_bottom < self.cells.len() {
                    self.cells.remove(self.scroll_bottom);
                }
                // Insert blank line at cursor
                self.cells
                    .insert(self.cursor_row, vec![Cell::default(); self.cols]);
            }
        }
    }

    /// Delete n lines at cursor row, shifting lines up
    pub fn delete_lines(&mut self, n: usize) {
        // Clamp: deleting more than `rows` lines blanks the whole scroll region.
        for _ in 0..n.min(self.rows) {
            if self.cursor_row <= self.scroll_bottom && self.cursor_row < self.cells.len() {
                self.cells.remove(self.cursor_row);
                // Insert blank line at bottom of scroll region
                let insert_pos = self.scroll_bottom.min(self.cells.len());
                self.cells
                    .insert(insert_pos, vec![Cell::default(); self.cols]);
            }
        }
    }

    /// Erase n characters from cursor position (overwrite with blanks, don't shift)
    pub fn erase_chars(&mut self, n: usize) {
        if self.cursor_row < self.rows {
            // Clamp: erasing past `cols` does nothing but spin the loop.
            for i in 0..n.min(self.cols) {
                let c = self.cursor_col + i;
                if c < self.cols {
                    self.cells[self.cursor_row][c] = Cell::default();
                }
            }
        }
    }

    /// Resize the grid to new dimensions
    pub fn resize(&mut self, new_cols: usize, new_rows: usize) {
        let (new_cols, new_rows) = (new_cols.max(1), new_rows.max(1));
        // Adjust rows
        while self.cells.len() < new_rows {
            self.cells.push(vec![Cell::default(); new_cols]);
        }
        self.cells.truncate(new_rows);

        // Adjust cols in each row
        for row in &mut self.cells {
            row.resize(new_cols, Cell::default());
        }

        self.cols = new_cols;
        self.rows = new_rows;
        self.cursor_row = self.cursor_row.min(new_rows.saturating_sub(1));
        self.cursor_col = self.cursor_col.min(new_cols.saturating_sub(1));
        self.scroll_top = 0;
        self.scroll_bottom = new_rows.saturating_sub(1);
    }

    /// Get scrollback line count
    pub fn scrollback_len(&self) -> usize {
        self.scrollback.len()
    }

    /// Get a scrollback line (0 = oldest)
    pub fn scrollback_line(&self, idx: usize) -> Option<&[Cell]> {
        self.scrollback.get(idx).map(|v| v.as_slice())
    }

    /// Get the scroll region top (0-indexed)
    pub fn scroll_top(&self) -> usize {
        self.scroll_top
    }

    /// Tab stop — advance to next multiple of 8
    pub fn tab(&mut self) {
        let next = ((self.cursor_col / 8) + 1) * 8;
        self.cursor_col = next.min(self.cols.saturating_sub(1));
    }

    /// Backspace — move cursor back one column (no erase)
    pub fn backspace(&mut self) {
        self.cursor_col = self.cursor_col.saturating_sub(1);
    }

    /// Reset all attributes to defaults
    pub fn reset_attrs(&mut self) {
        self.current_fg = DEFAULT_FG;
        self.current_bg = Color::TransparentBg;
        self.current_bold = false;
        self.current_reverse = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_grid() {
        let grid = TerminalGrid::new(80, 24);
        assert_eq!(grid.cols, 80);
        assert_eq!(grid.rows, 24);
        assert_eq!(grid.cursor_row, 0);
        assert_eq!(grid.cursor_col, 0);
        assert_eq!(grid.cells.len(), 24);
        assert_eq!(grid.cells[0].len(), 80);
    }

    #[test]
    fn test_put_char() {
        let mut grid = TerminalGrid::new(80, 24);
        grid.put_char('H');
        grid.put_char('i');
        assert_eq!(grid.cells[0][0].ch, 'H');
        assert_eq!(grid.cells[0][1].ch, 'i');
        assert_eq!(grid.cursor_col, 2);
    }

    #[test]
    fn test_newline_and_scroll() {
        let mut grid = TerminalGrid::new(80, 3);
        grid.put_char('A');
        grid.cursor_row = 2; // Last row
        grid.cursor_col = 0;
        grid.put_char('C');
        grid.newline(); // Should scroll
        assert_eq!(grid.cursor_row, 2);
        assert_eq!(grid.scrollback_len(), 1);
    }

    #[test]
    fn test_clear_line() {
        let mut grid = TerminalGrid::new(80, 24);
        grid.put_char('X');
        grid.put_char('Y');
        grid.clear_line();
        assert_eq!(grid.cells[0][0].ch, ' ');
        assert_eq!(grid.cells[0][1].ch, ' ');
    }

    #[test]
    fn test_set_cursor() {
        let mut grid = TerminalGrid::new(80, 24);
        grid.set_cursor(5, 10); // 1-indexed
        assert_eq!(grid.cursor_row, 4); // 0-indexed
        assert_eq!(grid.cursor_col, 9);
    }

    #[test]
    fn test_resize() {
        let mut grid = TerminalGrid::new(80, 24);
        grid.put_char('A');
        grid.resize(40, 12);
        assert_eq!(grid.cols, 40);
        assert_eq!(grid.rows, 12);
        assert_eq!(grid.cells.len(), 12);
        assert_eq!(grid.cells[0].len(), 40);
        assert_eq!(grid.cells[0][0].ch, 'A');
    }

    #[test]
    fn test_auto_wrap() {
        let mut grid = TerminalGrid::new(3, 2);
        grid.put_char('A');
        grid.put_char('B');
        grid.put_char('C');
        // cursor_col is now 3, which is >= cols
        grid.put_char('D'); // Should wrap to next line
        assert_eq!(grid.cells[1][0].ch, 'D');
    }

    #[test]
    fn test_tab() {
        let mut grid = TerminalGrid::new(80, 24);
        grid.cursor_col = 3;
        grid.tab();
        assert_eq!(grid.cursor_col, 8);
    }

    #[test]
    fn test_delete_chars() {
        let mut grid = TerminalGrid::new(5, 1);
        for ch in "ABCDE".chars() {
            grid.put_char(ch);
        }
        grid.cursor_col = 1;
        grid.delete_chars(1);
        assert_eq!(grid.cells[0][1].ch, 'C');
        assert_eq!(grid.cells[0][2].ch, 'D');
        assert_eq!(grid.cells[0][3].ch, 'E');
        assert_eq!(grid.cells[0][4].ch, ' ');
    }

    // --- T0010 (audit M8): terminal escape-sequence DoS guards ---

    // Deterministic. A hostile `ESC[65535S` (here a huge direct count) must be
    // clamped to the region height, not looped verbatim: scrolling a region by
    // more than its height only feeds blank lines, so at most `rows` real lines
    // can enter scrollback per call. Before the clamp the loop ran the full
    // count and filled the 10 000-line scrollback cap.
    #[test]
    fn scroll_up_clamps_repeat_count_to_grid() {
        let mut grid = TerminalGrid::new(80, 24);
        grid.scroll_up(30_000);
        assert!(
            grid.scrollback_len() <= grid.rows,
            "scroll_up looped its raw count instead of clamping: {} lines in scrollback",
            grid.scrollback_len()
        );
    }

    // Deterministic, no clock (T0044). A flood of line-feeds must trim the
    // scrollback in O(1) per line. The old `Vec::remove(0)` trim was O(cap): on
    // every line-feed it shifted all ~10 000 surviving lines down one slot.
    // Instead of timing that (a wall-clock bound fails on a loaded machine),
    // assert what makes the trim O(1): once the scrollback is full, dropping
    // the oldest line moves *none* of the surviving lines in memory. Any O(n)
    // trim (shift-down, rebuild, re-collect) has to move them, so it fails here
    // at any machine speed or load. `rows == 1` routes every scroll into the trim.
    #[test]
    fn line_feed_flood_trims_without_moving_lines() {
        // Per scrollback line, oldest first: its identity (the line's own heap
        // buffer, stable while the line lives) and the slot holding it.
        fn layout(grid: &TerminalGrid) -> Vec<(*const Cell, *const Vec<Cell>)> {
            grid.scrollback
                .iter()
                .map(|line| (line.as_ptr(), std::ptr::from_ref(line)))
                .collect()
        }

        let mut grid = TerminalGrid::new(80, 1);
        // Fill past the cap, so the buffer has reached its steady-state size.
        for _ in 0..=MAX_SCROLLBACK {
            grid.scroll_up(1);
        }
        let before = layout(&grid);

        // Trim half the history; the newer half survives every trim.
        let trims = MAX_SCROLLBACK / 2;
        for _ in 0..trims {
            grid.scroll_up(1);
        }
        assert_eq!(grid.scrollback_len(), MAX_SCROLLBACK);
        let after = layout(&grid);

        let mut moved = 0;
        for (old_idx, &(line, slot)) in before.iter().enumerate().skip(trims) {
            let (now_line, now_slot) = after[old_idx - trims];
            assert_eq!(line, now_line, "scrollback lost its oldest-first order");
            if slot != now_slot {
                moved += 1;
            }
        }
        assert_eq!(
            moved,
            0,
            "scrollback trimming is not O(1): {trims} trims moved {moved} of {} surviving lines",
            MAX_SCROLLBACK - trims
        );
    }

    // --- T0032: grid row/col math must not underflow on a degenerate size ---

    // `newline` compared the cursor against a raw `rows - 1`, which
    // underflowed on a 0-row grid. Since T0045 such a grid cannot exist
    // (`new` clamps to 1x1); a cursor pushed past the last row must still
    // leave `newline` a no-op rather than panic.
    #[test]
    fn newline_on_zero_row_grid_does_not_underflow() {
        let mut grid = TerminalGrid::new(0, 0);
        grid.cursor_row = 1;
        grid.newline();
        assert_eq!(grid.cursor_row, 1);
    }

    // `clear_line_to_cursor` bounded its loop with a raw `cols - 1`, which
    // underflowed on a 0-col grid. Since T0045 the grid is clamped to one
    // column; clearing must work on it and not panic.
    #[test]
    fn clear_line_to_cursor_on_zero_col_grid_does_not_underflow() {
        let mut grid = TerminalGrid::new(0, 1);
        assert_eq!(grid.cols, 1);
        grid.put_char('x');
        grid.clear_line_to_cursor();
        assert_eq!(grid.cells[0][0].ch, ' ');
    }

    // Pins the normal behaviour across the T0032 change: columns 0..=cursor are
    // cleared (inclusive), the rest of the line is untouched.
    #[test]
    fn clear_line_to_cursor_clears_through_cursor_inclusive() {
        let mut grid = TerminalGrid::new(5, 1);
        for ch in "ABCDE".chars() {
            grid.put_char(ch);
        }
        grid.cursor_col = 2;
        grid.clear_line_to_cursor();
        let line: String = grid.cells[0].iter().map(|c| c.ch).collect();
        assert_eq!(line, "   DE");
    }

    // --- T0045: a grid is never smaller than 1x1 ---

    // A fresh 0x0 grid starts with `cursor_row == scroll_bottom == 0`, so the
    // first `newline()` scrolls and `scroll_up` indexes `cells[0]` on an empty
    // Vec: index out of bounds. `new` must clamp the size instead.
    #[test]
    fn newline_on_fresh_zero_size_grid_does_not_panic() {
        let mut grid = TerminalGrid::new(0, 0);
        grid.newline();
        assert_eq!((grid.cols, grid.rows), (1, 1));
    }

    // Same invariant through `resize`.
    #[test]
    fn resize_to_zero_clamps_to_one() {
        let mut grid = TerminalGrid::new(80, 24);
        grid.resize(0, 0);
        grid.put_char('x');
        grid.newline();
        assert_eq!((grid.cols, grid.rows), (1, 1));
    }
}
