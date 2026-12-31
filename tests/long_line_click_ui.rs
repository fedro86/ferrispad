//! T0237: finding the letter under the pointer in a line that FLTK draws on
//! its own path. A click far along a very long line measures the text a few
//! times, not once for each letter, and it finds the letter that a plain walk
//! from the line's start, one letter at a time, finds.
//!
//! Needs a display, as `tests/rtl_layout_ui.rs`; X11 only.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::ffi::{c_char, c_int, c_void};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use fltk::draw;
use fltk::enums::{Color, Font};
use fltk::prelude::*;
use fltk::text::{PositionType, StyleTableEntry, TextBuffer, TextEditor, WrapMode};
use fltk::window::Window;
use support::ui_layout::display_available;

unsafe extern "C" {
    fn fl_utf8_next_composed_char(from: *const c_char, end: *const c_char) -> *const c_char;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

type SetText = unsafe extern "C" fn(*mut c_void, *const c_char, c_int);

/// How often FLTK has given Pango a text, to measure it or to draw it.
static MEASURED: AtomicUsize = AtomicUsize::new(0);

/// Takes the place of Pango's own function in this test's binary, where FLTK
/// is linked in: counts, and calls Pango's.
#[unsafe(no_mangle)]
unsafe extern "C" fn pango_layout_set_text(layout: *mut c_void, text: *const c_char, len: c_int) {
    static PANGO: OnceLock<SetText> = OnceLock::new();
    MEASURED.fetch_add(1, Ordering::Relaxed);
    let next = -1_isize as *mut c_void; // RTLD_NEXT: the libraries after this binary
    let pango = PANGO.get_or_init(|| {
        // SAFETY: a valid name; Pango is loaded, since FLTK is linked with it.
        let found = unsafe { dlsym(next, c"pango_layout_set_text".as_ptr()) };
        assert!(!found.is_null(), "no pango_layout_set_text in Pango");
        // SAFETY: this is the type Pango declares for it.
        unsafe { std::mem::transmute::<*mut c_void, SetText>(found) }
    });
    // SAFETY: the caller's own arguments.
    unsafe { pango(layout, text, len) }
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
    // The bidi controls (T0228), whose signs are in the text that is measured.
    "\u{202e}",
    "\u{202c}",
    "\u{2066}",
    "\u{2069}",
    "\u{200e}",
    "\u{200f}",
    "\u{61c}",
];

/// `text` with the signs of the bidi controls, as our fork measures it there
/// (`bidi_named()`).
fn named(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let name = match c {
            '\u{202e}' => "«RLO»",
            '\u{202c}' => "«PDF»",
            '\u{2066}' => "«LRI»",
            '\u{2069}' => "«PDI»",
            '\u{200e}' => "›",
            '\u{200f}' | '\u{61c}' => "‹",
            _ => {
                out.push(c);
                continue;
            }
        };
        let sign = format!("\u{2066}{name}\u{2069}");
        if matches!(c, '\u{202c}' | '\u{2069}') {
            out.push(c);
            out += &sign;
        } else {
            out += &sign;
            out.push(c);
        }
    }
    out
}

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
    past_many_digits(&mut editor);
    // The search keeps a row's height away from the pointer: with the large
    // font set above, that would hide a mistake.
    editor.set_text_font(Font::Courier);
    editor.set_text_size(16);
    the_letter_a_plain_walk_finds(&mut editor);
}

/// The most measurements one click may take, in a line of any length. In 20 KB
/// halving takes about 14, and a few letters are left to go through.
const MOST: usize = 50;

/// Letter by letter from the line's start, one click took tens of seconds. In
/// even text, and in text of which one part is much wider than another.
fn far_along_a_very_long_line(editor: &mut TextEditor) {
    let text = |unit: &str, bytes: usize| unit.repeat(bytes / unit.len());
    let json = text("{\"key\": 12345, \"word\": true}, ", 20_000);
    let half = &json[..10_000];
    let mono = (Font::Courier, 16);
    let sans = (Font::Helvetica, 14);
    let lines = [
        (mono, json.clone()),
        (mono, text("كلمة ", 20_000)),
        (mono, text("日本語", 20_000)),
        (mono, text("-", 20_000)),
        (sans, text(" ", 10_000) + &text("كلمة ", 10_000)),
        (mono, text("e\u{301}\u{301}\u{301}", 10_000) + half),
        (mono, half.to_string() + &text("كلمة ", 10_000)),
        // Narrow for its bytes, then wide: the next guess is before the text
        // that was measured.
        (
            mono,
            json[..200].to_string() + &text("नमस्ते दुनिया ", 10_000) + half,
        ),
        (
            mono,
            json[..200].to_string() + &text("كلمة ", 10_000) + half,
        ),
        (sans, text(".", 10_000) + &text("CAPITALS ", 10_000)),
    ];
    for ((font, size), line) in &lines {
        editor.set_text_font(*font);
        editor.set_text_size(*size);
        editor.buffer().unwrap().set_text(line);
        for part in 0..=8 {
            let pos = (0..=line.len() * part / 8)
                .rev()
                .find(|&i| line.is_char_boundary(i))
                .unwrap() as i32;
            editor.set_insert_position(pos);
            editor.show_insert_position();
            fltk::app::check();
            click_at(editor, line, pos);
        }
    }

    // Pango counts a width in 1/1024 pixel in 32 bits. Over 2 million pixels it
    // gives 0, over 4 million a small width again, and neither may be taken
    // for a place before the pointer. The first letters are narrow, so the
    // first guess is far too long. Not scrolled there: drawing it takes long.
    editor.set_text_font(Font::Helvetica);
    editor.set_text_size(64);
    for unit in ["some words ", "WWW "] {
        let line = "i".repeat(200) + &text(unit, 150_000);
        editor.buffer().unwrap().set_text(&line);
        editor.set_insert_position(0);
        editor.show_insert_position();
        fltk::app::check();
        draw::set_font(Font::Helvetica, 64);
        let letter = draw::width(&unit.repeat(20)) / (20 * unit.len()) as f64;
        for x in [20_000.0, 1_400_000.0, 1_750_000.0, 2_000_000.0] {
            click_at(editor, &line, (x / letter) as i32);
        }
    }
}

/// Digits, then words: the search looks for the pointer on one side of the first
/// letter only. Too many digits may be too wide for Pango, so on both sides of
/// that limit (about 90,000 of them at size 16, and 45,000 at 32), and with
/// digits that really are too wide: near the start, inside the digits, and just
/// and far past the first letter (T0232).
fn past_many_digits(editor: &mut TextEditor) {
    editor.set_text_font(Font::Courier);
    for (size, digits) in [
        (16, 80_000),
        (16, 112_000),
        (16, 300_000),
        (32, 40_000),
        (32, 60_000),
        (32, 112_000),
    ] {
        editor.set_text_size(size);
        let line = "1".repeat(digits) + &"some words ".repeat(200);
        editor.buffer().unwrap().set_text(&line);
        editor.set_insert_position(0);
        editor.show_insert_position();
        fltk::app::check();
        draw::set_font(Font::Courier, size);
        let digit = draw::width("11111") / 5.0;
        for pos in [
            40,
            digits / 3,
            digits - 20,
            digits + 1,
            digits + 100,
            digits + 2_000,
        ] {
            if pos as f64 * digit < 2_000_000.0 {
                click_at(editor, &line, pos as i32);
            }
        }
    }
}

/// Clicks where the cursor stands at `pos`: finds that place, in a few
/// measurements.
fn click_at(editor: &TextEditor, line: &str, pos: i32) {
    let (x, y) = editor.position_to_xy(pos);
    let before = MEASURED.load(Ordering::Relaxed);
    let found = editor.xy_to_position(x, y + 3, PositionType::Cursor);
    let measured = MEASURED.load(Ordering::Relaxed) - before;
    let what = format!("{:?}..., {pos}", line.chars().take(9).collect::<String>());
    assert!(measured > 0, "{what}: the measurements are not counted");
    assert!(measured <= MOST, "{what}: {measured} measurements");
    let at = editor.position_to_xy(found).0;
    assert!((at - x).abs() <= 1, "{what}: {found}, at {at} and not {x}");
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
            draw::width(&named(text))
        };
        let mut ends = Vec::new();
        let mut i = 0;
        while !is_tab && i < text.len() {
            let bytes = text.as_bytes().as_ptr_range();
            // SAFETY: both pointers are in `text`, the first at a character.
            let next =
                unsafe { fl_utf8_next_composed_char(bytes.start.add(i).cast(), bytes.end.cast()) };
            i = (next as usize - bytes.start as usize).min(text.len());
            ends.push((i, draw::width(&named(&text[..i])) as i32));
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
