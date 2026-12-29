//! T0234: Arabic and Persian letters show whole in the main editor, whatever
//! font the system takes for them, and nothing changes in a file without them.
//!
//! The letters come from a fallback font that the system chooses, so the test
//! starts itself again for each of [`FONTS`], with a fontconfig file that puts
//! that font next after the main one, and says which ones are missing. The
//! Fedora host has the first four. CI has none of them, and still checks the
//! fix: the letters of its main font, DejaVu Sans Mono, are higher and lower
//! than the font's rows, and are cut without it.
//!
//! Builds the real main window and `AppState` (as `main.rs` does). Needs a
//! display, as `tests/rtl_layout_ui.rs`. X11 only. One test function on
//! purpose: fltk-rs pins its "UI thread" to the first thread that creates a
//! window.

#![cfg(target_os = "linux")]

mod support;

use ferris_pad::app::plugins::widgets::{SplitDisplayMode, SplitPane, SplitViewRequest};
use fltk::draw;
use fltk::enums::{Color, ColorDepth, Font};
use fltk::prelude::*;
use fltk::surface::ImageSurface;
use fltk::text::{TextDisplay, TextEditor};
use support::draw_timing::{Rig, rig};
use support::ui_layout::display_available;

/// Fonts with Arabic letters, the last one very tall.
const FONTS: [&str; 5] = [
    "Noto Sans Arabic",
    "Vazirmatn",
    "Noto Naskh Arabic",
    "Droid Arabic Kufi",
    "Noto Nastaliq Urdu",
];
const CHILD: &str = "FERRISPAD_TEST_ARABIC_FONT";

#[test]
fn arabic_letters_show_whole() {
    if let Ok(font) = std::env::var(CHILD) {
        return with_font(&font);
    }
    if !display_available() {
        return;
    }
    for font in std::iter::once("the system's own choice").chain(FONTS) {
        let dir = tempfile::tempdir().unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", "arabic_letters_show_whole", "--nocapture"])
            .env(CHILD, font)
            .env("XDG_CONFIG_HOME", dir.path().join("config"))
            .env("XDG_DATA_HOME", dir.path().join("data"));
        if FONTS.contains(&font) {
            let found = std::process::Command::new("fc-list").arg(font).output();
            if found.is_ok_and(|out| out.stdout.is_empty()) {
                eprintln!("T0234: no {font} on this machine, not checked with it");
                continue;
            }
            let conf = dir.path().join("fonts.conf");
            std::fs::write(&conf, fonts_conf(font)).unwrap();
            child.env("FONTCONFIG_FILE", &conf);
        }
        let out = child.output().unwrap();
        let log = String::from_utf8_lossy(&out.stderr);
        for line in log.lines().filter(|l| l.starts_with("T0234")) {
            eprintln!("{line}");
        }
        assert!(out.status.success(), "with {font}:\n{log}");
    }
}

/// The machine's own fonts, with `font` next after the main one.
fn fonts_conf(font: &str) -> String {
    let main = std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", "monospace"])
        .output()
        .expect("fc-match, next to the fc-list that found the font");
    let main = String::from_utf8(main.stdout).unwrap();
    let machine = std::env::var("FONTCONFIG_FILE").unwrap_or("/etc/fonts/fonts.conf".to_string());
    format!(
        r#"<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">{machine}</include>
<alias binding="strong"><family>monospace</family>
<prefer><family>{main}</family><family>{font}</family></prefer></alias>
</fontconfig>"#
    )
}

/// Letters that reach low, letters that reach high, and long words, which a
/// Nastaliq font draws like stairs. All without vowel marks.
const LETTERS: [&str; 5] = [
    "ب",
    "ي إلي",
    "مرحبا بالعالم",
    "این پرونده چگونه",
    "فسيكفيكهم",
];
/// Everyday words, each with a mark: they need no higher rows than the letters
/// alone (one pixel in Droid Arabic Kufi at size 12).
const EVERYDAY: [&str; 4] = ["شكرًا", "محمّد", "أيضًا", "إنَّ"];
/// Marks on a high letter, two on one letter, below a letter, and a whole
/// sentence of an Arabic reader for children.
const MARKS: [&str; 5] = [
    "كلّ مثلًا",
    "أُمّ كُلٌّ",
    "بِسْمِ ٱللَّٰهِ",
    "وَلَدٌ صَغِيرٌ فِي بَيْتٍ",
    "إِيَّاكَ نَعْبُدُ",
];
/// Typed letter by letter: first a mark below a low letter, which goes up when a
/// shadda comes, then low letters with a mark below that the next letter joins.
const TYPED: &str = "يُصَحِّحُ رَحِيمٌ نَسْتَعِينُ إِنِّ مِنّ وَلَدٌ صَغِيرٌ فِي بَيْتٍ شُجِعَ رَحِيمٌ";
/// Everyday letters of Pashto, Uyghur, Kurdish, Sindhi and Urdu, a letter with a
/// presentation form of its own, and the last ones of the block's end.
const OTHER_LANGUAGES: [&str; 7] = ["ټولې", "كېلىدۇ", "ڕۆژ گوڵ", "ڄڻ", "ٹیکنالوجی", "ﷺ", "ۓ ۿ"];
/// No Arabic letter, but other fallback fonts.
const OTHERS: &str = "fn main() {}\nÁgjpq_|\nשלום עולם\n日本語 한국어\nहिन्दी\n😀\n";

fn with_font(font: &str) {
    if !display_available() {
        return;
    }
    let mut rig = rig();
    for size in [12, 16, 18, 32] {
        rig.state.set_font_size(size);
        rig.load("others.txt", OTHERS);
        let plain = row_height(&rig);
        for line in LETTERS {
            whole(&mut rig, font, size, line);
        }
        let letters = row_height(&rig);
        over_the_limit(&mut rig, font, size, letters);
        typing_never_lowers(&mut rig, font, size);
        let mut heights = |lines: &[&str]| -> Vec<i32> {
            let height = |line: &&str| {
                whole(&mut rig, font, size, line);
                row_height(&rig)
            };
            lines.iter().map(height).collect()
        };
        let (everyday, marks) = (heights(&EVERYDAY), heights(&MARKS));
        let others = heights(&OTHER_LANGUAGES);
        eprintln!(
            "T0234 {font}, size {size}: rows {plain}, letters {letters}, \
             everyday words {everyday:?}, marks {marks:?}, other languages {others:?}"
        );
        assert!(
            everyday.iter().all(|&row| row <= letters + 1),
            "{font} {size}: everyday words {everyday:?}, letters {letters}"
        );
        rig.load("others.txt", OTHERS);
        assert_eq!(row_height(&rig), plain, "{font} {size}: no Arabic letter");
        if letters > plain && size == 16 && !FONTS.contains(&font) {
            rows_follow_the_text(&mut rig, [plain, letters]);
            counts_stay_right(&mut rig);
            let editor = rig.state.editor.clone();
            cursor_stays_in_place(&mut rig, &editor, None);
            both_panes_alike(&mut rig);
        }
    }
}

/// Text typed letter by letter only makes the rows higher, and at the end they
/// are those of the same text put there at once.
fn typing_never_lowers(rig: &mut Rig, font: &str, size: i32) {
    let height = |rig: &mut Rig, text: &str| {
        rig.set("typed.txt", "\nend\n");
        let mut buffer = rig.state.editor.buffer().unwrap();
        buffer.insert(0, text);
        rig.state.window.redraw();
        fltk::app::flush();
        row_height(rig)
    };
    let whole = height(rig, TYPED);
    height(rig, "");
    let mut buffer = rig.state.editor.buffer().unwrap();
    let mut heights = vec![];
    for letter in TYPED.chars() {
        buffer.insert(buffer.line_end(0), letter.encode_utf8(&mut [0; 4]));
        rig.state.window.redraw();
        fltk::app::flush();
        heights.push(row_height(rig));
    }
    assert!(
        heights.is_sorted() && heights.last() == Some(&whole),
        "{font} {size}: typed letter by letter {heights:?}, at once {whole}"
    );
}

/// The height is the one of what the file holds now, after every kind of edit.
fn rows_follow_the_text(rig: &mut Rig, [plain, letters]: [i32; 2]) {
    rig.load("edits.txt", OTHERS);
    let mut buffer = rig.state.editor.buffer().unwrap();
    let edit = |rig: &mut Rig, expected: i32, what: &str| {
        rig.pump();
        assert_eq!(row_height(rig), expected, "{what}");
    };
    let end = buffer.length();
    buffer.insert(end, "ي");
    edit(rig, letters, "a letter typed at the end");
    // The buffer's gap is now after the letter: another one before it.
    buffer.insert(0, "ب");
    edit(rig, letters, "and one at the start");
    buffer.remove(0, 2);
    edit(rig, letters, "one of the two deleted");
    buffer.insert(4, "أٌّ");
    rig.pump();
    assert!(row_height(rig) > letters, "a vowel mark");
    buffer.remove(6, 10);
    edit(rig, letters, "only the mark deleted");
    buffer.remove(4, 6);
    buffer.remove(end, end + 2);
    edit(rig, plain, "the last letter deleted");
    buffer.insert(4, "پ");
    buffer.undo().unwrap();
    edit(rig, plain, "a letter typed and undone");
    for letter in ["\u{FE8F}", "\u{06FF}", "\u{0750}"] {
        buffer.insert(4, letter);
        edit(rig, letters, "a letter from an end of a Unicode block");
        buffer.remove(4, 4 + letter.len() as i32);
        edit(rig, plain, "and gone");
    }
    // One letter in a long line, at every place in a block of 32 bytes.
    for letter in ["ب", "\u{0750}", "\u{08A0}", "\u{FE8F}"] {
        for before in 0..33 {
            buffer.set_text(&format!(
                "{}{letter}{}\n",
                "x".repeat(before),
                "日".repeat(20)
            ));
            rig.state.window.redraw();
            fltk::app::flush();
            let row = row_height(rig);
            assert!(row >= letters, "{letter:?} after {before} bytes: {row}");
        }
    }
    // Invisible, and no letter.
    buffer.set_text("a\u{061C}b\nx\n");
    edit(rig, plain, "a direction mark");
    // FLTK takes a joiner and what is around it for one character.
    buffer.set_text("日\u{200D}\nx\n");
    buffer.insert(6, "\u{FE8F}");
    edit(rig, letters, "a letter after a joiner");
    buffer.insert(9, "ٌّ");
    buffer.remove(6, 13);
    edit(rig, plain, "and gone");
    buffer.set_text("پ\nx\n");
    edit(rig, letters, "the text replaced");
    // Another tab, and back.
    let mut other = fltk::text::TextBuffer::default();
    other.set_text(OTHERS);
    rig.state.editor.set_buffer(other);
    edit(rig, plain, "another tab");
    rig.state.editor.set_buffer(buffer);
    edit(rig, letters, "back to the first");
}

/// The display counts letters edit by edit: after many random ones the rows are
/// those of the same text loaded at once.
fn counts_stay_right(rig: &mut Rig) {
    let bits = [
        "ب",
        "ل",
        "ا",
        "ُ",
        "ِ",
        "ّ",
        "ې",
        " ",
        "x",
        "日",
        "\u{200D}",
        "ﺏ",
        "ﷺ",
        "د",
        "كُلٌّ",
    ];
    rig.load("random.txt", "x");
    let mut buffer = rig.state.editor.buffer().unwrap();
    let mut seed = 234u32;
    let mut random = |n: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 16) as usize % n
    };
    for round in 0..60 {
        for _ in 0..5 {
            let text = buffer.text();
            let ends: Vec<i32> = (0..=text.len())
                .filter(|&i| text.is_char_boundary(i))
                .map(|i| i as i32)
                .collect();
            let at = random(ends.len());
            if text.len() > 40 || random(3) == 0 {
                let to = (at + random(6)).min(ends.len() - 1);
                buffer.remove(ends[at], ends[to]);
            } else {
                buffer.insert(ends[at], bits[random(bits.len())]);
            }
        }
        // A last line, whose place says how high the first row is.
        let text = buffer.text();
        buffer.insert(0, "\n");
        rig.state.window.redraw();
        fltk::app::flush();
        let edited = row_height(rig);
        rig.set("random.txt", &format!("\n{text}"));
        rig.state.window.redraw();
        fltk::app::flush();
        assert_eq!(edited, row_height(rig), "round {round}: {text:?}");
        buffer.set_text(&text);
    }
}

/// The first letter and the first mark, typed in the 12th row of a long text,
/// make the rows higher. The cursor stays where it is on screen, to half a row,
/// and so it does when they are deleted, undone and redone. `follower`, the
/// other pane of a split view, shows the same lines.
fn cursor_stays_in_place(rig: &mut Rig, editor: &TextEditor, follower: Option<&TextDisplay>) {
    let text: String = (0..300).map(|n| format!("line {n}\n")).collect();
    let mut editor = editor.clone();
    let mut buffer = editor.buffer().unwrap();
    buffer.set_text(&text);
    if let Some(other) = follower {
        other.buffer().unwrap().set_text(&text);
    }
    rig.pump();
    let line = |n: i32| {
        text.lines()
            .take(n as usize)
            .map(|l| l.len() as i32 + 1)
            .sum()
    };
    // The 12th row; the split view is lower, there the 5th.
    let at = if follower.is_some() { 103 } else { 110 };
    editor.set_insert_position(line(at));
    editor.scroll(100, 0);
    if let Some(other) = follower {
        other.clone().scroll(100, 0);
    }
    rig.pump();
    let place = |editor: &TextEditor| editor.position_to_xy(editor.insert_position()).1;
    let start = place(&editor);
    assert!(start > 0, "the cursor is in view");
    // The cursor's row and the next one are in view, whatever the height.
    let row = |editor: &TextEditor| {
        let next = editor.buffer().unwrap().line_end(editor.insert_position()) + 1;
        editor.position_to_xy(next).1 - place(editor)
    };
    type Step = fn(&mut TextEditor);
    let steps: [(&str, Step); 9] = [
        ("a letter", |e| type_in(e, "ب")),
        ("a mark", |e| type_in(e, "ٍ")),
        ("a second mark", |e| type_in(e, "ّ")),
        ("one deleted", |e| e.kf_backspace()),
        ("all deleted", |e| (0..2).for_each(|_| e.kf_backspace())),
        ("undone", |e| e.undo()),
        ("undone again", |e| e.undo()),
        ("redone", |e| e.redo()),
        ("and typed", |e| type_in(e, "كُلٌّ")),
    ];
    let mut heights = std::collections::BTreeSet::new();
    for (what, step) in steps {
        step(&mut editor);
        rig.pump();
        let height = row(&editor);
        heights.insert(height);
        let moved = place(&editor) - start;
        assert!(
            2 * moved.abs() <= height + 1,
            "{what}: the cursor moved by {moved}, rows of {height}"
        );
        if let Some(other) = follower {
            let lines = [101, 102, 103].map(|n| {
                (
                    editor.position_to_xy(line(n)).1,
                    other.position_to_xy(line(n)).1,
                )
            });
            assert!(
                lines.iter().all(|(a, b)| a == b && *a > 0),
                "{what}: {lines:?}"
            );
        }
    }
    assert!(heights.len() > 2, "the rows changed: {heights:?}");
    // What rounding to a row leaves out does not add up. The split view is too
    // low for these lines.
    buffer.set_text(&text);
    let lines = if follower.is_some() { 0..0 } else { 101..104 };
    for first in lines {
        editor.set_insert_position(line(first));
        editor.scroll(94, 0);
        rig.pump();
        let start = place(&editor);
        for _ in 0..2 {
            for letters in ["ب", "ٍ", "ّ"] {
                type_in(&mut editor, letters);
                rig.pump();
            }
            // All at once: from the highest rows to the lowest.
            let at = editor.insert_position();
            buffer.remove(at - 6, at);
            rig.pump();
        }
        assert_eq!(place(&editor), start, "back and forth in line {first}");
    }
    // The cursor out of view: the first line in view stays.
    editor.set_insert_position(0);
    editor.scroll(100, 0);
    rig.pump();
    let top = |e: &TextEditor| (80..130).find(|&n| e.position_to_xy(line(n)).1 > 0);
    let before = top(&editor);
    buffer.set_text(&buffer.text().replace(['ب', 'ك', 'ل', 'ُ', 'ٌ', 'ّ', 'ٍ'], ""));
    editor.scroll(100, 0);
    rig.pump();
    let before_letter = top(&editor);
    let end = buffer.length();
    buffer.insert(end, "ب");
    rig.pump();
    assert_eq!(
        top(&editor),
        before_letter,
        "the top line, {before:?} at first"
    );
}

/// Types as the editor does, and shows the cursor.
fn type_in(editor: &mut TextEditor, text: &str) {
    editor.insert(text);
    editor.show_insert_position();
}

/// The split view's panes scroll together by lines: Arabic letters in one of
/// them give both the same rows.
fn both_panes_alike(rig: &mut Rig) {
    let side = |content: &str| SplitPane {
        content: content.to_string(),
        label: String::new(),
        line_numbers: true,
        highlights: vec![],
        read_only: true,
    };
    let mut plain = 0;
    for (left, right) in [
        ("a\nb\n", "a\nc\n"),
        ("a\nb\n", "a\nب\n"),
        ("پ\nb\n", "a\n"),
    ] {
        let request = SplitViewRequest {
            title: "rows".to_string(),
            left: side(left),
            right: side(right),
            actions: vec![],
            display_mode: SplitDisplayMode::Panel,
        };
        let settings = rig.state.settings.borrow().clone();
        let state = &mut rig.state;
        state.widget.show_split_view(
            1,
            "test",
            &request,
            &mut rig.split_panel,
            &mut state.highlight,
            &mut state.view,
            &state.tab_manager,
            &settings,
        );
        // As dispatch.rs does: the panel takes the lower part of the column.
        let panel = rig.split_panel.widget().clone();
        let mut column = fltk::group::Flex::from_dyn_widget(&panel.parent().unwrap()).unwrap();
        column.fixed(&panel, 300);
        column.recalc();
        rig.state.window.redraw();
        rig.pump();
        let [l, r] = pane_rows(rig);
        assert_eq!(l, r, "the panes' rows");
        if plain == 0 {
            plain = l;
        } else {
            assert!(l > plain, "{l} and {plain}, {left:?} {right:?}");
        }
    }
    // The right pane can be edited: the left one follows.
    let (left, mut right) = rig.split_panel.panes();
    let mut buffer = right.buffer().unwrap();
    left.buffer().unwrap().set_text("a\nb\n");
    buffer.set_text("a\nb\n");
    rig.pump();
    assert_eq!(pane_rows(rig), [plain; 2], "no letter any more");
    buffer.insert(0, "ب");
    rig.pump();
    let [l, r] = pane_rows(rig);
    assert!(
        l == r && l > plain,
        "a letter typed on the right: {l} and {r}"
    );
    let mut other = fltk::text::TextBuffer::default();
    other.set_text("a\nb\n");
    right.set_buffer(other);
    rig.pump();
    let row = left.position_to_xy(2).1 - left.position_to_xy(0).1;
    assert_eq!(row, plain, "another buffer on the right");
    right.set_buffer(buffer);
    cursor_stays_in_place(rig, &right, Some(&left));
    lowest_rows_alike(rig, &left, &mut right);
    rig.split_panel.hide();
}

/// The first letter typed in one of the lowest rows of the right pane, which
/// scrolls to keep the cursor in view: the left one still shows the same lines.
fn lowest_rows_alike(rig: &mut Rig, left: &TextDisplay, right: &mut TextEditor) {
    let text: String = (100..400).map(|n| format!("line {n}\n")).collect();
    let line = |n: i32| 9 * n;
    let mut checked = 0;
    for row in 0..30 {
        left.buffer().unwrap().set_text(&text);
        right.buffer().unwrap().set_text(&text);
        rig.pump();
        right.set_insert_position(line(100 + row));
        right.scroll(100, 0);
        left.clone().scroll(100, 0);
        rig.pump();
        if right.position_to_xy(line(100 + row)).1 <= 0 {
            break;
        }
        type_in(right, "ب");
        rig.pump();
        // The line of the cursor: what is before the letter is the same.
        let at = line(100 + row);
        let (r, l) = (right.position_to_xy(at).1, left.position_to_xy(at).1);
        assert!(r == l && r > 0, "row {row}: right pane at {r}, left at {l}");
        checked += 1;
    }
    assert!(checked > 5, "rows checked: {checked}");
}

/// The height of the first row in the left and the right pane.
fn pane_rows(rig: &Rig) -> [i32; 2] {
    fn first(pane: &impl DisplayExt) -> i32 {
        let second = pane.buffer().unwrap().line_end(0) + 1;
        pane.position_to_xy(second).1 - pane.position_to_xy(0).1
    }
    let (left, right) = rig.split_panel.panes();
    [first(&left), first(&right)]
}

fn row_height(rig: &Rig) -> i32 {
    let editor = &rig.state.editor;
    let end = editor.buffer().unwrap().line_end(0) + 1;
    editor.position_to_xy(end).1 - editor.position_to_xy(0).1
}

/// A line too long for the bidi layout, which FLTK draws by itself: its first
/// row has whole letters too.
fn over_the_limit(rig: &mut Rig, font: &str, size: i32, row: i32) {
    let word = LETTERS[1];
    rig.load(
        "long.txt",
        &format!("    {}\n", format!("{word} ").repeat(3000)),
    );
    rig.state.window.redraw();
    fltk::app::flush();
    let (x, y) = rig.state.editor.position_to_xy(0);
    rig.state.window.make_current();
    let seen = draw::capture_window(&mut rig.state.window).expect("the window's pixels");
    let seen = ink_rows(&seen, x + 1..x + 20 * size, y..y + row, x + 1);
    assert_eq!(
        seen,
        drawn_free(word, 20 * size, size),
        "{font}, size {size}: rows of ink of a long line, and drawn free"
    );
}

/// `line`, above an empty one, has as many rows of ink as the same text drawn
/// where nothing cuts it. Spaces around it keep it off the text area's edge.
fn whole(rig: &mut Rig, font: &str, size: i32, line: &str) {
    rig.set("arabic.txt", &format!("    {line}    \n\nend\n"));
    let editor = &mut rig.state.editor;
    let buffer = editor.buffer().unwrap();
    editor.set_insert_position(buffer.line_end(0) + 2);
    rig.state.window.redraw();
    fltk::app::flush();
    let editor = &rig.state.editor;
    let end = buffer.line_end(0);
    let ((one, y), (other, _)) = (editor.position_to_xy(0), editor.position_to_xy(end));
    let (left, right) = (one.min(other), one.max(other));
    let below = editor.position_to_xy(end + 1).1;
    rig.state.window.make_current();
    let seen = draw::capture_window(&mut rig.state.window).expect("the window's pixels");
    let seen = ink_rows(&seen, left + 1..right - 1, y..below, left + 1);
    let free = drawn_free(line, right - left + 40, size);
    assert_eq!(
        seen, free,
        "{font}, size {size}: rows of ink of {line:?} in the editor, and drawn free"
    );
}

/// The rows of ink of `line` where nothing cuts it, on a surface `w` wide.
fn drawn_free(line: &str, w: i32, size: i32) -> usize {
    let h = 8 * size;
    let surface = ImageSurface::new(w, h, false);
    ImageSurface::push_current(&surface);
    draw::draw_rect_fill(0, 0, w, h, Color::White);
    draw::set_draw_color(Color::Black);
    draw::set_font(Font::Courier, size);
    draw::draw_text(line, 10, 4 * size);
    ImageSurface::pop_current();
    ink_rows(&surface.image().expect("the drawn text"), 0..w, 0..h, w - 1)
}

/// How many rows from the first to the last with ink, in this part of `image`.
/// Column `paper` has none.
fn ink_rows(
    image: &fltk::image::RgbImage,
    xs: std::ops::Range<i32>,
    ys: std::ops::Range<i32>,
    paper: i32,
) -> usize {
    let width = image.data_w();
    let data = image.convert(ColorDepth::Rgb8).unwrap().to_rgb_data();
    let at = |x: i32, y: i32| i32::from(data[3 * (y * width + x) as usize]);
    let rows: Vec<i32> = ys
        .map(|y| {
            let paper = at(paper, y);
            xs.clone().map(|x| (at(x, y) - paper).abs()).max().unwrap()
        })
        .collect();
    let faint = rows.iter().max().unwrap() / 5;
    let first = rows.iter().position(|&ink| ink > faint).expect("ink");
    let last = rows.iter().rposition(|&ink| ink > faint).unwrap();
    last - first + 1
}
