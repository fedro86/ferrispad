//! Bidi levels for the editor's lines with right-to-left text (T0226).
//!
//! FerrisPad's fork of FLTK (`fltk-sys` in `Cargo.toml`) lays out such a line
//! on its own: `Fl_Text_Display_bidi.cxx` there cuts it into pieces, puts them
//! in visual order, draws them, and maps the cursor, clicks and the selection.
//! It asks this module for the levels, through a hook ([`install`]): the
//! Unicode Bidirectional Algorithm (UAX #9) runs here, with the `unicode-bidi`
//! crate, not in C++.
//!
//! Two paragraph modes ([`set_paragraph_rtl`]):
//! - the default: each line reads in its own direction, from its first strong
//!   letter (rules P2 and P3), and is laid out from the left;
//! - right to left: every line is a right-to-left paragraph, laid out from
//!   the right. The document's reading order sets it (T0231).
//!
//! A line with no character of a right-to-left script never gets here in the
//! default mode (FLTK looks at its bytes first). One that needs no layout
//! after all gets `None`: FLTK then draws it on its
//! own, unchanged path.

use std::ffi::{c_char, c_int};
use std::ops::Range;

use fltk::prelude::*;
use fltk::text::{TextDisplay, TextEditor};
use unicode_bidi::{BidiInfo, Level};

/// Bytes `start..end` of a logical line at one bidi embedding `level` (odd:
/// right to left).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelRun {
    pub start: usize,
    pub end: usize,
    pub level: u8,
}

/// The level runs, in logical order, of the visual line `visual` of the
/// logical line `line` (all of it, or one part of a wrapped line), in a
/// right-to-left paragraph (`rtl`) or in the line's own direction.
///
/// The levels are resolved on the whole logical line, so a space or a comma at
/// a wrap point gets its level from the text on both sides of it. Rule L1
/// (tabs and the spaces at a line's end take the paragraph's level) is then
/// applied to the visual line alone, as the algorithm asks.
///
/// `None` when FLTK draws the visual line on its own path: it all reads left
/// to right in the default mode, or the logical line holds more than one
/// paragraph (a CR-only file is one line to FLTK), or `visual` is not a range
/// of whole characters of `line`.
pub fn level_runs(line: &str, visual: Range<usize>, rtl: bool) -> Option<Vec<LevelRun>> {
    if line.get(visual.clone()).is_none_or(str::is_empty) {
        return None;
    }
    let info = BidiInfo::new(line, rtl.then(Level::rtl));
    let [paragraph] = info.paragraphs.as_slice() else {
        return None;
    };
    let levels = info.reordered_levels(paragraph, visual.clone());
    let mut runs: Vec<LevelRun> = Vec::new();
    for (at, level) in levels
        .iter()
        .enumerate()
        .take(visual.end)
        .skip(visual.start)
    {
        let level = level.number();
        match runs.last_mut() {
            Some(run) if run.level == level => run.end = at + 1,
            _ => runs.push(LevelRun {
                start: at,
                end: at + 1,
                level,
            }),
        }
    }
    (rtl || runs.iter().any(|run| run.level != 0)).then_some(runs)
}

/// The hook FLTK calls (`Fl_Text_Display::bidi_hook`): `len` bytes of UTF-8 at
/// `text` (a logical line), the visual line `start..end` in it, the paragraph
/// mode, and room for `max_runs` runs of three ints at `runs`. Returns the
/// number of runs (FLTK calls again with more room when it is larger than
/// `max_runs`), 0 when the line needs no bidi layout, -1 when it cannot be
/// laid out (not UTF-8): FLTK then draws it on its own path.
///
/// # Safety
/// `text` points to `len` readable bytes and `runs` to `3 * max_runs` writable
/// ints, both alive for the call and not aliased (FLTK's own buffers).
unsafe extern "C" fn bidi_hook(
    text: *const c_char,
    len: c_int,
    start: c_int,
    end: c_int,
    rtl: c_int,
    runs: *mut c_int,
    max_runs: c_int,
) -> c_int {
    let (Ok(len), Ok(start), Ok(end), Ok(room)) = (
        usize::try_from(len),
        usize::try_from(start),
        usize::try_from(end),
        usize::try_from(max_runs),
    ) else {
        return -1;
    };
    if text.is_null() || runs.is_null() {
        return -1;
    }
    // SAFETY: `text` points to `len` readable bytes (the contract above).
    let bytes = unsafe { std::slice::from_raw_parts(text.cast::<u8>(), len) };
    let Ok(line) = std::str::from_utf8(bytes) else {
        return -1;
    };
    // A panic must not cross into C++: it would end the process.
    let found = match std::panic::catch_unwind(|| level_runs(line, start..end, rtl != 0)) {
        Ok(Some(found)) => found,
        Ok(None) => return 0,
        Err(_) => return -1,
    };
    let Ok(count) = c_int::try_from(found.len()) else {
        return -1;
    };
    if found.len() > room {
        return count;
    }
    for (i, run) in found.iter().enumerate() {
        // `start` and `end` came in as ints, and a run lies between them.
        let triple = [run.start as c_int, run.end as c_int, c_int::from(run.level)];
        // SAFETY: `i < found.len() <= max_runs`, so the three ints at `3 * i`
        // are inside `runs` (the contract above).
        unsafe { runs.add(3 * i).cast::<[c_int; 3]>().write(triple) };
    }
    count
}

/// Hands the hook to FLTK: from then on every text display lays out its lines
/// with right-to-left text in visual order.
pub fn install() {
    // SAFETY: FLTK stores a plain function pointer, and calls it as
    // `bidi_hook`'s contract asks.
    unsafe { fltk_sys::text::Fl_Text_Display_set_bidi_hook(Some(bidi_hook)) };
}

/// Gives back the memory of the line layouts FLTK keeps, up to 16 MB with a
/// copy of their text. Those still on screen are made again at the next draw.
pub fn free_layouts() {
    install(); // FLTK empties its cache whenever the hook is set
}

/// Lays the paragraphs of an editor or a text display out right to left,
/// from the right edge (`true`), or each line in its own direction, from the
/// left (`false`, the default). A change goes back to the lines' start edge,
/// as scrolled sideways the view could show none of the text. Returns whether
/// it was a change.
pub fn set_paragraph_rtl<D: DisplayExt>(display: &mut D, rtl: bool) -> bool {
    let widget = display.as_widget_ptr().cast();
    // SAFETY: `widget` is the live widget of `display`. For an editor that is
    // the Fl_Text_Editor these C functions take. For a plain Fl_Text_Display
    // (the split view's left pane) the call is formally undefined behaviour
    // in C++: a member call through a pointer to a class the object is not.
    // It works today because paragraph_rtl() is a non-virtual member of
    // Fl_Text_Display, the only base of Fl_Text_Editor, at offset 0: the call
    // gets the right `this` and touches only members the object has. The
    // proper fix is an Fl_Text_Display_set_paragraph_rtl in a later release
    // of the fork.
    unsafe {
        if (fltk_sys::text::Fl_Text_Editor_paragraph_rtl(widget) != 0) == rtl {
            return false;
        }
        fltk_sys::text::Fl_Text_Editor_set_paragraph_rtl(widget, c_int::from(rtl));
    }
    display.scroll(display.scroll_row(), 0);
    true
}

/// Gives two text displays that stand side by side rows of the same height: on
/// Linux a text with Arabic letters has higher ones (T0234), and the other side
/// has to follow.
pub fn same_rows(left: &TextDisplay, right: &TextEditor) {
    // SAFETY: `as_widget_ptr` is the live Fl_Text_Display, or the Fl_Text_Editor
    // that is one; each forgets the other when it is deleted.
    unsafe {
        fltk_sys::text::Fl_Text_Display_same_rows_as(
            left.as_widget_ptr().cast(),
            right.as_widget_ptr().cast(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(line: &str, visual: Range<usize>, rtl: bool) -> Vec<(&str, u8)> {
        level_runs(line, visual, rtl)
            .expect("laid out")
            .iter()
            .map(|r| (&line[r.start..r.end], r.level))
            .collect()
    }

    fn runs(line: &str, rtl: bool) -> Vec<(&str, u8)> {
        part(line, 0..line.len(), rtl)
    }

    /// FLTK's own path: the default mode with no right-to-left character
    /// needs no layout, whatever its script.
    #[test]
    fn a_line_without_rtl_text_needs_no_layout() {
        for line in [
            "fn main() { println!(\"hi\"); }",
            "Größe 日本語 Ελληνικά",
            "",
        ] {
            assert_eq!(level_runs(line, 0..line.len(), false), None, "{line}");
        }
    }

    #[test]
    fn arabic_and_hebrew_lines_are_one_rtl_run() {
        for line in ["مرحبا بالعالم", "שלום עולם"] {
            assert_eq!(runs(line, false), [(line, 1)]);
            assert_eq!(runs(line, true), [(line, 1)]);
        }
    }

    /// An Arabic line reads right to left; the Latin words and the numbers in
    /// it, European and Persian, are left-to-right runs.
    #[test]
    fn words_and_digits_in_a_rtl_line() {
        assert_eq!(
            runs("هذا FerrisPad الإصدار 1.0.0 لعام", false),
            [
                ("هذا ", 1),
                ("FerrisPad", 2),
                (" الإصدار ", 1),
                ("1.0.0", 2),
                (" لعام", 1)
            ]
        );
        assert_eq!(runs("سلام ۱۲۳۴", false), [("سلام ", 1), ("۱۲۳۴", 2)]);
    }

    #[test]
    fn a_latin_line_keeps_its_direction_around_an_arabic_word() {
        assert_eq!(
            runs("Hello مرحبا world 42", false),
            [("Hello ", 0), ("مرحبا", 1), (" world 42", 0)]
        );
        assert_eq!(runs("Hello world", true), [("Hello world", 2)]);
    }

    /// Rule L1: a tab takes the paragraph's level, and so do the spaces at
    /// the line's end.
    #[test]
    fn a_tab_and_trailing_spaces_take_the_paragraph_level() {
        assert_eq!(runs("abc\tdef", true), [("abc", 2), ("\t", 1), ("def", 2)]);
        assert_eq!(runs("a אב  ", false), [("a ", 0), ("אב", 1), ("  ", 0)]);
    }

    /// Rule N0: both brackets take the direction of what they enclose or of
    /// the paragraph, never one each.
    #[test]
    fn brackets_stay_a_pair() {
        assert_eq!(
            runs("אב (cd) הו", false),
            [("אב (", 1), ("cd", 2), (") הו", 1)]
        );
        assert_eq!(runs("a (אב) c", false), [("a (", 0), ("אב", 1), (") c", 0)]);
    }

    /// An override forces the level of the letters in it. The control itself
    /// has the level of what is before it.
    #[test]
    fn overrides_force_the_level() {
        assert_eq!(
            runs("left \u{202e}WXYZ\u{202c} right", false),
            [("left \u{202e}", 0), ("WXYZ\u{202c}", 1), (" right", 0)]
        );
        assert_eq!(
            runs("אב \u{202d}גד\u{202c} ה", false),
            [("אב \u{202d}", 1), ("גד\u{202c}", 2), (" ה", 1)]
        );
    }

    /// A wrapped line: the second visual line starts with a neutral, "- ",
    /// between two Hebrew words of a Latin line. Its level comes from both, so
    /// it is right to left there; resolved on the visual line alone, it would
    /// start a left-to-right line. The space at the first line's end is rule
    /// L1's.
    #[test]
    fn a_wrapped_line_resolves_neutrals_on_the_whole_line() {
        let line = "abc אבג - דהו xyz";
        let wrap = line.find('-').unwrap();
        assert_eq!(
            part(line, 0..wrap, false),
            [("abc ", 0), ("אבג", 1), (" ", 0)]
        );
        assert_eq!(
            part(line, wrap..line.len(), false),
            [("- דהו", 1), (" xyz", 0)]
        );
        // The second part of a Hebrew line, all Latin: still inside a
        // right-to-left paragraph.
        let line = "אבג abc, def";
        assert_eq!(part(line, 7..line.len(), false), [("abc, def", 2)]);
    }

    /// More than one paragraph (a CR inside), or a range that cuts a
    /// character or leaves the line: FLTK's own path, and no panic.
    #[test]
    fn what_cannot_be_laid_out_is_left_to_fltk() {
        assert_eq!(level_runs("אב\rגד", 0..9, false), None);
        assert_eq!(level_runs("אב", 1..4, false), None);
        assert_eq!(level_runs("אב", 0..9, false), None);
        assert_eq!(level_runs("אב", Range { start: 4, end: 2 }, true), None);
    }

    /// Every line made of these characters, up to 4 of them, in both modes:
    /// the runs are in order and cover the line, which FLTK checks again.
    #[test]
    fn runs_always_cover_the_line_in_order() {
        const CHARS: [char; 14] = [
            'a', '1', ' ', '\t', '(', ')', 'א', 'ع', '٣', '\r', '\u{202e}', '\u{202c}', '\u{2067}',
            '\u{2069}',
        ];
        for n in 0..CHARS.len().pow(4) {
            let line: String = (0..4)
                .map(|i| CHARS[n / CHARS.len().pow(i) % CHARS.len()])
                .collect();
            for rtl in [false, true] {
                let Some(runs) = level_runs(&line, 0..line.len(), rtl) else {
                    continue;
                };
                let mut next = 0;
                for run in runs {
                    assert_eq!(run.start, next, "{line:?}");
                    assert!(run.end > run.start && run.level <= 126, "{line:?}");
                    assert!(line.is_char_boundary(run.end), "{line:?}");
                    next = run.end;
                }
                assert_eq!(next, line.len(), "{line:?}");
            }
        }
    }

    fn call(line: &[u8], range: Range<c_int>, rtl: bool, out: &mut [c_int]) -> c_int {
        // SAFETY: `line.len()` readable bytes, room for `out.len() / 3` runs.
        unsafe {
            bidi_hook(
                line.as_ptr().cast(),
                line.len() as c_int,
                range.start,
                range.end,
                c_int::from(rtl),
                out.as_mut_ptr(),
                (out.len() / 3) as c_int,
            )
        }
    }

    #[test]
    fn the_hook_writes_the_runs_when_they_fit() {
        let line = "abc אבג".as_bytes();
        let mut out = [7; 6];
        assert_eq!(call(line, 0..10, false, &mut out[..3]), 2);
        assert_eq!(out, [7; 6], "more runs than room: only their number");
        assert_eq!(call(line, 0..10, false, &mut out), 2);
        assert_eq!(out, [0, 4, 0, 4, 10, 1]);
        assert_eq!(call(b"plain", 0..5, false, &mut out), 0);
    }

    #[test]
    fn the_hook_refuses_what_it_cannot_read() {
        let mut out = [0; 6];
        assert_eq!(call(&[0xD7, 0x28], 0..2, true, &mut out), -1, "not UTF-8");
        assert_eq!(call(b"abc", -1..2, true, &mut out), -1);
        assert_eq!(call(b"abc", 0..4, true, &mut out), 0, "past the end");
    }
}
