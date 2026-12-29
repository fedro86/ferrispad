//! T0237: finding the letter under the pointer in a line that FLTK draws on
//! its own path. A click far along a very long line takes no noticeable time,
//! and at every pixel it is the letter that a plain walk from the line's
//! start, one letter at a time, finds.
//!
//! Needs a display, as `tests/rtl_layout_ui.rs`; X11 only.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::ffi::c_char;
use std::time::{Duration, Instant};

use fltk::draw;
use fltk::enums::{Color, Font};
use fltk::prelude::*;
use fltk::text::{PositionType, StyleTableEntry, TextBuffer, TextEditor, WrapMode};
use fltk::window::Window;
use support::ui_layout::display_available;

unsafe extern "C" {
    fn fl_utf8_next_composed_char(from: *const c_char, end: *const c_char) -> *const c_char;
}

/// What a line is made of. No tab joins two parts of the same style, and the
/// Arabic ones are laid out by FLTK itself only while the bidi hook is not set,
/// as here.
const PARTS: &[&str] = &[
    "word ",
    "Wx",
    "iiil",
    "AVATo",
    "12",
    "3.5",
    "//",
    "        ",
    "—…",
    "(",
    ")",
    "\"",
    "=>",
    "\t",
    "日本語",
    "Ελ",
    "é",
    "e\u{301}",
    "──",
    "😀",
    "👍🏽",
    "🇮🇹",
    "👨\u{200d}👩\u{200d}👧",
    "\u{200d}",
    "\u{200b}",
    "كلمة ",
    "الله",
    "مُحَمَّد",
    "سسشش",
    "٣٤",
    "שלום",
    "मस्ते",
    "ஸ்ரீ",
    "ภาษา",
];

#[test]
fn a_click_in_a_long_line() {
    if !display_available() {
        return;
    }
    let mut window = Window::new(0, 0, 900, 200, None);
    let mut editor = TextEditor::new(0, 0, 900, 200, None);
    editor.set_buffer(TextBuffer::default());
    editor.wrap_mode(WrapMode::None, 0);
    window.end();
    window.show();
    for _ in 0..20 {
        fltk::app::wait_for(0.02).unwrap(); // until the window is drawn
    }
    far_along_a_very_long_line(&mut editor);
    the_letter_a_plain_walk_finds(&mut editor);
}

/// Letter by letter from the line's start, one click took tens of seconds. In
/// even text, and in text of which one part is much wider than another.
fn far_along_a_very_long_line(editor: &mut TextEditor) {
    let text = |unit: &str, bytes: usize| unit.repeat(bytes / unit.len());
    let json = text("{\"key\": 12345, \"word\": true}, ", 20_000);
    let lines = [
        json.clone(),
        text("كلمة ", 20_000),
        text("日本語", 20_000),
        text("-", 20_000),
        text(" ", 10_000) + &text("كلمة ", 10_000),
        text("e\u{301}\u{301}\u{301}", 10_000) + &json[..10_000],
        json[..10_000].to_string() + &text("كلمة ", 10_000),
    ];
    for line in &lines {
        editor.buffer().unwrap().set_text(line);
        for part in 0..=8 {
            let pos = (0..=line.len() * part / 8)
                .rev()
                .find(|&i| line.is_char_boundary(i))
                .unwrap() as i32;
            editor.set_insert_position(pos);
            editor.show_insert_position();
            fltk::app::check();
            let (x, y) = editor.position_to_xy(pos);
            let began = Instant::now();
            let found = editor.xy_to_position(x, y + 3, PositionType::Cursor);
            let took = began.elapsed();
            let what = format!("{:?}..., {pos}", line.chars().take(9).collect::<String>());
            assert!(took < Duration::from_secs(2), "{what}: {took:?}");
            let at = editor.position_to_xy(found).0;
            assert!((at - x).abs() <= 1, "{what}: {found}, at {at} and not {x}");
        }
    }
}

/// Random lines, in one style and in many: at every pixel, the character and
/// the cursor's place are those of the walk. In a wide line, at one pixel in a
/// few, since each one measures the line several times: FERRISPAD_RANDOM_PIXELS
/// asks for more of them, FERRISPAD_RANDOM_LINES for more lines, and
/// FERRISPAD_RANDOM_SEED for others.
fn the_letter_a_plain_walk_finds(editor: &mut TextEditor) {
    let entry = |font, size| StyleTableEntry {
        color: Color::Black,
        font,
        size,
    };
    let table = [
        entry(Font::Courier, 16),
        entry(Font::Helvetica, 16),
        entry(Font::CourierBold, 22),
    ];
    let env = |name, default| std::env::var(name).map_or(default, |n| n.parse().unwrap());
    let lines = env("FERRISPAD_RANDOM_LINES", 30);
    let pixels = env("FERRISPAD_RANDOM_PIXELS", 400) as i32;
    let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ env("FERRISPAD_RANDOM_SEED", 0));
    for n in 0..lines {
        let (line, styles) = random.line(table.len());
        editor.buffer().unwrap().set_text(&line);
        let mut style_buffer = TextBuffer::default();
        style_buffer.set_text(&styles);
        editor.set_highlight_data(style_buffer, table.to_vec());
        fltk::app::check();
        let (left, y) = editor.position_to_xy(0);
        let segments = segments(&line, &styles, &table, editor);
        let width = segments.last().unwrap().end as i32 + 40;
        let step = 1 + (width / pixels) as usize;
        for x in (1 + random.below(step) as i32..width).step_by(step) {
            for (kind, cursor) in [
                (PositionType::Cursor, true),
                (PositionType::Character, false),
            ] {
                let found = editor.xy_to_position(left + x, y + 3, kind) as usize;
                let expected = walk(&segments, f64::from(x), cursor);
                assert_eq!(
                    found, expected,
                    "line {n}, x {x}, {kind:?}: {line:?} {styles}"
                );
            }
        }
    }
}

/// Text of one style, or one tab: its bytes, its x, and where each character
/// ends, in bytes and in pixels from the segment's start.
struct Segment {
    start: usize,
    x: f64,
    end: f64,
    tab: bool,
    ends: Vec<(usize, i32)>,
}

fn segments(
    line: &str,
    styles: &str,
    table: &[StyleTableEntry],
    editor: &TextEditor,
) -> Vec<Segment> {
    // As `Fl_Text_Display::col_to_x()` does.
    draw::set_font(table[0].font, table[0].size);
    let column = draw::width("Mitg") / 4.0;
    let tab = f64::from(editor.buffer().unwrap().tab_distance()) * column;
    let mut out: Vec<Segment> = Vec::new();
    let (mut start, mut x) = (0, 0.0);
    while start < line.len() {
        let style = styles.as_bytes()[start];
        let is_tab = line.as_bytes()[start] == b'\t';
        let end = line[start..]
            .char_indices()
            .skip(1)
            .map(|(i, c)| (start + i, c))
            .find(|&(i, c)| is_tab || c == '\t' || styles.as_bytes()[i] != style)
            .map_or(line.len(), |(i, _)| i);
        let text = &line[start..end];
        let entry = table[usize::from(style - b'A')];
        draw::set_font(entry.font, entry.size);
        let width = if is_tab {
            (((x / tab) as i32) + 1) as f64 * tab - x
        } else {
            draw::width(text)
        };
        let mut ends = Vec::new();
        let mut i = 0;
        while !is_tab && i < text.len() {
            let bytes = text.as_bytes().as_ptr_range();
            // SAFETY: both pointers are in `text`, the first at a character.
            let next =
                unsafe { fl_utf8_next_composed_char(bytes.start.add(i).cast(), bytes.end.cast()) };
            i = (next as usize - bytes.start as usize).min(text.len());
            ends.push((i, draw::width(&text[..i]) as i32));
        }
        out.push(Segment {
            start,
            x,
            end: x + width,
            tab: is_tab,
            ends,
        });
        start = end;
        x += width;
    }
    out
}

/// FLTK's own search, letter by letter from the segment's start.
fn walk(segments: &[Segment], x: f64, cursor: bool) -> usize {
    let (last, before) = segments.split_last().unwrap();
    let segment = before.iter().find(|s| s.end > x).unwrap_or(last);
    if segment.tab {
        let width = segment.end - segment.x;
        let after = x - segment.x > if cursor { width / 2.0 } else { width };
        return segment.start + usize::from(after);
    }
    let x = (x - segment.x) as i32;
    // FLTK takes the nearest edge for both kinds, but not in the first pixel.
    let nearest = x > 0;
    let (mut at, mut before) = (0, 0);
    for &(end, width) in &segment.ends {
        if width > x {
            let next = nearest && width - x < x - before;
            return segment.start + if next { end } else { at };
        }
        (at, before) = (end, width);
    }
    segment.start + at
}

/// Xorshift: the same lines everywhere.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    /// A line and its styles, one letter per byte. A part can be repeated, so
    /// that there are long runs of signs, of spaces, of one script.
    fn line(&mut self, styles: usize) -> (String, String) {
        let (mut line, mut style) = (String::new(), String::new());
        let changes = self.below(2) == 0;
        let mut letter = 'A';
        for _ in 0..1 + self.below(20) {
            if changes && self.below(3) == 0 {
                letter = char::from(b'A' + self.below(styles) as u8);
            }
            let times = match self.below(6) {
                0 => 1 + self.below(60),
                _ => 1 + self.below(3),
            };
            line += &PARTS[self.below(PARTS.len())].repeat(times);
            style.extend(std::iter::repeat_n(letter, line.len() - style.len()));
        }
        (line, style)
    }
}
