//! Status bar widget showing file path (left) and cursor position (right).
//!
//! Displays the relative file path on the left and `Ln X, Col Y` with
//! optional selection info on the right, then the [`StatusInfo`] segments
//! (the zoom, T0219, the line ending, T0220, the encoding, T0221, and the
//! reading order, T0231),
//! composed into a single label.
//! Updated on every event loop iteration but short-circuits when nothing
//! has changed (0% CPU when idle).

use crate::app::domain::document::TextVersion;
use crate::app::infrastructure::buffer::text_range_bytes_no_leak;
use crate::ui::color::fltk_rgb;
use fltk::{
    enums::{Align, Font, FrameType},
    frame::Frame,
    prelude::*,
    text::{TextBuffer, TextEditor},
};

use super::dialogs::DialogTheme;
use super::theme::{PanelTheme, Themeable};

/// Height of the status bar in pixels.
pub const STATUS_BAR_HEIGHT: i32 = 20;

/// Approximate character width for Courier at size 12 (pixels).
const CHAR_WIDTH: i32 = 7;

/// The widest right side the narrowest bar must still show: a long cursor
/// position and the widest zoom (T0219).
const MIN_RIGHT_SIDE: &str = "Ln 99999, Col 999    500%";

/// The narrowest the status bar can be and still show a long cursor
/// position ("Ln 99999, Col 999") and the zoom, with room for a shortened
/// path (T0143): the label's 6 columns of margin and one to spare.
pub const STATUS_BAR_MIN_WIDTH: i32 = (MIN_RIGHT_SIDE.len() as i32 + 7) * CHAR_WIDTH;

/// Between two segments of the right side.
const SEGMENT_GAP: &str = "    ";

/// What the right side shows after "Ln X, Col Y", in order, one field per
/// segment, as Notepad's: zoom, line ending, encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusInfo {
    /// The view zoom in percent (T0219).
    pub zoom_percent: u32,
    /// The document's line ending, "Windows (CRLF)" (T0220); none shown
    /// when `None`.
    pub line_ending: Option<&'static str>,
    /// The document's encoding, "UTF-8 with BOM" (T0221); none shown when
    /// `None`.
    pub encoding: Option<&'static str>,
    /// The document's reading order, "Right to Left" (T0231); none shown
    /// when `None`, the default order.
    pub reading_order: Option<&'static str>,
}

impl Default for StatusInfo {
    fn default() -> Self {
        Self {
            zoom_percent: crate::app::domain::zoom::ZOOM_DEFAULT,
            line_ending: None,
            encoding: None,
            reading_order: None,
        }
    }
}

impl StatusInfo {
    /// The segments after "Ln X, Col Y", left to right. When the bar is too
    /// narrow for all of them, the last ones are left out first.
    fn segments(&self) -> Vec<String> {
        let mut segments = vec![crate::app::domain::zoom::zoom_label(self.zoom_percent)];
        segments.extend(self.line_ending.map(str::to_string));
        segments.extend(self.encoding.map(str::to_string));
        segments.extend(self.reading_order.map(str::to_string));
        segments
    }
}

pub struct StatusBar {
    frame: Frame,
    last_label: String,
    /// Cached cursor position to skip recomputation when nothing changed.
    last_pos: i32,
    /// Cached selection range.
    last_selection: Option<(i32, i32)>,
    /// The text the position was counted in: the same byte offset in
    /// another text can be another character (T0223).
    last_text: Option<TextVersion>,
    /// Cached file path string.
    last_file_path: Option<String>,
    /// Cached frame width to detect resizes.
    last_width: i32,
    /// Cached position text (right side) for composing the label.
    pos_text: String,
    /// Cached display path (left side, already relative + truncated).
    path_text: String,
    /// Cached segments after the position.
    last_info: Option<StatusInfo>,
}

impl Default for StatusBar {
    fn default() -> Self {
        Self::new()
    }
}

impl StatusBar {
    pub fn new() -> Self {
        let mut frame = Frame::default().with_size(0, STATUS_BAR_HEIGHT);
        frame.set_frame(FrameType::FlatBox);
        frame.set_color(fltk_rgb(45, 45, 45));
        frame.set_label_color(fltk_rgb(180, 180, 180));
        frame.set_label_font(Font::Courier);
        frame.set_label_size(12);
        frame.set_align(Align::Left | Align::Inside);

        Self {
            frame,
            last_label: String::new(),
            last_pos: -1,
            last_selection: None,
            last_text: None,
            last_file_path: None,
            last_width: 0,
            pos_text: String::new(),
            path_text: String::new(),
            last_info: None,
        }
    }

    pub fn widget(&self) -> &Frame {
        &self.frame
    }

    /// Recompute cursor position, selection info, and file path.
    /// Short-circuits when nothing has changed. `text` is the version of the
    /// text shown (`Document::text_version`), `None` without a document.
    pub fn update(
        &mut self,
        editor: &TextEditor,
        text: Option<TextVersion>,
        file_path: Option<&str>,
        project_root: Option<&str>,
        info: &StatusInfo,
    ) {
        let buf = editor.buffer().unwrap();
        let pos = editor.insert_position();
        let sel = buf.selection_position().filter(|(s, e)| s != e);
        let current_width = self.frame.w();

        let path_changed = file_path != self.last_file_path.as_deref();
        let pos_changed =
            text != self.last_text || pos != self.last_pos || sel != self.last_selection;
        let width_changed = current_width != self.last_width;
        let info_changed = self.last_info.as_ref() != Some(info);

        if !path_changed && !pos_changed && !width_changed && !info_changed {
            return;
        }
        if info_changed {
            self.last_info = Some(info.clone());
        }

        // --- Ln/Col text (right side) ---
        if pos_changed {
            self.last_pos = pos;
            self.last_selection = sel;
            self.last_text = text;

            self.pos_text = position_text(&buf, pos, sel);
        }

        // --- File path text (left side) ---
        if path_changed {
            self.last_file_path = file_path.map(|s| s.to_string());

            self.path_text = match file_path {
                None => String::new(),
                Some(fp) => {
                    if let Some(root) = project_root {
                        let root_with_sep = if root.ends_with('/') {
                            root.to_string()
                        } else {
                            format!("{}/", root)
                        };
                        if fp.starts_with(&root_with_sep) {
                            fp[root_with_sep.len()..].to_string()
                        } else {
                            fp.to_string()
                        }
                    } else {
                        fp.to_string()
                    }
                }
            };
        }

        // --- Compose single label: "  path ...padding... Ln X, Col Y    100%  " ---
        {
            self.last_width = current_width;

            let total_chars = (current_width / CHAR_WIDTH).max(0) as usize;
            let label = frame_label(
                &self.path_text,
                &self.pos_text,
                &info.segments(),
                total_chars,
            );

            if label != self.last_label {
                self.frame.set_label(&label);
                self.last_label = label;
            }
        }
    }
}

/// The most characters a selection's count says; past it, "999999+".
const MAX_COUNTED_CHARS: usize = 999_999;

/// Bytes read from the buffer at a time when counting characters.
const COUNT_CHUNK: i32 = 64 * 1024;

/// The characters in `[start, end)`: Unicode code points, as the bytes that
/// do not continue a UTF-8 character (T0223). Read in pieces, so a very long
/// line is never copied whole.
fn count_chars(buf: &TextBuffer, start: i32, end: i32) -> usize {
    let mut chars = 0;
    let mut from = start;
    while from < end {
        let to = end.min(from.saturating_add(COUNT_CHUNK));
        chars += text_range_bytes_no_leak(buf, from, to)
            .iter()
            .filter(|&&b| b & 0xC0 != 0x80)
            .count();
        from = to;
    }
    chars
}

/// "N chars", or "1 char", for the selection `[start, end)`. Reads no more
/// than it needs to know that there are more than [`MAX_COUNTED_CHARS`].
fn selected_chars(buf: &TextBuffer, start: i32, end: i32) -> String {
    // A character is at most 4 bytes: past this many, there are too many.
    let enough = 4 * (MAX_COUNTED_CHARS as i32 + 1);
    let chars = count_chars(buf, start, end.min(start.saturating_add(enough)));
    match chars {
        1 => "1 char".to_string(),
        n if n > MAX_COUNTED_CHARS => format!("{MAX_COUNTED_CHARS}+ chars"),
        n => format!("{n} chars"),
    }
}

/// "Ln X, Col Y" for the cursor at `pos`, then what the selection `sel`
/// holds, if any: its characters, then its lines when there are several
/// (T0277).
fn position_text(buf: &TextBuffer, pos: i32, sel: Option<(i32, i32)>) -> String {
    let line = buf.count_lines(0, pos) + 1;
    let col = count_chars(buf, buf.line_start(pos), pos) + 1;
    let Some((start, end)) = sel else {
        return format!("Ln {line}, Col {col}");
    };
    let chars = selected_chars(buf, start, end);
    match buf.count_lines(start, end) + 1 {
        1 => format!("Ln {line}, Col {col}    {chars}"),
        lines => format!("Ln {line}, Col {col}    {chars}, {lines} lines"),
    }
}

/// Columns a character takes in the status bar: 2 for East Asian wide and
/// fullwidth characters and wide emoji (Unicode East Asian Width W/F, drawn
/// about twice as wide as an ASCII one), else 1. Counting too many only cuts
/// the path a little early; too few could push "Ln X, Col Y" right.
fn char_columns(c: char) -> usize {
    match c as u32 {
        0x1100..=0x115F
        | 0x231A..=0x231B
        | 0x23E9..=0x23EC
        | 0x23F0
        | 0x23F3
        | 0x25FD..=0x25FE
        | 0x2614..=0x2615
        | 0x2648..=0x2653
        | 0x26A1
        | 0x26AA..=0x26AB
        | 0x26BD..=0x26BE
        | 0x26C4..=0x26C5
        | 0x26D4
        | 0x26EA
        | 0x26F2..=0x26F5
        | 0x26FA
        | 0x26FD
        | 0x2705
        | 0x270A..=0x270B
        | 0x2728
        | 0x274C
        | 0x274E
        | 0x2753..=0x2755
        | 0x2757
        | 0x2795..=0x2797
        | 0x27B0
        | 0x27BF
        | 0x2B1B..=0x2B1C
        | 0x2B50
        | 0x2B55
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF
        | 0xA960..=0xA97F
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x16FE0..=0x16FE4
        | 0x17000..=0x18CFF
        | 0x1B000..=0x1B2FF
        | 0x1F004
        | 0x1F0CF
        | 0x1F18E
        | 0x1F191..=0x1F19A
        | 0x1F200..=0x1F2FF
        | 0x1F300..=0x1F64F
        | 0x1F680..=0x1F6FF
        | 0x1F900..=0x1F9FF
        | 0x1FA70..=0x1FAFF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

/// Columns `text` takes in the status bar.
fn columns(text: &str) -> usize {
    text.chars().map(char_columns).sum()
}

/// The status bar frame's label for `path`, `pos` and the `segments` after
/// it in `total` columns.
/// Composed as plain text, so the columns counted are the columns drawn,
/// then '@' doubled: the path is the user's own text, and FLTK reads a lone
/// '@' in a label as a symbol, dropping the rest of the line, "Ln/Col"
/// included (T0165).
fn frame_label(path: &str, pos: &str, segments: &[String], total: usize) -> String {
    crate::ui::dialogs::escape_symbols(&compose_label(
        path,
        &right_side(pos, segments, total),
        total,
    ))
}

/// The right side of a bar `total` columns wide: `pos`, then the
/// `segments` that fit, each after a gap. The last segments are left out
/// first; `pos` always stays.
fn right_side(pos: &str, segments: &[String], total: usize) -> String {
    let margin = 6; // as in compose_label
    let mut shown = segments.len();
    loop {
        let mut right = pos.to_string();
        for seg in &segments[..shown] {
            right.push_str(SEGMENT_GAP);
            right.push_str(seg);
        }
        if shown == 0 || columns(&right) + margin <= total {
            return right;
        }
        shown -= 1;
    }
}

/// The status bar's label for a bar `total` columns wide: the path on the
/// left, "Ln X, Col Y" (`pos`) on the right, spaces between. Measured in
/// columns ([`columns`]), so a CJK path cannot push `pos` off the bar.
fn compose_label(path: &str, pos: &str, total: usize) -> String {
    let pos_len = columns(pos);
    let margin = 6; // 2 chars left + 4 chars right padding
    // The path keeps a segment's gap from the right side: a shortened
    // path never runs into "Ln X" (T0221's longer right side made it show).
    let available_for_path = total.saturating_sub(pos_len + margin + SEGMENT_GAP.len());

    let display_path = fit_path_left(path, available_for_path);

    if display_path.is_empty() {
        // Right-align with right padding
        let inner = total.saturating_sub(4);
        format!("{:>width$}    ", pos, width = inner)
    } else {
        // Path on left, Ln/Col on right, fill with spaces
        let gap = total.saturating_sub(columns(&display_path) + pos_len + margin);
        format!("  {}{:gap$}{}    ", display_path, "", pos, gap = gap)
    }
}

/// `path` shortened from the left to fit `available` columns: "…/rest" cut
/// at a `/` when there is one, or empty when too narrow to be useful.
/// Measured in columns ([`columns`]) and cut between characters, never at a
/// byte offset, which can fall inside a multi-byte character and panic
/// (T0124).
fn fit_path_left(path: &str, available: usize) -> String {
    if path.is_empty() {
        String::new()
    } else if columns(path) <= available {
        path.to_string()
    } else if available > 5 {
        // Keep the last characters that fit, leaving 2 columns for "…/".
        let keep = available - 2;
        let mut used = 0;
        let mut skip = path.len();
        for (i, c) in path.char_indices().rev() {
            used += char_columns(c);
            if used > keep {
                break;
            }
            skip = i;
        }
        let tail = &path[skip..];
        // Start at a `/` when there is one; else hard-truncate.
        let from = tail.find('/').unwrap_or(0);
        format!("\u{2026}{}", &tail[from..])
    } else {
        String::new() // Too narrow to show anything useful
    }
}

impl Themeable for StatusBar {
    /// Colors derived from the syntax theme background (matches tab bar).
    fn apply_theme(&mut self, theme: PanelTheme) {
        let dialog = DialogTheme::from_theme_bg(theme.bg);
        self.frame.set_color(dialog.bg);
        self.frame.set_label_color(dialog.text_dim);
    }
}

/// Checks run by `tests/fltk_main_thread.rs`, on the main thread.
#[doc(hidden)]
pub mod main_thread_checks {
    use super::*;
    use crate::app::domain::document::{Document, DocumentId, FileText};
    use crate::app::domain::messages::Message;

    /// T0223: `Col` counts characters from the line's start, not bytes, on
    /// every script; a tab, a combining mark and each code point of a joined
    /// emoji count 1.
    pub fn status_bar_position_column_counts_characters() {
        for (line, col) in [
            ("", 1),
            ("cafe", 5),
            ("café", 5),
            ("مرحبا بالعالم", 14),
            ("שלום עולם", 10),
            ("Привет", 7),
            ("日本語", 4),
            ("\ta", 3),
            ("cafe\u{301}", 6),
            ("👍", 2),
            ("👩\u{200D}💻", 4),
        ] {
            let mut buf = TextBuffer::default();
            buf.set_text(&format!("é first\n{line}\nlast"));
            let pos = ("é first\n".len() + line.len()) as i32;
            assert_eq!(
                position_text(&buf, pos, None),
                format!("Ln 2, Col {col}"),
                "{line:?}"
            );
        }
    }

    /// T0277: a selection's characters, and its lines when there are
    /// several. A line ending counts as what it is in the document.
    pub fn status_bar_position_selection_counts_characters() {
        for (text, (start, end), shown) in [
            ("one", (0, 1), "Ln 1, Col 2    1 char"),
            ("one", (0, 3), "Ln 1, Col 4    3 chars"),
            ("café", (3, 5), "Ln 1, Col 5    1 char"),
            ("مرحبا", (0, 10), "Ln 1, Col 6    5 chars"),
            ("a👍", (1, 5), "Ln 1, Col 3    1 char"),
            ("one\ntwo\n", (3, 4), "Ln 2, Col 1    1 char, 2 lines"),
            ("é1\né2\né3", (0, 11), "Ln 3, Col 3    8 chars, 3 lines"),
            (
                "é1\r\né2\r\né3",
                (0, 13),
                "Ln 3, Col 3    10 chars, 3 lines",
            ),
        ] {
            let mut buf = TextBuffer::default();
            buf.set_text(text);
            assert_eq!(
                position_text(&buf, end, Some((start, end))),
                shown,
                "{text:?}"
            );
        }
    }

    /// T0223: a selection past the cap says so, whatever its characters'
    /// size, and the column stays exact in a line longer than one piece,
    /// with characters cut by the pieces' edges.
    pub fn status_bar_position_huge_selection_is_capped_and_the_column_is_exact() {
        for c in ["a", "é", "日", "👍"] {
            for (n, shown) in [(999_999, "999999"), (1_000_000, "999999+")] {
                let mut buf = TextBuffer::default();
                buf.set_text(&c.repeat(n));
                let end = buf.length();
                assert_eq!(
                    position_text(&buf, end, Some((0, end))),
                    format!("Ln 1, Col {}    {shown} chars", n + 1),
                    "{c}"
                );
            }
        }
        let mut buf = TextBuffer::default();
        buf.set_text(&"a\n".repeat(500_000));
        let end = buf.length();
        assert_eq!(
            position_text(&buf, end, Some((0, end))),
            "Ln 500001, Col 1    999999+ chars, 500001 lines"
        );
    }

    /// The main window's editor and status bar, alone in a window.
    fn editor_and_bar() -> (fltk::window::Window, TextEditor, StatusBar) {
        let window = fltk::window::Window::default().with_size(800, 100);
        let editor = TextEditor::default().with_size(800, 80);
        let mut bar = StatusBar::new();
        window.end();
        bar.frame.set_size(800, STATUS_BAR_HEIGHT);
        (window, editor, bar)
    }

    /// T0223: the position follows the text, not only the cursor's byte
    /// offset: another tab, an undo, a load and a rewrite can each put
    /// another character at the same offset, in a text of the same length.
    pub fn status_bar_position_follows_the_text() {
        let (window, mut editor, mut bar) = editor_and_bar();
        let (sender, _receiver) = fltk::app::channel::<Message>();
        // The position shown with the cursor at byte 6 of `doc`.
        let mut show = |doc: &Document| {
            editor.set_buffer(doc.buffer.clone());
            editor.set_insert_position(6);
            let info = StatusInfo::default();
            bar.update(&editor, Some(doc.text_version()), None, None, &info);
            bar.pos_text.clone()
        };

        let mut first = Document::new_untitled(DocumentId(1), 1, sender);
        first.buffer.set_text("cities");
        assert_eq!(show(&first), "Ln 1, Col 7");

        let mut doc = Document::new_untitled(DocumentId(2), 2, sender);
        doc.buffer.set_text("città");
        assert_eq!(show(&doc), "Ln 1, Col 6", "another tab");
        assert_eq!(show(&first), "Ln 1, Col 7", "back to the first tab");
        assert_eq!(show(&doc), "Ln 1, Col 6", "and to the second");

        doc.buffer.replace(0, 6, "cities");
        assert_eq!(show(&doc), "Ln 1, Col 7", "a replacement");
        doc.buffer.undo().unwrap();
        assert_eq!(doc.buffer.text(), "città");
        assert_eq!(show(&doc), "Ln 1, Col 6", "an undo");

        // Reload and Reopen with Encoding both load the text this way.
        doc.load_text(&FileText {
            text: "cities".into(),
            ..FileText::default()
        });
        assert_eq!(show(&doc), "Ln 1, Col 7", "a load");
        // A plugin's rewrite sets the buffer's text.
        doc.buffer.set_text("città");
        assert_eq!(show(&doc), "Ln 1, Col 6", "a rewrite");
        fltk::window::Window::delete(window);
    }

    /// T0223: nothing is counted again when neither the text, the cursor nor
    /// the selection changed, even when the rest of the bar did. The text is
    /// changed here behind the bar's back, with the version kept: a new
    /// count would show it.
    pub fn status_bar_position_is_not_counted_again() {
        let (window, mut editor, mut bar) = editor_and_bar();
        let mut buf = TextBuffer::default();
        editor.set_buffer(buf.clone());
        let mut show = |text: &str, version: u64, path: Option<&str>, zoom_percent: u32| {
            buf.set_text(text);
            editor.set_insert_position(6);
            let info = StatusInfo {
                zoom_percent,
                ..StatusInfo::default()
            };
            let version = Some((DocumentId(1), version));
            bar.update(&editor, version, path, None, &info);
            bar.pos_text.clone()
        };
        assert_eq!(show("cities", 1, None, 100), "Ln 1, Col 7");
        assert_eq!(show("città", 1, None, 100), "Ln 1, Col 7", "no change");
        assert_eq!(show("città", 1, None, 110), "Ln 1, Col 7", "the zoom");
        assert_eq!(show("città", 1, Some("/a"), 110), "Ln 1, Col 7", "the path");
        assert_eq!(show("città", 2, Some("/a"), 110), "Ln 1, Col 6", "an edit");

        // The same with a selection, `[0, end)` (T0277).
        let mut select = |text: &str, end: i32| {
            buf.set_text(text);
            buf.select(0, end);
            editor.set_insert_position(6);
            let version = Some((DocumentId(1), 3));
            bar.update(&editor, version, None, None, &StatusInfo::default());
            bar.pos_text.clone()
        };
        let counted = "Ln 1, Col 7    6 chars";
        assert_eq!(select("cities", 6), counted);
        assert_eq!(select("città", 6), counted, "the same selection");
        assert_eq!(select("città", 4), "Ln 1, Col 6    4 chars", "another one");
        fltk::window::Window::delete(window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path with multi-byte characters everywhere, so some width cuts
    /// inside one of them.
    const PATH: &str =
        "/home/user/Präsentationen-ÄÖÜ-äöü-ß/Übersicht-Größenänderung/日本語のメモ/notes.txt";

    #[test]
    fn long_non_ascii_path_never_panics() {
        for available in 0..=PATH.chars().count() + 2 {
            let shown = fit_path_left(PATH, available);
            assert!(
                columns(&shown) <= available,
                "{shown:?} is wider than {available} characters"
            );
        }
    }

    #[test]
    fn shortened_path_starts_at_a_slash() {
        let shown = fit_path_left(PATH, 30);
        assert!(shown.starts_with("\u{2026}/"), "{shown:?}");
        assert!(PATH.ends_with(shown.trim_start_matches('\u{2026}')));
        assert_eq!(fit_path_left("/a/b.txt", 30), "/a/b.txt");
        assert_eq!(fit_path_left(PATH, 3), "");
    }

    /// The text the label `label` shows when it is literal, or `None` when
    /// it is not: every '@' must be doubled ("@@" draws as one '@'). FLTK
    /// reads the last lone '@' as a symbol, so stricter than FLTK, but
    /// exactly the form that always shows as written.
    fn drawn_label_text(label: &str) -> Option<String> {
        let mut out = String::new();
        let mut chars = label.chars();
        while let Some(c) = chars.next() {
            if c == '@' && chars.next() != Some('@') {
                return None;
            }
            out.push(c);
        }
        Some(out)
    }

    /// T0165: a path with '@' (a folder "@work", a file "a@b.txt") shows as
    /// written, and "Ln X, Col Y" after it too. FLTK reads a lone '@' in a
    /// label as a symbol and drops the text from it on.
    #[test]
    fn path_with_at_sign_shows_as_written() {
        let path = "/home/u/@work/a@b @menu.txt";
        let pos = "Ln 2, Col 1";
        let label = frame_label(path, pos, &["100%".to_string()], 80);
        let drawn = drawn_label_text(&label)
            .unwrap_or_else(|| panic!("the label is not literal: {label:?}"));
        assert!(drawn.contains(path), "{drawn:?}");
        assert!(drawn.ends_with(&format!("{pos}    100%    ")), "{drawn:?}");
    }

    /// Columns as drawn: a CJK or fullwidth glyph is about two ASCII ones.
    fn drawn_columns(s: &str) -> usize {
        s.chars()
            .map(|c| match c as u32 {
                0x3000..=0x9FFF | 0xFF00..=0xFF60 => 2,
                _ => 1,
            })
            .sum()
    }

    /// Found in the real app (compare.sh, status-bar-path.sh): with a
    /// Japanese file name, "Ln X, Col Y" was pushed past the bar's right
    /// edge, because a CJK glyph is drawn about two characters wide.
    #[test]
    fn ln_col_stays_inside_the_bar_with_a_cjk_path() {
        let pos = "Ln 2, Col 1";
        for total in 20..=140 {
            let label = compose_label(PATH, pos, total);
            assert!(label.ends_with(&format!("{pos}    ")), "{label:?}");
            assert!(
                drawn_columns(&label) <= total,
                "{} columns in a {total}-column bar: {label:?}",
                drawn_columns(&label)
            );
        }
    }

    /// T0219: the zoom shows after "Ln X, Col Y" at every width from the
    /// minimum window's bar (T0143) up, with the longest position and the
    /// widest zoom, and the path never pushes them off the bar.
    #[test]
    fn zoom_shows_in_the_status_bar_from_the_minimum_width() {
        let pos = "Ln 99999, Col 999";
        let zoom = [crate::app::domain::zoom::zoom_label(500)];
        let min = (STATUS_BAR_MIN_WIDTH / CHAR_WIDTH) as usize;
        for total in min..=160 {
            let label = compose_label(PATH, &right_side(pos, &zoom, total), total);
            assert!(
                label.ends_with(&format!("{pos}    500%    ")),
                "{total}: {label:?}"
            );
            assert!(drawn_columns(&label) <= total, "{total}: {label:?}");
        }
    }

    /// Narrower than that (a selection's text is long), the zoom is left out
    /// before the position is cut.
    #[test]
    fn zoom_is_left_out_before_the_position() {
        let pos = "Ln 2, Col 1    123 chars, 12 lines";
        let zoom = [crate::app::domain::zoom::zoom_label(100)];
        assert_eq!(right_side(pos, &zoom, 80), format!("{pos}    100%"));
        assert_eq!(right_side(pos, &zoom, 40), pos);
        assert_eq!(right_side(pos, &zoom, 10), pos);
        assert_eq!(right_side(pos, &[], 80), pos);
        let label = frame_label("/a/b.txt", "Ln 1, Col 1", &zoom, 60);
        assert!(label.ends_with("Ln 1, Col 1    100%    "), "{label:?}");
        assert!(label.starts_with("  /a/b.txt"), "{label:?}");
    }

    #[test]
    fn zoom_status_info_default_is_100() {
        assert_eq!(StatusInfo::default().segments(), vec!["100%".to_string()]);
        let info = StatusInfo {
            zoom_percent: 130,
            ..StatusInfo::default()
        };
        assert_eq!(info.segments(), vec!["130%".to_string()]);
    }

    /// T0220: the line ending shows after the zoom, and at a narrow width
    /// it is left out first, before the zoom, and the position stays.
    #[test]
    fn line_ending_shows_after_the_zoom_and_is_left_out_first() {
        let info = StatusInfo {
            zoom_percent: 130,
            line_ending: Some("Windows (CRLF)"),
            ..StatusInfo::default()
        };
        let segments = info.segments();
        assert_eq!(segments, ["130%", "Windows (CRLF)"]);
        let pos = "Ln 99999, Col 999";
        let all = format!("{pos}    130%    Windows (CRLF)");
        let wide = columns(&all) + 6;
        assert_eq!(right_side(pos, &segments, wide), all);
        assert_eq!(
            right_side(pos, &segments, wide - 1),
            format!("{pos}    130%")
        );
        // From the minimum window's bar (T0143) up, the position and the
        // zoom always show, the line ending as soon as it fits, and the
        // label never overflows the bar.
        let min = (STATUS_BAR_MIN_WIDTH / CHAR_WIDTH) as usize;
        for total in min..=160 {
            let label = compose_label(PATH, &right_side(pos, &segments, total), total);
            let want = if total >= wide {
                &all
            } else {
                &format!("{pos}    130%")
            };
            assert!(
                label.ends_with(&format!("{want}    ")),
                "{total}: {label:?}"
            );
            assert!(drawn_columns(&label) <= total, "{total}: {label:?}");
        }
        let label = frame_label("/a/b.txt", "Ln 1, Col 1", &segments, 80);
        assert!(
            label.ends_with("Ln 1, Col 1    130%    Windows (CRLF)    "),
            "{label:?}"
        );
    }

    /// T0221: the encoding shows after the line ending, and at a narrow
    /// width it is left out first, then the line ending; the position and
    /// the zoom always stay.
    #[test]
    fn encoding_shows_after_the_line_ending_and_is_left_out_first() {
        let info = StatusInfo {
            zoom_percent: 100,
            line_ending: Some("Windows (CRLF)"),
            encoding: Some("UTF-8 (invalid bytes)"),
            ..StatusInfo::default()
        };
        let segments = info.segments();
        assert_eq!(
            segments,
            ["100%", "Windows (CRLF)", "UTF-8 (invalid bytes)"]
        );
        let pos = "Ln 99999, Col 999";
        let all = format!("{pos}    100%    Windows (CRLF)    UTF-8 (invalid bytes)");
        let no_encoding = format!("{pos}    100%    Windows (CRLF)");
        let zoom_only = format!("{pos}    100%");
        let wide = columns(&all) + 6;
        let middle = columns(&no_encoding) + 6;
        assert_eq!(right_side(pos, &segments, wide), all);
        assert_eq!(right_side(pos, &segments, wide - 1), no_encoding);
        assert_eq!(right_side(pos, &segments, middle), no_encoding);
        assert_eq!(right_side(pos, &segments, middle - 1), zoom_only);
        let min = (STATUS_BAR_MIN_WIDTH / CHAR_WIDTH) as usize;
        for total in min..=200 {
            let label = compose_label(PATH, &right_side(pos, &segments, total), total);
            let want = if total >= wide {
                &all
            } else if total >= middle {
                &no_encoding
            } else {
                &zoom_only
            };
            assert!(
                label.ends_with(&format!("{want}    ")),
                "{total}: {label:?}"
            );
            assert!(drawn_columns(&label) <= total, "{total}: {label:?}");
        }
    }

    /// T0231: a right-to-left document's order is the last segment, left out
    /// first at a narrow width; the default order has none.
    #[test]
    fn reading_order_shows_last_and_is_left_out_first() {
        let info = StatusInfo {
            line_ending: Some("Unix (LF)"),
            encoding: Some("UTF-8"),
            reading_order: Some("Right to Left"),
            ..StatusInfo::default()
        };
        let all = "Ln 1, Col 1    100%    Unix (LF)    UTF-8    Right to Left";
        let wide = columns(all) + 6;
        assert_eq!(right_side("Ln 1, Col 1", &info.segments(), wide), all);
        assert_eq!(
            right_side("Ln 1, Col 1", &info.segments(), wide - 1),
            "Ln 1, Col 1    100%    Unix (LF)    UTF-8"
        );
    }

    /// T0221: a shortened path keeps a segment's gap (4 columns) from
    /// "Ln X, Col Y", at every width.
    #[test]
    fn a_shortened_path_keeps_its_gap_from_the_position() {
        let path = "/home/user/projects/generated-windows-1252.txt";
        let segments = ["100%", "Windows (CRLF)", "Windows-1252"].map(String::from);
        let min = (STATUS_BAR_MIN_WIDTH / CHAR_WIDTH) as usize;
        for total in min..=120 {
            let right = right_side("Ln 1, Col 1", &segments, total);
            let label = compose_label(path, &right, total);
            let Some(at) = label.find(&right) else {
                panic!("{total}: {label:?}");
            };
            let left = label[..at].trim_start();
            if !left.is_empty() {
                assert!(left.ends_with(SEGMENT_GAP), "{total}: {label:?}");
            }
            assert!(drawn_columns(&label) <= total, "{total}: {label:?}");
        }
    }
}
