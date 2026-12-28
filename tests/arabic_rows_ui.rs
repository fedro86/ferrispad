//! T0234: Arabic and Persian letters show whole in the main editor, whatever
//! font the system takes for them, and nothing changes in a file without them.
//!
//! The letters come from a fallback font that the system chooses, so the test
//! starts itself again for each of [`FONTS`], with a fontconfig file that puts
//! that font next after the main one, and says which ones are missing. The
//! Fedora host has the first four, and Noto Sans Arabic or Vazirmatn alone
//! fails without the fix. CI has none of them: its main font, DejaVu Sans Mono,
//! holds the letters itself, and only the checks with that font run there.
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
/// The same with marks above and below the letters.
const MARKS: &str = "بِسْمِ ٱللَّٰهِ إِلَّا كُلٌّ";
/// No Arabic letter, but other fallback fonts.
const OTHERS: &str = "fn main() {}\nÁgjpq_|\nשלום עולם\n日本語 한국어\nहिन्दी\n😀\n";

fn with_font(font: &str) {
    if !display_available() {
        return;
    }
    let mut rig = rig();
    // Every size once: the others with the font that the machine really uses.
    let sizes: &[i32] = if FONTS.contains(&font) {
        &[16, 32]
    } else {
        &[12, 16, 18, 32]
    };
    for &size in sizes {
        rig.state.set_font_size(size);
        rig.load("others.txt", OTHERS);
        let plain = row_height(&rig);
        for line in LETTERS {
            whole(&mut rig, font, size, line);
        }
        let letters = row_height(&rig);
        over_the_limit(&mut rig, font, size, letters);
        whole(&mut rig, font, size, MARKS);
        let marks = row_height(&rig);
        eprintln!("T0234 {font}, size {size}: rows {plain}, letters {letters}, marks {marks}");
        rig.load("others.txt", OTHERS);
        assert_eq!(row_height(&rig), plain, "{font} {size}: no Arabic letter");
        if letters > plain && size == 16 {
            rows_follow_the_text(&mut rig, [plain, letters, marks]);
            both_panes_alike(&mut rig);
        }
    }
}

/// The height is the one of what the file holds now, after every kind of edit.
fn rows_follow_the_text(rig: &mut Rig, [plain, letters, marks]: [i32; 3]) {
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
    buffer.insert(4, "بِ");
    edit(rig, marks, "a vowel mark");
    buffer.remove(6, 8);
    edit(rig, letters, "only the mark deleted");
    buffer.remove(4, 6);
    buffer.remove(end, end + 2);
    edit(rig, plain, "the last letter deleted");
    buffer.insert(4, "پ");
    buffer.undo().unwrap();
    edit(rig, plain, "a letter typed and undone");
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
        let [l, r] = rig.split_panel.row_heights();
        assert_eq!(l, r, "the panes' rows");
        if plain == 0 {
            plain = l;
        } else {
            assert!(l > plain, "{l} and {plain}, {left:?} {right:?}");
        }
    }
    rig.split_panel.hide();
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
/// where nothing cuts it.
fn whole(rig: &mut Rig, font: &str, size: i32, line: &str) {
    rig.load("arabic.txt", &format!("{line}\n\nend\n"));
    let end = line.len() as i32;
    rig.state.editor.set_insert_position(end + 2);
    rig.state.window.redraw();
    fltk::app::flush();
    let editor = &rig.state.editor;
    let (left, y) = editor.position_to_xy(end);
    let right = editor.position_to_xy(0).0;
    let below = editor.position_to_xy(end + 1).1;
    rig.state.window.make_current();
    let seen = draw::capture_window(&mut rig.state.window).expect("the window's pixels");
    let seen = ink_rows(&seen, left - 3..right + 6, y..below, right + 5);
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
