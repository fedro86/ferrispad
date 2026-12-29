//! T0226: FLTK's bidi layout (`Fl_Text_Display_bidi.cxx` in our fork) trusts
//! nothing the bidi hook returns. A line whose runs overlap, leave a gap, are
//! out of order or outside the line is drawn, clicked and measured exactly as
//! with no hook at all, and nothing crashes.
//!
//! The hooks here are stand-ins that FerrisPad's own
//! (`app::services::bidi`) can never behave like. Needs a display, as
//! `tests/rtl_layout_ui.rs`; X11 only.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};

use ferris_pad::app::services::bidi::{is_control, set_paragraph_rtl};
use fltk::prelude::*;
use fltk::text::{PositionType, TextBuffer, TextEditor};
use fltk::window::Window;
use fltk_sys::text::Fl_Text_Display_set_bidi_hook;
use support::ui_layout::display_available;
use unicode_bidi::{BidiClass, bidi_class};

type Run = [c_int; 3];

thread_local! {
    /// The runs the stand-in hook writes, and the number it returns for
    /// them: the first call's, then every later one's of the same layout.
    static RUNS: RefCell<Vec<Run>> = const { RefCell::new(Vec::new()) };
    static COUNTS: Cell<[c_int; 2]> = const { Cell::new([0, 0]) };
    static CALLS: Cell<usize> = const { Cell::new(0) };
}

/// Writes RUNS as far as they fit, whatever count it returns.
unsafe extern "C" fn stand_in(
    _text: *const c_char,
    _len: c_int,
    _start: c_int,
    _end: c_int,
    _rtl: c_int,
    runs: *mut c_int,
    max_runs: c_int,
) -> c_int {
    CALLS.with(|c| c.set(c.get() + 1));
    RUNS.with_borrow(|found| {
        for (i, run) in found.iter().take(max_runs as usize).enumerate() {
            // SAFETY: FLTK gives room for `max_runs` runs, and i < max_runs.
            unsafe { runs.add(3 * i).cast::<Run>().write(*run) };
        }
    });
    // The first call of a layout has room for 32 runs.
    COUNTS.get()[usize::from(max_runs != 32)]
}

/// While it is set, there is no memory for `NO_ROOM` bytes.
static NO_MEMORY: AtomicBool = AtomicBool::new(false);
/// The room for a line of 8193 to 16384 pieces, of 32 bytes each.
const NO_ROOM: usize = 32 * 16_384;

unsafe extern "C" {
    fn __libc_realloc(old: *mut c_void, size: usize) -> *mut c_void;
}

/// The C library's own, for this whole program, but for `NO_MEMORY`.
#[unsafe(no_mangle)]
unsafe extern "C" fn realloc(old: *mut c_void, size: usize) -> *mut c_void {
    if size == NO_ROOM && NO_MEMORY.load(Ordering::Relaxed) {
        return std::ptr::null_mut();
    }
    // SAFETY: the caller keeps realloc's contract.
    unsafe { __libc_realloc(old, size) }
}

fn use_hook(runs: Vec<Run>, counts: [c_int; 2]) {
    RUNS.set(runs);
    COUNTS.set(counts);
    // SAFETY: `stand_in` writes at most the room it is given.
    unsafe { Fl_Text_Display_set_bidi_hook(Some(stand_in)) };
}

fn no_hook() {
    // SAFETY: NULL turns the layout off.
    unsafe { Fl_Text_Display_set_bidi_hook(None) };
}

/// How often FLTK asks the hook to place the cursor at the start of `line`.
fn calls_for(editor: &mut TextEditor, line: &str) -> usize {
    editor.buffer().unwrap().set_text(line);
    CALLS.set(0);
    editor.position_to_xy(0);
    CALLS.get()
}

/// The window with `text` in the editor, and no cursor.
fn pixels(window: &mut Window, editor: &mut TextEditor, text: &str) -> Vec<u8> {
    editor.buffer().unwrap().set_text(text);
    editor.show_cursor(false);
    editor.redraw();
    fltk::app::flush();
    window.make_current();
    let image = fltk::draw::capture_window(window).expect("the window's pixels");
    image.to_rgb_data()
}

/// Everything FLTK's layout answers about the line: the cursor's x at every
/// character, and the position a click finds every 3 pixels. Draws it too,
/// with a selection inside.
fn answers(editor: &mut TextEditor, line: &str) -> (Vec<i32>, Vec<i32>) {
    let mut buffer = editor.buffer().unwrap();
    buffer.select(2, 9);
    editor.redraw();
    fltk::app::flush();
    buffer.unselect();
    editor.redraw();
    fltk::app::flush();
    let xs = line
        .char_indices()
        .map(|(i, _)| editor.position_to_xy(i as i32).0)
        .chain([editor.position_to_xy(line.len() as i32).0])
        .collect();
    let y = editor.position_to_xy(0).1 + 2;
    let clicks = (0..editor.w())
        .step_by(3)
        .map(|x| editor.xy_to_position(x, y, PositionType::Cursor))
        .collect();
    (xs, clicks)
}

#[test]
fn bad_runs_leave_the_line_to_fltk() {
    if !display_available() {
        return;
    }
    let mut window = Window::new(0, 0, 900, 200, "bidi hook");
    let mut editor = TextEditor::new(0, 0, 900, 200, "");
    editor.set_buffer(TextBuffer::default());
    window.end();
    window.show();

    // 6 letters of 2 bytes, a tab, then 40 letters and spaces.
    let line = format!("אבגדהו\t{}", "ab c".repeat(10));
    let len = line.len() as c_int;
    editor.buffer().unwrap().set_text(&line);
    no_hook();
    for _ in 0..20 {
        fltk::app::wait_for(0.02).unwrap(); // until the window is drawn
    }
    let plain = answers(&mut editor, &line);

    // First, good runs are used: the checks below prove something.
    use_hook(vec![[0, 12, 1], [12, len, 0]], [2, 2]);
    let laid_out = answers(&mut editor, &line);
    assert_ne!(laid_out, plain, "good runs are laid out");
    assert!(laid_out.0[0] > laid_out.0[3], "the Hebrew letters go left");

    let bad: Vec<(&str, Vec<Run>)> = vec![
        ("overlapping", vec![[0, 12, 1], [10, len, 0]]),
        ("the same run twice", vec![[0, len, 1], [0, len, 1]]),
        ("a gap", vec![[0, 10, 1], [12, len, 0]]),
        ("unordered", vec![[12, len, 0], [0, 12, 1]]),
        ("ends too late", vec![[0, 12, 1], [12, len + 1, 0]]),
        ("ends far too late", vec![[0, 12, 1], [12, c_int::MAX, 0]]),
        ("ends too early", vec![[0, 12, 1], [12, len - 1, 0]]),
        ("starts before the line", vec![[-1, 12, 1], [12, len, 0]]),
        ("starts far before", vec![[c_int::MIN, 12, 1], [12, len, 0]]),
        ("empty run", vec![[0, 0, 1], [0, len, 0]]),
        ("backwards run", vec![[0, 12, 1], [12, 4, 0]]),
        ("inside a letter", vec![[0, 3, 1], [3, len, 0]]),
        ("level too high", vec![[0, 12, 127], [12, len, 0]]),
        ("negative level", vec![[0, 12, -1], [12, len, 0]]),
    ];
    for (what, runs) in bad {
        let n = runs.len() as c_int;
        use_hook(runs, [n, n]);
        assert_eq!(answers(&mut editor, &line), plain, "{what}");
    }

    // A count that does not match what was written, or what the line can
    // hold, or that changes when FLTK asks again with more room.
    let every_character: Vec<Run> = line
        .char_indices()
        .enumerate()
        .map(|(i, (at, c))| {
            let end = at + c.len_utf8();
            [at as c_int, end as c_int, (i % 3) as c_int]
        })
        .collect();
    let many = every_character.len() as c_int;
    assert!(many > 32, "more runs than FLTK first has room for");
    for (what, counts) in [
        ("negative", [-7, -7]),
        ("lowest", [c_int::MIN, c_int::MIN]),
        ("no runs", [0, 0]),
        ("too few", [many - 1, many - 1]),
        ("more than bytes in the line", [len + 1, len + 1]),
        ("most", [c_int::MAX, c_int::MAX]),
        ("more the second time", [many, many + 1]),
        ("fewer the second time", [many, 1]),
        ("an error the second time", [many, -1]),
    ] {
        use_hook(every_character.clone(), counts);
        CALLS.set(0);
        assert_eq!(answers(&mut editor, &line), plain, "{what}");
        assert!(CALLS.get() > 0, "{what}: the hook was asked");
    }

    // Many good runs, at changing levels, are laid out; every byte of the line
    // can still be reached and nothing is lost: as wide as without the hook.
    use_hook(every_character, [many, many]);
    let (xs, _) = answers(&mut editor, &line);
    assert_ne!(xs, plain.0, "many runs are laid out");

    // The text's own controls are drawn apart, as signs: this PDF would end the
    // override that the letters are drawn in, and "cd" would read forwards.
    // (The Hebrew letter gets the line to the hook.)
    use_hook(vec![[0, 6, 1]], [1, 1]);
    let reversed = pixels(&mut window, &mut editor, "אabcd");
    use_hook(vec![[0, 9, 1]], [1, 1]);
    let with_control = pixels(&mut window, &mut editor, "אab\u{202c}cd");
    let place = |pos| editor.position_to_xy(pos).0;
    assert!(
        place(7) < place(4) && place(4) < place(3),
        "the sign inside"
    );
    let columns = 3 * (place(7) - 1) as usize; // left of c's right edge
    let left = |image: &[u8]| -> Vec<u8> {
        let row = 3 * window.w() as usize;
        image
            .chunks(row)
            .flat_map(|r| r[..columns].to_vec())
            .collect()
    };
    assert!(left(&reversed) == left(&with_control), "\"cd\" after a PDF");
    use_hook(vec![[0, 6, 0]], [1, 1]);
    let forwards = pixels(&mut window, &mut editor, "אabcd");
    assert!(reversed != forwards, "the letters show on screen");

    // Bytes that are no UTF-8 (stray continuation bytes, a cut letter at the
    // end), which the hook claims to have laid out.
    let bytes = b"a\x90b\xD7\x90\xE2\x80\tc\xD7\0";
    // SAFETY: the editor's live buffer, a NUL-terminated string.
    unsafe {
        fltk_sys::text::Fl_Text_Buffer_set_text(
            editor.buffer().unwrap().as_ptr().cast(),
            bytes.as_ptr().cast(),
        );
    }
    let n = bytes.len() as c_int - 1;
    for level in [0, 1, 2] {
        use_hook(vec![[0, n, level]], [1, 1]);
        editor.redraw();
        fltk::app::flush();
        for pos in 0..=n {
            editor.position_to_xy(pos);
        }
        for x in 0..200 {
            let found = editor.xy_to_position(x, 5, PositionType::Character);
            assert!((0..=n).contains(&found), "{found} at {x}");
        }
    }

    // Which lines get to the hook at all: every one with a character that can
    // turn it right to left or a bidi control, and none in another script.
    use_hook(Vec::new(), [0, 0]);
    let turns = |c: &char| matches!(bidi_class(*c), BidiClass::R | BidiClass::AL) || is_control(*c);
    let mut characters: Vec<char> = ('\0'..=char::MAX).filter(turns).collect();
    // One of every four neighbors is enough, and takes a quarter of the time.
    characters.dedup_by_key(|c| *c as u32 / 4);
    assert!(characters.len() > 500, "{}", characters.len());
    for c in characters {
        let asked = calls_for(&mut editor, &format!("a {c}\n"));
        assert!(asked > 0, "U+{:04X} never gets to the hook", c as u32);
    }
    for line in [
        "日本語 — ★ ｱ",
        "한국어",
        "Ελληνικά, ру́сский",
        "हिन्दी ไทย",
        "😀 🦀 €",
    ] {
        assert_eq!(calls_for(&mut editor, line), 0, "{line}");
    }
    layouts_are_kept_but_not_all(&mut editor);
    no_memory_is_no_answer(&mut editor);
    window.begin();
    let mut narrow = TextEditor::new(450, 0, 440, 200, "");
    window.end();
    a_direction_is_not_a_width(&mut editor, &mut narrow);
    no_hook();
}

/// A line that could not be laid out for lack of memory is FLTK's this once,
/// and is asked for again.
fn no_memory_is_no_answer(editor: &mut TextEditor) {
    let line = format!("אב{}", "\t".repeat(10_000));
    use_hook(vec![[0, line.len() as c_int, 1]], [1, 1]);
    NO_MEMORY.store(true, Ordering::Relaxed);
    let asked = calls_for(editor, &line);
    let without = editor.position_to_xy(0).0;
    NO_MEMORY.store(false, Ordering::Relaxed);
    assert!(asked > 0, "the hook was asked");
    CALLS.set(0);
    let with = editor.position_to_xy(0).0;
    assert_eq!(CALLS.get(), 1, "asked again");
    assert!(with > without, "{with}: laid out, not {without}");
}

/// A right-to-left display whose text area is -1 wide, and a left-to-right
/// one with the same text: neither uses the other's layout.
fn a_direction_is_not_a_width(editor: &mut TextEditor, narrow: &mut TextEditor) {
    const LINE: &str = "אבגד הוז";
    let hook = || use_hook(vec![[0, LINE.len() as c_int, 1]], [1, 1]);
    editor.buffer().unwrap().set_text(LINE);
    let mut same = TextBuffer::default();
    same.set_text(LINE);
    narrow.set_buffer(same);
    set_paragraph_rtl(narrow, true);
    for width in 0..40 {
        narrow.resize(450, 0, width, 200);
        narrow.redraw();
        fltk::app::flush(); // which works its text area out
        hook();
        let alone = editor.position_to_xy(4);
        hook();
        let narrow_alone = narrow.position_to_xy(4);
        assert_eq!(editor.position_to_xy(4), alone, "after one {width} wide");
        assert_eq!(narrow.position_to_xy(4), narrow_alone, "{width} wide");
        hook();
        editor.position_to_xy(4);
        assert_eq!(narrow.position_to_xy(4), narrow_alone, "{width} wide, last");
    }
}

/// T0227: a line is laid out once for its draws, cursor moves and clicks, also
/// when it moves; a file with more lines than the cache holds does not fill
/// the memory. What makes a kept layout wrong is in `tests/bidi_cache_ui.rs`.
fn layouts_are_kept_but_not_all(editor: &mut TextEditor) {
    const LETTERS: [&str; 20] = [
        "א", "ב", "ג", "ד", "ה", "ו", "ז", "ח", "ט", "י", "כ", "ל", "מ", "נ", "ס", "ע", "פ", "צ",
        "ק", "ר",
    ];
    let line = |i: usize| [LETTERS[i % 20], LETTERS[i / 20 % 20]].concat();
    let mut buffer = editor.buffer().unwrap();
    // Asks for the layout of each of these lines, alone in the text.
    let mut asked = |lines: std::ops::Range<usize>| {
        CALLS.set(0);
        for i in lines {
            buffer.set_text(&line(i));
            editor.position_to_xy(2);
        }
        CALLS.get()
    };
    use_hook(vec![[0, 4, 1]], [1, 1]);
    assert_eq!(asked(0..1), 1, "a new line");
    assert_eq!(asked(0..1), 0, "the same line again");
    assert_eq!(asked(0..100), 99, "99 more");
    assert_eq!(asked(0..100), 0, "all of them are kept");
    // BIDI_CACHE_LINES is 256.
    assert_eq!(asked(0..356), 256, "the first 100 were kept");
    assert_eq!(asked(100..356), 0, "the last 256 are kept");
    assert_eq!(asked(0..1), 1, "the least recently used one is not");
    // Used again, the oldest one stays, and the next oldest one goes.
    use_hook(vec![[0, 4, 1]], [1, 1]);
    assert_eq!(asked(0..256), 256, "the cache is full");
    assert_eq!(asked(0..1), 0, "the oldest one, used again");
    assert_eq!(asked(256..257), 1, "one more than it holds");
    assert_eq!(asked(0..1), 0, "the one used last is kept");
    assert_eq!(asked(1..2), 1, "the one used longest ago is not");
    use_hook(vec![[0, 4, 1]], [1, 1]);
    assert_eq!(asked(355..356), 1, "a new hook gets every line again");
    use_hook(Vec::new(), [0, 0]);
    assert_eq!(asked(0..1), 1, "a line that the hook leaves to FLTK");
    assert_eq!(asked(0..1), 0, "is not asked for again");
    use_hook(vec![[0, 4, 1]], [1, 1]);

    buffer.set_text(&format!("{}\n", line(355)));
    fltk::app::flush();
    CALLS.set(0);
    buffer.insert(0, "a line above\n");
    editor.redraw();
    fltk::app::flush();
    editor.position_to_xy(15);
    assert_eq!(CALLS.get(), 0, "a line that only moved");
    the_bytes_are_bounded(editor);
}

/// BIDI_CACHE_BYTES is 16 MB. Each tab is a piece of 32 bytes, so a line of
/// 15000 tabs takes about 0.5 MB: 33 of them fit, not 45.
fn the_bytes_are_bounded(editor: &mut TextEditor) {
    let mut buffer = editor.buffer().unwrap();
    let mut asked = |lines: std::ops::Range<usize>| {
        CALLS.set(0);
        for i in lines {
            buffer.set_text(&format!("א{}{}", "\t".repeat(15_000), 10 + i));
            editor.position_to_xy(2);
        }
        CALLS.get()
    };
    use_hook(vec![[0, 15_004, 1]], [1, 1]);
    assert_eq!(asked(0..45), 45, "large lines");
    assert_eq!(asked(15..45), 0, "the last 30 are kept: a page of them");
    assert_eq!(asked(0..10), 10, "the first ones are not");
}
