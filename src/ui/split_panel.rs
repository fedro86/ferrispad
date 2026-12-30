//! Split panel UI for displaying side-by-side content views.
//!
//! Used for showing diffs, AI suggestions, and file comparisons.
//! Plugin-driven via the Widget API.

use super::line_numbers;
use crate::ui::color::fltk_rgb;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use fltk::{
    app,
    app::Sender,
    button::Button,
    enums::{Align, Color, Event, Font, FrameType, Key, Shortcut},
    frame::Frame,
    group::Flex,
    prelude::*,
    text::{StyleTableEntryExt, TextAttr, TextBuffer, TextDisplay, TextEditor},
};

use super::color::ThemeRgb;
use super::dialogs::{DialogTheme, SCROLLBAR_SIZE, show_themed_choice};
use super::divider::{self, DockEdge, DragAxis};
use super::scrollbar::{style_scrollbars, text_display_vscroll_value};
use super::theme::{PanelTheme, Themeable};
use crate::app::Message;
use crate::app::domain::DocumentId;
use crate::app::domain::reading_order::ReadingOrder;
use crate::app::plugins::widgets::{
    HighlightColor, LineHighlight, SplitDisplayMode, SplitPane, SplitViewAction, SplitViewRequest,
};
use crate::app::services::bidi::set_paragraph_rtl;

/// The scroll-sync half of a pane's event handler (FLTK's `handle()`
/// replaces rather than stacks, so each pane installs one combined handler).
/// A mouse-wheel notch scrolls both panes by 3 lines; a release — the end of
/// a scrollbar drag — aligns `other` with `this`. `syncing` guards against
/// re-entry while the other pane scrolls. Returns whether the event was
/// consumed (wheel: yes; release: no, so FLTK finishes handling it).
fn sync_scroll<A: DisplayExt, B: DisplayExt>(
    this: &mut A,
    other: &mut B,
    syncing: &Cell<bool>,
    event: Event,
    sender: &Sender<Message>,
) -> bool {
    if syncing.get() {
        return false;
    }
    match event {
        Event::MouseWheel => {
            // Ctrl + wheel zooms both panes with the editor (T0219).
            if let crate::ui::zoom_input::WheelOutcome::Zoom(step) =
                crate::ui::zoom_input::wheel_event()
            {
                if let Some(step) = step {
                    sender.send(Message::Zoom(step));
                }
                return true;
            }
            syncing.set(true);
            let delta = match app::event_dy() {
                app::MouseWheel::Up => -3,
                app::MouseWheel::Down => 3,
                _ => 0,
            };
            let current = text_display_vscroll_value(this) as i32;
            let new_line = (current + delta).max(1);
            this.scroll(new_line, 0);
            other.scroll(new_line, 0);
            syncing.set(false);
            true
        }
        Event::Released => {
            syncing.set(true);
            let val = text_display_vscroll_value(this) as i32;
            other.scroll(val, 0);
            syncing.set(false);
            false
        }
        _ => false,
    }
}

/// Whether the key FLTK is handling would change the text of a `TextEditor`
/// (T0238): text, typed or from an input method, or one of the editor's own
/// editing keys. Moving, selecting, copying and the menu's other shortcuts
/// do not. Ctrl+X, V, Z and Y are read from the text too: with two keyboard
/// layouts the key can name another letter (T0057).
fn key_edits_text() -> bool {
    if app::compose().is_some() {
        app::compose_reset(); // nothing of it is kept for the next widget
        return true;
    }
    let state = app::event_state();
    let ctrl = state.contains(Shortcut::Ctrl);
    let command = ctrl || state.contains(Shortcut::Meta);
    match app::event_key() {
        Key::Enter | Key::KPEnter | Key::BackSpace | Key::Delete => true,
        Key::Insert => !ctrl, // Ctrl+Insert copies
        Key::Tab => !command && !state.contains(Shortcut::Alt),
        // FLTK binds Shift with Z alone: Ctrl+Shift+Y is free for the menu.
        key if command => {
            let keys: &[char] = if state.contains(Shortcut::Shift) {
                &['z', '?']
            } else {
                &['z', 'x', 'v', 'y', '/', '?']
            };
            let text = app::event_text();
            keys.iter().any(|&c| {
                key == Key::from_char(c)
                    || (c.is_ascii_lowercase() && text.as_bytes() == [c as u8 & 0x1f])
            })
        }
        _ => false,
    }
}

/// The read-only half of the right pane's event handler (T0238), called
/// before FLTK's own. Returns whether the event ends here: a key or a paste
/// (the middle button and a drop paste too) that would change the text.
///
/// `in_fltk` is the panes' `syncing` flag: while it is set, the pane's
/// handler leaves the event to FLTK.
fn guard_read_only(pane: &mut TextEditor, in_fltk: &Cell<bool>, event: Event) -> bool {
    let run_fltk = |pane: &mut TextEditor| {
        in_fltk.set(true);
        pane.handle_event(event);
        in_fltk.set(false);
    };
    match event {
        Event::KeyDown => key_edits_text(),
        Event::Paste => true,
        // FLTK's right-click menu has Cut and Paste, and both remove the
        // selection at once: put it back.
        Event::Push if app::event_button() == 3 => {
            if in_fltk.get() {
                return false;
            }
            let length = pane.buffer().map(|b| b.length());
            run_fltk(pane);
            if let Some(mut buffer) = pane.buffer()
                && Some(buffer.length()) != length
            {
                let _ = buffer.undo();
            }
            true
        }
        // FLTK scrolls first, then `sync_scroll`, as in the other pane.
        Event::MouseWheel if !in_fltk.get() => {
            run_fltk(pane);
            false
        }
        _ => false,
    }
}

/// Maximum style entries for the split view style table.
/// Uses ASCII chars 'A' (65) through '~' (126) = 62 entries.
/// This accommodates ~10 syntax colors × 6 diff backgrounds + 6 base entries.
const MAX_STYLE_ENTRIES: usize = 62;

/// Diff background type for style combination lookup.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum DiffBg {
    Normal,
    Added,
    Removed,
    Modified,
    AddedEmphasis,
    RemovedEmphasis,
}

impl DiffBg {
    /// Base style char index (0-based) for fallback when no syntax color is available.
    fn base_index(self) -> usize {
        match self {
            DiffBg::Normal => 0,
            DiffBg::Added => 1,
            DiffBg::Removed => 2,
            DiffBg::Modified => 3,
            DiffBg::AddedEmphasis => 4,
            DiffBg::RemovedEmphasis => 5,
        }
    }
}

/// The backgrounds of a pane's text, in [`DiffBg::base_index`] order.
fn diff_backgrounds(is_dark: bool, theme_bg: (u8, u8, u8)) -> [(u8, u8, u8); 6] {
    if is_dark {
        [
            theme_bg,
            (20, 60, 20),
            (60, 20, 20),
            (60, 50, 10),
            (40, 100, 40),
            (100, 40, 40),
        ]
    } else {
        [
            theme_bg,
            (200, 255, 200),
            (255, 200, 200),
            (255, 255, 200),
            (150, 255, 150),
            (255, 150, 150),
        ]
    }
}

/// Builds a combined style table that merges syntax foreground colors with diff background colors.
struct SyntaxDiffMap {
    /// Maps (fg_r, fg_g, fg_b, diff_bg_variant) → style char
    combos: HashMap<(u8, u8, u8, u8), char>,
    entries: Vec<StyleTableEntryExt>,
    font: Font,
    font_size: i32,
}

impl SyntaxDiffMap {
    /// Create a new map, seeded with the 6 base diff styles.
    fn new(
        is_dark: bool,
        theme_bg: (u8, u8, u8),
        theme_fg: (u8, u8, u8),
        font: Font,
        font_size: i32,
    ) -> Self {
        let fg = fltk_rgb(theme_fg.0, theme_fg.1, theme_fg.2);
        // 'A' to 'F': normal, added, removed, modified, and the emphasis of
        // added and removed.
        let entries = diff_backgrounds(is_dark, theme_bg)
            .map(|(r, g, b)| StyleTableEntryExt {
                color: fg,
                font,
                size: font_size,
                attr: TextAttr::BgColor,
                bgcolor: fltk_rgb(r, g, b),
            })
            .to_vec();

        Self {
            combos: HashMap::new(),
            entries,
            font,
            font_size,
        }
    }

    /// Get the background Color for a DiffBg variant from the base entries.
    fn diff_bgcolor(&self, diff: DiffBg) -> Color {
        self.entries[diff.base_index()].bgcolor
    }

    /// Get or create a style char that combines `syntax_fg` with `diff_bg`.
    /// Returns the base diff-only char as fallback if the table is full.
    fn get_or_insert(&mut self, syntax_fg: Color, diff: DiffBg) -> char {
        let (fr, fg, fb) = {
            let (r, g, b) = syntax_fg.to_rgb();
            (r, g, b)
        };
        let key = (fr, fg, fb, diff.base_index() as u8);

        if let Some(&ch) = self.combos.get(&key) {
            return ch;
        }

        // Check if we have room for a new entry
        if self.entries.len() >= MAX_STYLE_ENTRIES {
            // Overflow: fall back to diff-only style
            return (b'A' + diff.base_index() as u8) as char;
        }

        let ch = (b'A' + self.entries.len() as u8) as char;
        self.entries.push(StyleTableEntryExt {
            color: syntax_fg,
            font: self.font,
            size: self.font_size,
            attr: TextAttr::BgColor,
            bgcolor: self.diff_bgcolor(diff),
        });
        self.combos.insert(key, ch);
        ch
    }

    /// Return the DiffBg variant index for each entry (parallel to entries vec).
    /// First 6 entries are always [0,1,2,3,4,5]; additional entries
    /// carry the DiffBg index from their combo key.
    fn diff_bg_indices(&self) -> Vec<u8> {
        let mut indices: Vec<u8> = (0..6.min(self.entries.len() as u8)).collect();
        // For entries beyond the 6 base ones, look up via combos
        // Combos map (fr,fg,fb, diff_idx) → char. Invert: char → diff_idx.
        let mut char_to_diff: HashMap<char, u8> = HashMap::new();
        for (&(_fr, _fg, _fb, diff_idx), &ch) in &self.combos {
            char_to_diff.insert(ch, diff_idx);
        }
        for i in 6..self.entries.len() {
            let ch = (b'A' + i as u8) as char;
            indices.push(*char_to_diff.get(&ch).unwrap_or(&0));
        }
        indices
    }

    /// Consume into the final style table.
    fn into_entries(self) -> Vec<StyleTableEntryExt> {
        self.entries
    }
}

/// Merge a pane's syntax style bytes with its diff backgrounds: for each
/// byte, look up the syntax foreground in `main_style_table` (style char
/// `'A' + index`) and combine it with that byte's diff background. Positions
/// with no usable syntax style get the diff-only base style.
fn combine_syntax_diff(
    syntax_bytes: &[u8],
    diff_map: &[DiffBg],
    main_style_table: &[StyleTableEntryExt],
    sdm: &mut SyntaxDiffMap,
) -> String {
    let mut combined = Vec::with_capacity(diff_map.len());

    for (i, &diff_bg) in diff_map.iter().enumerate() {
        // Syntax foreground from the main style table. Every step is checked:
        // past the end of the syntax string, a byte below 'A', or an index
        // outside the table all mean "no syntax colour here".
        let syntax_fg = syntax_bytes
            .get(i)
            .and_then(|byte| byte.checked_sub(b'A'))
            .and_then(|idx| main_style_table.get(usize::from(idx)))
            .map(|entry| entry.color);

        let ch = match syntax_fg {
            Some(fg) => sdm.get_or_insert(fg, diff_bg),
            None => (b'A' + diff_bg.base_index() as u8) as char,
        };
        combined.push(ch as u8);
    }

    String::from_utf8(combined).unwrap_or_default()
}

/// Build the diff-background map for a pane: for each byte position in `text`,
/// determine which DiffBg applies based on the line highlights.
fn build_diff_map(text: &str, highlights: &[LineHighlight]) -> Vec<DiffBg> {
    let mut map = vec![DiffBg::Normal; text.len()];

    // Pre-compute line start offsets
    let mut line_starts: Vec<usize> = vec![0];
    for (i, ch) in text.bytes().enumerate() {
        if ch == b'\n' && i + 1 < text.len() {
            line_starts.push(i + 1);
        }
    }

    for hl in highlights {
        let base_diff = match hl.color {
            HighlightColor::Added => DiffBg::Added,
            HighlightColor::Removed => DiffBg::Removed,
            HighlightColor::Modified => DiffBg::Modified,
            HighlightColor::Rgb(_, _, _) => DiffBg::Added,
        };
        let emphasis_diff = match hl.color {
            HighlightColor::Added => DiffBg::AddedEmphasis,
            HighlightColor::Removed => DiffBg::RemovedEmphasis,
            _ => base_diff,
        };

        let target_line = hl.line as usize;
        if target_line == 0 || target_line > line_starts.len() {
            continue;
        }

        let line_start = line_starts[target_line - 1];
        let line_end = text[line_start..]
            .find('\n')
            .map(|pos| line_start + pos)
            .unwrap_or(text.len());

        for d in &mut map[line_start..line_end] {
            *d = base_diff;
        }

        for span in &hl.spans {
            let span_start = line_start + span.start as usize;
            let span_end = (line_start + span.end as usize)
                .min(line_end)
                .min(map.len());
            if span_start < span_end && span_start < map.len() {
                for d in &mut map[span_start..span_end] {
                    *d = emphasis_diff;
                }
            }
        }
    }

    map
}

/// Build one pane's style string: its diff backgrounds, merged with the
/// syntax foregrounds from `syntax_bytes` when syntax info is available, or
/// the diff-only base styles when it is not.
fn pane_style_string(
    content: &str,
    highlights: &[LineHighlight],
    syntax_bytes: Option<&[u8]>,
    main_style_table: &[StyleTableEntryExt],
    sdm: &mut SyntaxDiffMap,
) -> String {
    if content.is_empty() {
        return String::new();
    }

    let diff_map = build_diff_map(content, highlights);

    match syntax_bytes {
        Some(bytes) => combine_syntax_diff(bytes, &diff_map, main_style_table, sdm),
        // No syntax info: fall back to diff-only highlighting
        None => diff_map
            .iter()
            .map(|d| (b'A' + d.base_index() as u8) as char)
            .collect(),
    }
}

/// Height of the split panel header
const HEADER_HEIGHT: i32 = 24;

/// Height of the pane labels
const LABEL_HEIGHT: i32 = 20;

/// Height of the action button bar
const ACTION_BAR_HEIGHT: i32 = 34;

/// Default height of the split panel content area
const DEFAULT_CONTENT_HEIGHT: i32 = 250;

/// Default docked panel height: header + labels + content + action bar.
const DEFAULT_DOCKED_HEIGHT: i32 =
    HEADER_HEIGHT + LABEL_HEIGHT + DEFAULT_CONTENT_HEIGHT + ACTION_BAR_HEIGHT;

/// Smallest height the divider can drag the docked panel to.
const MIN_DOCKED_HEIGHT: i32 = 100;

/// The docked (non-tab) panel height. The panel owns this value so that every
/// path that re-docks it (show, mode toggle) restores what the user dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DockedHeight {
    height: i32,
}

impl Default for DockedHeight {
    fn default() -> Self {
        Self {
            height: DEFAULT_DOCKED_HEIGHT,
        }
    }
}

impl DockedHeight {
    /// The height to give the docked panel.
    fn get(self) -> i32 {
        self.height
    }

    /// A divider drag to `mouse_y` inside a parent column spanning
    /// `col_y..col_y + col_h`: stores and returns the clamped height. The
    /// panel takes at most half the column, but never less than
    /// [`MIN_DOCKED_HEIGHT`] (the minimum wins in a very short column).
    fn drag_to(&mut self, mouse_y: i32, col_y: i32, col_h: i32) -> i32 {
        self.height = divider::dragged_size(
            mouse_y,
            col_y,
            col_h,
            DockEdge::End,
            MIN_DOCKED_HEIGHT,
            col_h / 2,
        );
        self.height
    }
}

/// Scrollbar marker data for one pane: (line, color) pairs, shared with the
/// content row's draw callback.
type Markers = Rc<RefCell<Vec<(u32, HighlightColor)>>>;

/// Create an (unlabelled) pane label frame in the current group.
/// `Pane::new` sets its text.
fn new_pane_label() -> Frame {
    let mut label = Frame::default();
    label.set_frame(FrameType::FlatBox);
    label.set_label_size(11);
    label.set_label_font(Font::HelveticaBold);
    label.set_align(Align::Left | Align::Inside);
    label
}

/// One side of the split view: its display widget, text and style buffers,
/// label and scrollbar markers. The left pane is a `TextDisplay`; the right
/// pane is a `TextEditor` so a request can make it editable.
struct Pane<D: DisplayExt> {
    /// Text display widget
    display: D,
    /// Content buffer
    buffer: TextBuffer,
    /// Style buffer (one style char per content byte)
    style_buffer: TextBuffer,
    /// Label above the pane (e.g. HEAD / Working Copy)
    label: Frame,
    /// Label text used when a request leaves the pane's label empty
    default_label: &'static str,
    /// Scrollbar marker data: (line, color) pairs
    markers: Markers,
    /// The line numbers' size at 100 % (FLTK's default); drawn zoomed
    /// with the text (T0219).
    linenumber_base_size: i32,
    /// Whether the loaded side shows line numbers.
    show_linenumbers: bool,
}

impl<D: DisplayExt> Pane<D> {
    /// Wire `display` up as a pane. `label` must already sit in the labels
    /// row, and `display` must have been created inside the content row.
    fn new(mut display: D, mut label: Frame, default_label: &'static str) -> Self {
        label.set_label(&format!("  {default_label}"));

        let buffer = TextBuffer::default();
        display.set_buffer(buffer.clone());
        display.set_frame(FrameType::FlatBox);
        display.set_text_font(Font::Courier);
        display.set_text_size(13);
        display.set_linenumber_width(line_numbers::MIN_WIDTH);

        Self {
            linenumber_base_size: display.linenumber_size(),
            display,
            buffer,
            style_buffer: TextBuffer::default(),
            label,
            default_label,
            markers: Rc::new(RefCell::new(Vec::new())),
            show_linenumbers: false,
        }
    }

    /// Show one side of a request: its content, label and line-number gutter.
    fn load(&mut self, side: &SplitPane) {
        self.buffer.set_text(&side.content);
        let label = if side.label.is_empty() {
            self.default_label
        } else {
            side.label.as_str()
        };
        self.label.set_label(&format!("  {label}"));
        self.show_linenumbers = side.line_numbers;
        self.size_gutter();
    }

    /// The gutter sized for this side's largest line number in the line
    /// numbers' current size, like the editor's (T0107), or none.
    fn size_gutter(&mut self) {
        let width = if self.show_linenumbers {
            line_numbers::gutter_width(
                self.buffer.count_lines(0, self.buffer.length()) as usize,
                self.display.linenumber_font(),
                self.display.linenumber_size(),
            )
        } else {
            0
        };
        if self.display.linenumber_width() != width {
            self.display.set_linenumber_width(width);
        }
    }

    /// Draw the line numbers at the view zoom `percent` (T0219), as the
    /// editor's, and size the gutter for them.
    fn set_zoom(&mut self, percent: u32) {
        let size = crate::app::domain::zoom::zoomed_size(self.linenumber_base_size, percent);
        if self.display.linenumber_size() != size {
            self.display.set_linenumber_size(size);
        }
        self.size_gutter();
    }

    /// Set the pane's text font and size.
    fn set_font(&mut self, font: Font, size: i32) {
        self.display.set_text_font(font);
        self.display.set_text_size(size);
    }

    /// Fill the style buffer with combined syntax+diff highlighting for
    /// `side`, registering any new style combinations in `sdm`.
    fn apply_syntax_diff(
        &mut self,
        side: &SplitPane,
        syntax_result: Option<&crate::app::services::syntax::FullHighlightResult>,
        main_style_table: &[StyleTableEntryExt],
        sdm: &mut SyntaxDiffMap,
    ) {
        let style_string = pane_style_string(
            &side.content,
            &side.highlights,
            syntax_result.map(|result| result.style_string.as_bytes()),
            main_style_table,
            sdm,
        );
        self.style_buffer.set_text(&style_string);
    }

    /// Attach `table` as the pane's style table, over its style buffer.
    fn set_style_table(&mut self, table: Vec<StyleTableEntryExt>) {
        self.display
            .set_highlight_data_ext(self.style_buffer.clone(), table);
    }

    /// Replace the scrollbar markers with one per highlighted line.
    fn set_markers(&self, highlights: &[LineHighlight]) {
        *self.markers.borrow_mut() = highlights.iter().map(|h| (h.line, h.color)).collect();
    }

    /// Empty the content and style buffers.
    fn clear(&mut self) {
        self.buffer.set_text("");
        self.style_buffer.set_text("");
    }

    /// Apply theme colors to the label, display, line numbers and scrollbars.
    fn apply_theme(
        &mut self,
        theme: &DialogTheme,
        label_bg: Color,
        label_text: Color,
        editor_bg: Color,
        linenumber_bg: Color,
    ) {
        self.label.set_color(label_bg);
        self.label.set_label_color(label_text);

        self.display.set_color(editor_bg);
        self.display.set_text_color(theme.text);
        self.display.set_linenumber_bgcolor(linenumber_bg);
        self.display.set_linenumber_fgcolor(theme.text_dim);

        self.display.set_scrollbar_size(SCROLLBAR_SIZE);
        style_scrollbars(&self.display, theme.scroll_track, theme.scroll_thumb);
    }
}

/// Split panel widget for showing side-by-side content
pub struct SplitPanel {
    /// The outer container (Flex column)
    pub container: Flex,
    /// Draggable divider between editor and split panel (4px, managed externally).
    /// None until `create_divider()` is called from main_window.rs.
    pub divider: Option<Frame>,
    /// Header frame showing title
    header: Frame,
    /// Left pane (read-only TextDisplay)
    left: Pane<TextDisplay>,
    /// Right pane (TextEditor used as display; read-only controlled via handle closure)
    right: Pane<TextEditor>,
    /// Whether the right pane is currently read-only (shared with handle closure)
    right_read_only: Rc<Cell<bool>>,
    /// Labels row (HEAD / Working Copy)
    labels_row: Flex,
    /// Content row (holds left and right displays)
    content_row: Flex,
    /// Action button bar
    action_bar: Flex,
    /// Message sender
    sender: Sender<Message>,
    /// Current session ID
    session_id: Option<u32>,
    /// The document whose text it shows, if one is open (T0231).
    document: Option<DocumentId>,
    /// Whether panel is currently visible
    visible: bool,
    /// Dark mode flag
    is_dark: bool,
    /// Cached theme background for button rebuilds
    theme_bg: (u8, u8, u8),
    /// Whether the split panel is currently in tab mode (full editor area)
    /// Shared with the parent's resize callback (`follow_parent`, T0142).
    is_tab_mode: Rc<Cell<bool>>,
    /// Height of the docked (non-tab) panel, as last dragged by the user
    docked_height: DockedHeight,
    /// Cached diff title for tab bar display
    diff_title: String,
    /// Cached action definitions for rebuilding buttons after toggle
    cached_actions: Vec<SplitViewAction>,
    /// Cached session ID for action button rebuilds
    cached_session_id: u32,
    /// Editor font (from user settings), used in tab mode
    editor_font: Font,
    /// Editor font size (from user settings), used in tab mode
    editor_font_size: i32,
    /// The view zoom in percent (T0219): the line numbers follow it, the
    /// text follows `editor_font_size`, already zoomed.
    zoom_percent: u32,
    /// Cached style table for reapplying on mode toggle (font changes)
    cached_style_table: Vec<StyleTableEntryExt>,
    /// DiffBg variant index for each cached style entry (parallel vec).
    /// Used to rebuild bgcolors on theme change.
    cached_diff_bg_indices: Vec<u8>,
    /// Total line count in the aligned diff (same for both panes)
    marker_total_lines: Rc<Cell<u32>>,
    /// Whether markers are in dark mode
    markers_dark: Rc<Cell<bool>>,
}

impl SplitPanel {
    /// The document whose text the next request shows (T0231), and its
    /// reading order, the panes' too. Before the request: showing it scrolls
    /// the panes to its first change.
    pub fn set_document(&mut self, document: Option<DocumentId>, order: ReadingOrder) {
        self.document = document;
        self.set_reading_order(order);
    }

    /// The document whose text it shows, if one is open.
    pub fn document(&self) -> Option<DocumentId> {
        self.document
    }

    /// Lay both panes out in `order` (T0231). They are read side by side: a
    /// change shows the lines' start in both, and follows no cursor.
    pub fn set_reading_order(&mut self, order: ReadingOrder) {
        set_paragraph_rtl(&mut self.left.display, order.is_rtl());
        set_paragraph_rtl(&mut self.right.display, order.is_rtl());
    }

    /// The panes' widgets, to compare with the focus only.
    pub(super) fn pane_ptrs(&self) -> [usize; 2] {
        [
            self.left.display.as_widget_ptr() as usize,
            self.right.display.as_widget_ptr() as usize,
        ]
    }

    /// Whether the keyboard is in one of the panes.
    pub fn has_focus(&self) -> bool {
        app::focus().is_some_and(|w| self.pane_ptrs().contains(&(w.as_widget_ptr() as usize)))
    }

    /// The text of the pane the keyboard is in, and the widget that edits it:
    /// `None` in a read-only pane (T0250).
    pub fn focused_text(&self) -> Option<(TextBuffer, Option<TextEditor>)> {
        let focus = app::focus()?.as_widget_ptr() as usize;
        let [left, right] = self.pane_ptrs();
        if focus == left {
            Some((self.left.buffer.clone(), None))
        } else if focus == right {
            let editable = !self.right_read_only.get();
            let editor = editable.then(|| self.right.display.clone());
            Some((self.right.buffer.clone(), editor))
        } else {
            None
        }
    }

    /// Update the editor font + size used by both panes.
    /// Picked up by `update_display_fonts()` on the next mode toggle and applied
    /// directly to the panes here for the current view.
    pub fn set_code_font(&mut self, font: Font, size: i32) {
        self.editor_font = font;
        self.editor_font_size = size.clamp(6, 96);
        self.update_display_fonts();
    }

    /// The view zoom (T0219): `size` is the editor's font size at
    /// `percent`, for the panes' text; their line numbers are drawn at
    /// `percent` of their own size and the gutters resized. Redraws.
    pub fn set_zoom(&mut self, font: Font, size: i32, percent: u32) {
        self.zoom_percent = percent;
        self.left.set_zoom(percent);
        self.right.set_zoom(percent);
        self.set_code_font(font, size);
        self.container.redraw();
    }

    /// The panes' line numbers: (size, gutter width) of the left and the
    /// right pane. For tests.
    pub fn linenumber_metrics(&self) -> [(i32, i32); 2] {
        [
            (
                self.left.display.linenumber_size(),
                self.left.display.linenumber_width(),
            ),
            (
                self.right.display.linenumber_size(),
                self.right.display.linenumber_width(),
            ),
        ]
    }

    /// The left and the right pane. For tests.
    pub fn panes(&self) -> (TextDisplay, TextEditor) {
        (self.left.display.clone(), self.right.display.clone())
    }

    /// Create a new split panel
    pub fn new(sender: Sender<Message>) -> Self {
        let mut container = Flex::default().column();
        container.set_frame(FrameType::FlatBox);
        container.set_margin(0);
        container.set_pad(0);

        // Header bar with title
        let mut header = Frame::default();
        header.set_frame(FrameType::FlatBox);
        header.set_label_font(Font::HelveticaBold);
        header.set_label_size(12);
        header.set_align(Align::Left | Align::Inside);
        header.set_label("  Split View");
        container.fixed(&header, HEADER_HEIGHT);

        // Action button bar (between header and content)
        let mut action_bar = Flex::default().row();
        action_bar.set_frame(FrameType::FlatBox);
        action_bar.set_margin(8);
        action_bar.set_pad(4);

        Frame::default(); // spacer

        action_bar.end();
        container.fixed(&action_bar, ACTION_BAR_HEIGHT);

        // Labels row (side by side)
        let mut labels_row = Flex::default().row();
        labels_row.set_frame(FrameType::FlatBox);
        labels_row.set_margin(0);
        labels_row.set_pad(0);

        let left_label = new_pane_label();
        let right_label = new_pane_label();

        labels_row.end();
        container.fixed(&labels_row, LABEL_HEIGHT);

        // Content row: left and right text displays side by side
        let mut content_row = Flex::default().row();
        content_row.set_frame(FrameType::BorderBox);
        content_row.set_margin(2);
        content_row.set_pad(1); // 1px gap between panes

        let mut left = Pane::new(TextDisplay::default(), left_label, "Left");
        let mut right = Pane::new(TextEditor::default(), right_label, "Right");

        content_row.end();

        container.end();
        container.hide();

        // The panes scroll by lines, so a line has to be at one height in both.
        crate::app::services::bidi::same_rows(&left.display, &right.display);

        // Read-only flag shared between SplitPanel and the right pane's handle closure
        let right_read_only = Rc::new(Cell::new(true));

        // Event-driven synchronized scrolling (mouse wheel + scrollbar drag),
        // one combined handler per pane; see `sync_scroll`.
        let syncing = Rc::new(Cell::new(false));

        {
            let flag = syncing.clone();
            let mut other = right.display.clone();
            left.display
                .handle(move |disp, event| sync_scroll(disp, &mut other, &flag, event, &sender));
        }

        // Right pane handler: combines read-only blocking + scroll sync
        {
            let flag = syncing;
            let read_only = right_read_only.clone();
            let mut other = left.display.clone();
            right.display.handle(move |ed, event| {
                if read_only.get() && guard_read_only(ed, &flag, event) {
                    return true;
                }
                sync_scroll(ed, &mut other, &flag, event, &sender)
            });
            // Read-only, as `right_read_only` starts: see `set_right_editable`.
            right.display.super_handle_first(false);
        }

        Self {
            container,
            divider: None,
            header,
            left,
            right,
            right_read_only,
            labels_row,
            content_row,
            action_bar,
            sender,
            session_id: None,
            document: None,
            visible: false,
            is_dark: true,
            theme_bg: (30, 30, 30),
            is_tab_mode: Rc::new(Cell::new(false)),
            docked_height: DockedHeight::default(),
            diff_title: String::new(),
            cached_actions: Vec::new(),
            cached_session_id: 0,
            editor_font: Font::Courier,
            editor_font_size: 13,
            zoom_percent: crate::app::domain::zoom::ZOOM_DEFAULT,
            cached_style_table: Vec::new(),
            cached_diff_bg_indices: Vec::new(),
            marker_total_lines: Rc::new(Cell::new(0)),
            markers_dark: Rc::new(Cell::new(false)),
        }
    }

    /// Get a reference to the container widget for layout
    pub fn widget(&self) -> &Flex {
        &self.container
    }

    /// Create the draggable divider widget (standalone).
    /// Call this within the parent Flex group BEFORE creating the SplitPanel,
    /// so the divider appears above the split panel in the column layout.
    /// Assign the returned Frame to `split_panel.divider` after construction.
    pub fn new_divider(sender: Sender<Message>) -> Frame {
        divider::new_divider(sender, DragAxis::Y, Message::SplitViewResize)
    }

    /// Show split view with syntax highlighting overlaid on diff backgrounds.
    ///
    /// `left_syntax` / `right_syntax` are the syntect style strings (one char per byte of content).
    /// `main_style_table` is the editor's style table mapping style chars → foreground colors.
    #[allow(clippy::too_many_arguments)]
    pub fn show_request_with_syntax(
        &mut self,
        session_id: u32,
        request: &SplitViewRequest,
        left_syntax: Option<&crate::app::services::syntax::FullHighlightResult>,
        right_syntax: Option<&crate::app::services::syntax::FullHighlightResult>,
        main_style_table: &[StyleTableEntryExt],
        theme_bg: (u8, u8, u8),
        theme_fg: (u8, u8, u8),
        font: Font,
        font_size: i32,
    ) {
        // Store font settings for later use (show_existing, refresh_action_buttons)
        self.editor_font = font;
        self.editor_font_size = font_size;

        // Set up common state (title, labels, buffers, actions) — same as show_request
        self.session_id = Some(session_id);
        self.is_tab_mode
            .set(request.display_mode == SplitDisplayMode::Tab);
        self.diff_title = request.title.clone();
        self.cached_actions = request.actions.clone();
        self.cached_session_id = session_id;

        if !request.title.is_empty() {
            self.header.set_label(&format!(
                "  {}",
                crate::ui::dialogs::plugin_text_label(&request.title)
            ));
        } else {
            self.header.set_label("  Split View");
        }

        // The line numbers at the zoom before the gutters are sized (T0219).
        self.left.set_zoom(self.zoom_percent);
        self.right.set_zoom(self.zoom_percent);
        self.left.load(&request.left);
        self.right.load(&request.right);

        // Both modes follow the user's editor font; panel mode no longer hardcodes
        // (Font::Courier, 13) so custom fonts (Consolas, Fira Code, ...) propagate
        // through the diff viewer too.
        self.left.set_font(font, font_size);
        self.right.set_font(font, font_size);

        // Build combined syntax+diff style table, shared by both panes
        let mut sdm = SyntaxDiffMap::new(self.is_dark, theme_bg, theme_fg, font, font_size);
        self.left
            .apply_syntax_diff(&request.left, left_syntax, main_style_table, &mut sdm);
        self.right
            .apply_syntax_diff(&request.right, right_syntax, main_style_table, &mut sdm);

        // Cache diff bg indices before consuming the map, then cache and
        // apply the style table to both panes
        self.cached_diff_bg_indices = sdm.diff_bg_indices();
        self.cached_style_table = sdm.into_entries();
        self.apply_cached_style_table();

        // Set right pane editability based on request
        self.set_right_editable(!request.right.read_only);

        // Rebuild action buttons
        self.rebuild_action_buttons(&request.actions, session_id);

        // Show the panel
        self.container.show();
        self.visible = true;

        self.update_tab_mode_colors();

        // Scroll to the first changed line (or top if no highlights)
        let first_change_line = request
            .left
            .highlights
            .iter()
            .chain(request.right.highlights.iter())
            .map(|h| h.line)
            .min()
            .unwrap_or(1)
            .saturating_sub(3) as i32; // 3 lines of context above
        self.left.display.scroll(first_change_line, 0);
        self.right.display.scroll(first_change_line, 0);

        // Update scrollbar marker data
        let total_lines = request.left.content.lines().count().max(1) as u32;
        self.marker_total_lines.set(total_lines);
        self.markers_dark.set(self.is_dark);
        self.left.set_markers(&request.left.highlights);
        self.right.set_markers(&request.right.highlights);
        self.setup_scrollbar_markers();

        self.container.redraw();
    }

    /// Set up scrollbar markers by attaching a draw callback to the content_row.
    /// The callback draws colored markers directly on top of each pane's scrollbar
    /// track area after all children have been rendered.
    fn setup_scrollbar_markers(&mut self) {
        let left_disp = self.left.display.clone();
        let right_ed = self.right.display.clone();
        let lm = self.left.markers.clone();
        let rm = self.right.markers.clone();
        let total = self.marker_total_lines.clone();
        let dark = self.markers_dark.clone();

        self.content_row.draw(move |cr| {
            // Draw children first (the text displays)
            cr.draw_children();

            Self::draw_pane_markers(&left_disp, &lm, total.get(), dark.get());
            Self::draw_pane_markers(&right_ed, &rm, total.get(), dark.get());
        });
    }

    /// Draw a pane's markers over its vertical scrollbar track (between the
    /// two square arrow buttons).
    fn draw_pane_markers<W: WidgetExt>(
        display: &W,
        markers: &Markers,
        total_lines: u32,
        is_dark: bool,
    ) {
        let sb_w = SCROLLBAR_SIZE;
        let btn_h = sb_w; // scrollbar arrow buttons are square

        let x = display.x() + display.w() - sb_w;
        let y = display.y() + btn_h;
        let h = display.h() - btn_h * 2;
        if h > 0 {
            Self::draw_markers(x, y, sb_w, h, markers, total_lines, is_dark);
        }
    }

    /// Draw colored markers on a frame that overlays the scrollbar track.
    fn draw_markers(
        frame_x: i32,
        frame_y: i32,
        frame_w: i32,
        frame_h: i32,
        markers: &Markers,
        total_lines: u32,
        dark: bool,
    ) {
        use fltk::draw;

        let markers = markers.borrow();
        if markers.is_empty() {
            return;
        }
        let total = total_lines.max(1) as f64;

        if frame_h <= 0 {
            return;
        }

        // Marker dimensions: centered within the frame, min 2px tall
        let marker_w = (frame_w - 4).max(2);
        let marker_x = frame_x + (frame_w - marker_w) / 2;
        let marker_h = (frame_h as f64 / total).ceil().max(2.0) as i32;

        for &(line, ref color) in markers.iter() {
            let y = frame_y + ((line.saturating_sub(1) as f64 / total) * frame_h as f64) as i32;
            let c = match color {
                HighlightColor::Added => {
                    if dark {
                        fltk_rgb(60, 180, 60)
                    } else {
                        fltk_rgb(40, 160, 40)
                    }
                }
                HighlightColor::Removed => {
                    if dark {
                        fltk_rgb(200, 60, 60)
                    } else {
                        fltk_rgb(180, 40, 40)
                    }
                }
                HighlightColor::Modified => {
                    if dark {
                        fltk_rgb(200, 180, 40)
                    } else {
                        fltk_rgb(180, 160, 20)
                    }
                }
                HighlightColor::Rgb(r, g, b) => fltk_rgb(*r, *g, *b),
            };
            draw::draw_rect_fill(marker_x, y, marker_w, marker_h, c);
        }
    }

    /// Apply the cached style table to both panes.
    fn apply_cached_style_table(&mut self) {
        self.left.set_style_table(self.cached_style_table.clone());
        self.right.set_style_table(self.cached_style_table.clone());
    }

    /// Rebuild action buttons based on the request.
    /// Re-uses the existing `self.action_bar` Flex (which is parented to the container)
    /// rather than creating a new orphaned Flex.
    fn rebuild_action_buttons(&mut self, actions: &[SplitViewAction], session_id: u32) {
        let theme = DialogTheme::from_theme_bg(self.theme_bg);

        // Clear existing children but keep the same Flex in the container
        self.action_bar.clear();
        self.action_bar.set_color(theme.bg);

        // Begin adding children to the existing action_bar
        self.action_bar.begin();

        Frame::default(); // spacer (flexible, pushes buttons right)

        // Add action buttons
        for action_def in actions {
            let mut btn = Button::default()
                .with_size(100, 28)
                .with_label(&crate::ui::dialogs::plugin_button_text(&action_def.label));
            btn.set_frame(FrameType::RFlatBox);
            btn.set_color(theme.button_bg);
            btn.set_label_color(theme.text);
            btn.set_label_size(12);

            let sender = self.sender;
            let action_name = action_def.action.clone();
            let action_label = action_def.label.clone();
            let theme_bg = self.theme_bg;

            btn.set_callback(move |_| {
                if action_name == "accept" {
                    // Confirmation dialog for destructive accept actions (e.g. Revert to HEAD)
                    let msg = accept_confirm_message(&action_label);
                    let choice = show_themed_choice(
                        theme_bg,
                        &action_label,
                        &msg,
                        "Cancel",
                        &action_label,
                        "",
                    );
                    if choice == Some(1) {
                        sender.send(Message::SplitViewAccept(session_id));
                    }
                } else if action_name == "reject" {
                    sender.send(Message::SplitViewReject(session_id));
                }
            });

            self.action_bar.fixed(&btn, 100);
        }

        // Add mode toggle button (shows opposite mode as label)
        let toggle_label = if self.is_tab_mode.get() {
            "Panel Mode"
        } else {
            "Tab Mode"
        };
        let mut toggle_btn = Button::default().with_size(90, 28).with_label(toggle_label);
        toggle_btn.set_frame(FrameType::RFlatBox);
        toggle_btn.set_color(theme.button_bg);
        toggle_btn.set_label_color(theme.text);
        toggle_btn.set_label_size(12);

        let sender = self.sender;
        toggle_btn.set_callback(move |_| {
            sender.send(Message::SplitViewToggleMode(session_id));
        });

        self.action_bar.fixed(&toggle_btn, 90);

        // Add close button only in panel mode (tab mode uses the tab X button)
        if !self.is_tab_mode.get() {
            let mut close_btn = Button::default().with_size(60, 28).with_label("Close");
            close_btn.set_frame(FrameType::RFlatBox);
            close_btn.set_color(theme.tab_active_bg);
            close_btn.set_label_color(theme.text);
            close_btn.set_label_size(12);

            let sender = self.sender;
            close_btn.set_callback(move |_| {
                sender.send(Message::SplitViewReject(session_id));
            });

            self.action_bar.fixed(&close_btn, 60);
        }

        self.action_bar.end();
    }

    /// Hide the split panel
    pub fn hide(&mut self) {
        self.container.hide();
        self.visible = false;
        self.session_id = None;
        self.is_tab_mode.set(false);
        self.diff_title.clear();
        self.cached_actions.clear();
        self.left.clear();
        self.right.clear();
    }

    /// Check if the panel is visible
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Get the current session ID
    pub fn session_id(&self) -> Option<u32> {
        self.session_id
    }

    /// Get the content of the right pane (for accept action)
    pub fn right_content(&self) -> String {
        self.right.buffer.text()
    }

    /// Get the current docked panel height for flex layout
    pub fn current_height(&self) -> i32 {
        if self.visible {
            self.docked_height.get()
        } else {
            0
        }
    }

    /// Resize the docked panel for a divider drag to `mouse_y` inside the
    /// parent column spanning `col_y..col_y + col_h`. Returns the height to
    /// apply to the parent flex.
    pub fn drag_docked_height(&mut self, mouse_y: i32, col_y: i32, col_h: i32) -> i32 {
        self.docked_height.drag_to(mouse_y, col_y, col_h)
    }
}

impl Themeable for SplitPanel {
    /// Apply theme colors derived from the syntax theme background.
    fn apply_theme(&mut self, panel_theme: PanelTheme) {
        let theme_bg = panel_theme.bg;
        let theme = DialogTheme::from_theme_bg(theme_bg);
        let (r, g, b) = theme_bg;
        self.is_dark = theme.is_dark();
        self.theme_bg = theme_bg;

        if let Some(ref mut div) = self.divider {
            div.set_color(super::theme::divider_color_from_bg(theme_bg));
        }

        self.header.set_color(theme.bg);
        self.header.set_label_color(theme.text);

        // Labels row uses the diff tab tint color with dark text
        let label_bg = super::theme::diff_tab_tint_from_bg(theme_bg, theme.is_dark());
        let label_text = if theme.is_dark() {
            fltk_rgb(200, 200, 210)
        } else {
            fltk_rgb(30, 30, 30)
        };
        self.labels_row.set_color(label_bg);

        let editor_bg = fltk_rgb(r, g, b);
        self.content_row.set_color(editor_bg);

        let editor_rgb = ThemeRgb::from_tuple(theme_bg);
        let ln_bg = if theme.is_dark() {
            editor_rgb.darken(0.80)
        } else {
            editor_rgb.darken(0.95)
        }
        .to_fltk();

        self.left
            .apply_theme(&theme, label_bg, label_text, editor_bg, ln_bg);
        self.right
            .apply_theme(&theme, label_bg, label_text, editor_bg, ln_bg);

        // The editor's selection color, readable on every line color (T0247).
        let diff_bgs = diff_backgrounds(theme.is_dark(), theme_bg);
        let (sr, sg, sb) = super::contrast::register_split_view(theme_bg, &diff_bgs);
        let selection = fltk_rgb(sr, sg, sb);
        self.left.display.set_selection_color(selection);
        self.right.display.set_selection_color(selection);

        self.action_bar.set_color(theme.bg);

        // In tab mode, override header/action_bar to match the diff tab's tinted background
        self.update_tab_mode_colors();

        // Rebuild diff background colors in the cached style table.
        // Each entry's bgcolor needs updating based on its DiffBg variant.
        if !self.cached_style_table.is_empty()
            && self.cached_diff_bg_indices.len() == self.cached_style_table.len()
        {
            // Update the foreground of the 6 base entries to theme fg
            let theme_fg = theme.text;
            for entry in self.cached_style_table.iter_mut().take(6) {
                entry.color = theme_fg;
            }

            // Update all entries' bgcolor based on their DiffBg variant
            for (entry, &diff_idx) in self
                .cached_style_table
                .iter_mut()
                .zip(self.cached_diff_bg_indices.iter())
            {
                if let Some(&(r, g, b)) = diff_bgs.get(usize::from(diff_idx)) {
                    entry.bgcolor = fltk_rgb(r, g, b);
                }
            }

            self.apply_cached_style_table();
        }
    }

    /// Re-themed by its show path, so a hidden panel is skipped.
    fn wants_retheme(&self) -> bool {
        self.is_visible()
    }
}

impl SplitPanel {
    /// Update header and action bar colors based on tab mode.
    /// In tab mode, uses the diff tab's tinted background; otherwise uses dialog theme bg.
    fn update_tab_mode_colors(&mut self) {
        if self.is_tab_mode.get() {
            let tinted = super::theme::diff_tab_tint_from_bg(self.theme_bg, self.is_dark);
            self.header.set_color(tinted);
            self.action_bar.set_color(tinted);
        } else {
            let theme = DialogTheme::from_theme_bg(self.theme_bg);
            self.header.set_color(theme.bg);
            self.action_bar.set_color(theme.bg);
        }
    }

    /// Whether the panel is currently in tab mode (full editor area)
    pub fn is_tab_mode(&self) -> bool {
        self.is_tab_mode.get()
    }

    /// Keep the tab-mode panel as tall as `parent` leaves it (its height
    /// minus the tab bar) inside FLTK's resize of `parent` itself, not from a
    /// queued Message: during a macOS live resize the main loop does not run
    /// until the mouse is released (T0142). `parent` is the column the panel
    /// sits in (`split_parent!`). Docked, the panel keeps its dragged height.
    pub fn follow_parent(&self, parent: &mut Flex) {
        let container = self.container.clone();
        let tab_mode = Rc::clone(&self.is_tab_mode);
        // `recalc` resizes `parent` to its own size, which calls this again:
        // the flag makes that inner call return at once.
        let busy = Cell::new(false);
        parent.resize_callback(move |parent, _x, _y, _w, h| {
            if busy.get() || !(tab_mode.get() && container.visible()) {
                return;
            }
            let want = (h - crate::ui::tab_bar::bar_height()).max(0);
            if container.h() == want {
                return;
            }
            busy.set(true);
            parent.fixed(&container, want);
            parent.recalc();
            busy.set(false);
        });
    }

    /// Get the cached diff title for tab bar display
    pub fn diff_title(&self) -> &str {
        &self.diff_title
    }

    /// Set tab mode on or off
    pub fn set_tab_mode(&mut self, tab_mode: bool) {
        self.is_tab_mode.set(tab_mode);
    }

    /// Show the panel container without re-parsing data (buffers still populated).
    /// Used when switching back to the diff tab from a document tab.
    pub fn show_existing(&mut self) {
        self.container.show();
        self.visible = true;
        self.container.redraw();
    }

    /// Rebuild action buttons from cached data (e.g., after toggle mode changes label).
    /// Also updates font/size on TextDisplays and style table entries to match the mode.
    pub fn refresh_action_buttons(&mut self) {
        let actions = self.cached_actions.clone();
        let session_id = self.cached_session_id;
        self.rebuild_action_buttons(&actions, session_id);
        self.update_tab_mode_colors();
        self.update_display_fonts();
        self.container.redraw();
    }

    /// Update TextDisplay fonts and style table entry fonts to the editor font.
    /// Both panel and tab modes follow the user's editor font now.
    fn update_display_fonts(&mut self) {
        let (font, size) = (self.editor_font, self.editor_font_size);

        self.left.set_font(font, size);
        self.right.set_font(font, size);

        // Update all style table entries and reapply
        if !self.cached_style_table.is_empty() {
            for entry in &mut self.cached_style_table {
                entry.font = font;
                entry.size = size;
            }
            self.apply_cached_style_table();
        }
    }

    /// Set the right pane editable or read-only. FLTK's own handler edits
    /// the text and by default runs before ours, too late to refuse a key:
    /// in a read-only pane ours goes first (T0238).
    pub fn set_right_editable(&mut self, editable: bool) {
        self.right_read_only.set(!editable);
        self.right.display.super_handle_first(editable);
    }
}

/// The confirmation shown before a plugin's "accept" action replaces the
/// editor content. `label` is the plugin's own action label (untrusted).
fn accept_confirm_message(label: &str) -> String {
    format!(
        "Are you sure you want to \"{}\"?\n\nThis will replace the current editor content and cannot be undone.",
        label
    )
}

/// Checks that open FLTK's display, called by `tests/fltk_main_thread.rs`.
#[doc(hidden)]
pub mod main_thread_checks {
    use super::*;
    use crate::app::domain::settings::SyntaxTheme;
    use crate::ui::color::wcag_contrast;
    use crate::ui::contrast::UNFOCUSED_SELECTION_WEIGHT;
    use crate::ui::theme::{EditorColors, apply_syntax_theme_colors, derived_editor_colors};

    /// T0247: both panes select in the editor's color, when the view opens
    /// and when the theme changes while it is open, and selected text is
    /// readable (>= 4.5:1) on plain, added, removed and modified lines, with
    /// the keyboard in the pane or not. On master the panes had FLTK's own
    /// selection color.
    pub fn split_view_selection_reads_on_every_theme() {
        crate::ui::contrast::install();
        let (sender, _receiver) = app::channel::<Message>();
        let mut editor = TextEditor::default();
        let mut panel = SplitPanel::new(sender);

        let mut themes: Vec<(String, EditorColors)> = SyntaxTheme::all()
            .iter()
            .map(|t| {
                let colors = derived_editor_colors(t.background(), t.foreground());
                (format!("{t:?}"), colors)
            })
            .collect();
        // A custom theme can set a selection color of its own.
        let mut custom = themes[0].1;
        custom.selection = (250, 200, 60);
        themes.push(("custom".to_string(), custom));

        let mut failures = Vec::new();
        for opened in [false, true] {
            for (name, colors) in &themes {
                apply_syntax_theme_colors(&mut editor, colors);
                panel.apply_theme(PanelTheme {
                    is_dark: ThemeRgb::from_tuple(colors.background).brightness() < 128,
                    bg: colors.background,
                });
                if !opened {
                    panel.show_request_with_syntax(
                        1,
                        &SplitViewRequest::default(),
                        None,
                        None,
                        &[],
                        colors.background,
                        colors.text,
                        Font::Courier,
                        14,
                    );
                }
                let how = if opened { "re-themed" } else { "opened" };
                for (pane, selection) in [
                    ("left", panel.left.display.selection_color()),
                    ("right", panel.right.display.selection_color()),
                ] {
                    if selection != editor.selection_color() {
                        failures.push(format!(
                            "{name}, {how}: the {pane} pane selects in {:?}, the editor in {:?}",
                            selection.to_rgb(),
                            colors.selection
                        ));
                    }
                    let unreadable = unreadable_selected_text(&panel.cached_style_table, selection);
                    if let Some((count, worst)) = unreadable {
                        failures.push(format!(
                            "{name}, {how}: {pane} pane, {count} unreadable pairs, worst {worst}"
                        ));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// Selected text as `Fl_Text_Display::draw_string` colors it, for the
    /// styles of `table` and for every grey as a syntax color: how many
    /// pairs are below 4.5:1, and the worst.
    fn unreadable_selected_text(
        table: &[StyleTableEntryExt],
        selection: Color,
    ) -> Option<(usize, String)> {
        let mut low = Vec::new();
        for (style, entry) in table.iter().enumerate() {
            let unfocused =
                Color::color_average(entry.bgcolor, selection, UNFOCUSED_SELECTION_WEIGHT);
            let greys = (0..=255).map(|g| fltk_rgb(g, g, g));
            for fg in greys.chain([entry.color]) {
                for (focus, bg) in [("focused", selection), ("unfocused", unfocused)] {
                    let drawn = Color::contrast(fg, bg).to_rgb();
                    let ratio = wcag_contrast(drawn, bg.to_rgb());
                    if ratio < 4.5 {
                        low.push((
                            ratio,
                            format!(
                                "{ratio:.2}:1, {drawn:?} on {:?} (style {style}, {focus})",
                                bg.to_rgb()
                            ),
                        ));
                    }
                }
            }
        }
        let count = low.len();
        low.into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, worst)| (count, worst))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Frame label as FLTK draws it: "@@" is '@', and an undoubled '@'
    /// followed by another character ends the drawn text.
    fn as_drawn(label: &str) -> String {
        let mut out = String::new();
        let mut chars = label.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '@' {
                match chars.peek() {
                    Some('@') => {
                        chars.next();
                        out.push('@');
                    }
                    Some(_) => break,
                    None => out.push('@'),
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    /// A split view's action label comes from a plugin. The confirmation
    /// before the editor content is replaced must still show its warning
    /// (an undoubled '@' ends the drawn text of a label).
    #[test]
    fn accept_confirmation_keeps_its_warning() {
        for label in ["Keep mine@", "Accept@->", "Revert to HEAD"] {
            let msg = accept_confirm_message(label);
            let drawn = as_drawn(&crate::ui::dialogs::popup_message_label(&msg));
            assert!(
                drawn.contains("cannot be undone") && drawn.contains(label),
                "{label:?}: drawn as {drawn:?}"
            );
        }
    }

    // --- T0021: the docked height survives a mode toggle ---

    #[test]
    fn docked_height_starts_at_the_default() {
        assert_eq!(DockedHeight::default().get(), DEFAULT_DOCKED_HEIGHT);
    }

    #[test]
    fn dragged_height_is_what_redocking_restores() {
        let mut docked = DockedHeight::default();
        // Column spans y = 0..1000; the divider is dragged to y = 600.
        let applied = docked.drag_to(600, 0, 1000);
        assert_eq!(applied, 400);
        // Toggling tab mode off (or re-showing the panel) reads `get()`:
        // it must restore the dragged height, not the default.
        assert_eq!(docked.get(), 400);
    }

    #[test]
    fn drag_clamps_between_minimum_and_half_the_column() {
        let mut docked = DockedHeight::default();
        assert_eq!(docked.drag_to(990, 0, 1000), MIN_DOCKED_HEIGHT);
        assert_eq!(docked.get(), MIN_DOCKED_HEIGHT);
        assert_eq!(docked.drag_to(10, 0, 1000), 500);
        assert_eq!(docked.get(), 500);
    }

    #[test]
    fn drag_in_a_column_shorter_than_twice_the_minimum_does_not_panic() {
        let mut docked = DockedHeight::default();
        // col_h / 2 = 75 < MIN_DOCKED_HEIGHT: the minimum wins.
        assert_eq!(docked.drag_to(50, 0, 150), MIN_DOCKED_HEIGHT);
    }

    fn diff_map_for_tests() -> SyntaxDiffMap {
        SyntaxDiffMap::new(true, (0, 0, 0), (255, 255, 255), Font::Courier, 14)
    }

    fn style_entry(color: Color) -> StyleTableEntryExt {
        StyleTableEntryExt {
            color,
            font: Font::Courier,
            size: 14,
            attr: TextAttr::None,
            bgcolor: Color::Black,
        }
    }

    // --- T0037: a style byte below 'A' must not underflow ---

    // `combine_syntax_diff` computed `syntax_bytes[i] - b'A'` unguarded: a NUL,
    // space or any byte < 'A' in the syntax style string was "attempt to
    // subtract with overflow" in debug builds. Such bytes carry no syntax
    // colour and must fall back to the diff-only base style.
    #[test]
    fn style_bytes_below_a_fall_back_to_diff_style() {
        let table = [style_entry(Color::Red)];
        let mut sdm = diff_map_for_tests();
        let diff = [DiffBg::Normal, DiffBg::Added, DiffBg::Removed];
        let out = combine_syntax_diff(b"\0 @", &diff, &table, &mut sdm);
        assert_eq!(out, "ABC");
    }

    // Pin: valid style chars still pick up their syntax colour (a combined
    // entry after the 6 base diff styles); out-of-table chars and positions
    // past the end of the syntax string fall back to the diff base style.
    #[test]
    fn valid_style_bytes_combine_with_diff_background() {
        let table = [style_entry(Color::Red)];
        let mut sdm = diff_map_for_tests();
        let diff = [DiffBg::Normal, DiffBg::Added, DiffBg::Modified];
        let out = combine_syntax_diff(b"AZ", &diff, &table, &mut sdm);
        assert_eq!(out, "GBD");
    }

    // --- T0027: per-pane style string (extracted from apply_syntax_diff_pane) ---

    fn added_line(line: u32) -> LineHighlight {
        LineHighlight {
            line,
            color: HighlightColor::Added,
            spans: Vec::new(),
        }
    }

    #[test]
    fn pane_style_string_is_empty_for_empty_content() {
        let mut sdm = diff_map_for_tests();
        let out = pane_style_string("", &[added_line(1)], Some(b"A"), &[], &mut sdm);
        assert_eq!(out, "");
    }

    // Without syntax info every byte gets its diff-only base style:
    // line 2 is "added" ('B'), the rest normal ('A'), newlines included.
    #[test]
    fn pane_style_string_without_syntax_uses_diff_base_styles() {
        let mut sdm = diff_map_for_tests();
        let out = pane_style_string("ab\ncd\nef", &[added_line(2)], None, &[], &mut sdm);
        assert_eq!(out, "AAABBAAA");
    }

    // With syntax info the syntax foreground is merged into the diff
    // background: the first combination lands after the 6 base styles ('G').
    #[test]
    fn pane_style_string_with_syntax_combines_styles() {
        let table = [style_entry(Color::Red)];
        let mut sdm = diff_map_for_tests();
        let out = pane_style_string("ab", &[added_line(1)], Some(b"AA"), &table, &mut sdm);
        assert_eq!(out, "GG");
    }
}
