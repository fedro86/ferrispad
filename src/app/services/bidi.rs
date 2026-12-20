//! Bidi levels for the editor's right-to-left layout (T0224, a spike).
//!
//! FerrisPad's FLTK is patched (a fork of `fltk-sys`, `[patch.crates-io]`
//! in `Cargo.toml`) so that `Fl_Text_Display` lays a line out in visual
//! runs when it holds a right-to-left character, or when the document's
//! paragraphs are right to left. FLTK asks this module for the runs
//! through a hook ([`install`]): the Unicode Bidirectional Algorithm runs
//! here, with the `unicode-bidi` crate, not in C.
//!
//! Two paragraph modes:
//! - the default: each line reads in its own direction, from its first
//!   strong letter (UBA rules P2-P3), laid out from the left. That is the
//!   order Pango and Core Text already gave a whole line before (T0222),
//!   so the default look does not change; the cursor, clicks and the
//!   selection now follow it;
//! - right to left (Ctrl + Right Shift): every line is a right-to-left
//!   paragraph, right-aligned.
//!
//! A line with no right-to-left character in the default mode never
//! reaches the hook (FLTK checks its bytes first) or gets `0` back, and
//! FLTK draws it on its own, unchanged path.

use std::ffi::{c_char, c_int};

use unicode_bidi::{BidiInfo, Level};

/// One visual run of a line: bytes `start..end` of the line, in logical
/// order, at bidi embedding `level` (odd: right to left).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisualRun {
    pub start: usize,
    pub end: usize,
    pub level: u8,
}

impl VisualRun {
    /// The run reads right to left.
    pub fn is_rtl(&self) -> bool {
        self.level % 2 == 1
    }
}

/// The visual runs of one line, from left to right, for a right-to-left
/// paragraph (`rtl`) or, by default, the line's own direction (its first
/// strong letter). `None` when the line needs no bidi layout: the default
/// mode and no right-to-left character. An empty line of a right-to-left
/// paragraph has no runs.
///
/// The line is taken as a whole paragraph (rule L1 included: trailing
/// spaces go to the paragraph's level). A wrapped line is one visual line
/// of a longer paragraph; the spike resolves its levels on the visual
/// line alone.
pub fn visual_runs(line: &str, rtl: bool) -> Option<Vec<VisualRun>> {
    if line.is_empty() {
        return rtl.then(Vec::new);
    }
    let info = BidiInfo::new(line, rtl.then(Level::rtl));
    if !rtl && !info.has_rtl() {
        return None;
    }
    let mut out = Vec::new();
    for para in &info.paragraphs {
        let (levels, runs) = info.visual_runs(para, para.range.clone());
        out.extend(
            runs.into_iter()
                .filter(|r| !r.is_empty())
                .map(|r| VisualRun {
                    start: r.start,
                    end: r.end,
                    level: levels[r.start].number(),
                }),
        );
    }
    Some(out)
}

/// The hook FLTK calls (`Fl_Text_Display::bidi_hook`): `len` bytes of
/// UTF-8 at `text`, the paragraph direction, room for `max_runs` runs of
/// three ints (start, end, level) at `runs`. Returns the number of runs
/// (FLTK calls again with more room when it is larger than `max_runs`),
/// 0 when the line needs no bidi layout, -1 when it cannot be laid out
/// (not UTF-8): FLTK then draws it on its own path.
///
/// # Safety
/// `text` points to `len` readable bytes and `runs` to `3 * max_runs`
/// writable ints, both alive for the call (FLTK's own buffers).
unsafe extern "C" fn bidi_hook(
    text: *const c_char,
    len: c_int,
    rtl: c_int,
    runs: *mut c_int,
    max_runs: c_int,
) -> c_int {
    let Ok(len) = usize::try_from(len) else {
        return -1;
    };
    if text.is_null() {
        return -1;
    }
    // SAFETY: the caller's contract above.
    let bytes = unsafe { std::slice::from_raw_parts(text.cast::<u8>(), len) };
    let Ok(line) = std::str::from_utf8(bytes) else {
        return -1;
    };
    let Ok(found) = std::panic::catch_unwind(|| visual_runs(line, rtl != 0)) else {
        return -1;
    };
    let Some(found) = found else {
        return 0;
    };
    write_runs(&found, runs, max_runs)
}

/// Writes `found` as int triples into `runs` when they fit in `max_runs`;
/// returns their number either way, -1 if a value does not fit an int.
fn write_runs(found: &[VisualRun], runs: *mut c_int, max_runs: c_int) -> c_int {
    let Ok(n) = c_int::try_from(found.len()) else {
        return -1;
    };
    if n > max_runs || runs.is_null() {
        return n;
    }
    let Ok(room) = usize::try_from(max_runs) else {
        return -1;
    };
    // SAFETY: `runs` holds `3 * max_runs` ints (the hook's contract), and
    // `found.len() <= max_runs`.
    let out = unsafe { std::slice::from_raw_parts_mut(runs, 3 * room) };
    for (slot, run) in out.chunks_exact_mut(3).zip(found) {
        let (Ok(start), Ok(end)) = (c_int::try_from(run.start), c_int::try_from(run.end)) else {
            return -1;
        };
        slot[0] = start;
        slot[1] = end;
        slot[2] = c_int::from(run.level);
    }
    n
}

/// Hands the hook to FLTK (`EditorContainer::new`). Every `Fl_Text_Display` then
/// lays out lines with right-to-left text in visual order.
pub fn install() {
    // SAFETY: a plain function pointer stored by FLTK; `bidi_hook` keeps
    // the contract FLTK calls it with.
    unsafe { fltk_sys::text::Fl_Text_Display_set_bidi_hook(Some(bidi_hook)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs(line: &str, rtl: bool) -> Vec<(&str, u8)> {
        visual_runs(line, rtl)
            .expect("laid out")
            .iter()
            .map(|r| (&line[r.start..r.end], r.level))
            .collect()
    }

    /// Today's path: the default mode with no right-to-left character
    /// needs no layout, whatever its script.
    #[test]
    fn ltr_line_without_rtl_needs_no_layout() {
        assert_eq!(visual_runs("fn main() { println!(\"hi\"); }", false), None);
        assert_eq!(visual_runs("Größenänderung 日本語 Ελληνικά", false), None);
        assert_eq!(visual_runs("", false), None);
    }

    /// An empty line of a right-to-left paragraph has no runs, but is laid
    /// out (its cursor sits at the right edge).
    #[test]
    fn empty_rtl_line_has_no_runs() {
        assert_eq!(visual_runs("", true), Some(vec![]));
    }

    /// The fixture's line 2: one Arabic run, right to left.
    #[test]
    fn arabic_line_is_one_rtl_run() {
        assert_eq!(runs("مرحبا بالعالم", true), vec![("مرحبا بالعالم", 1)]);
        assert_eq!(runs("مرحبا بالعالم", false), vec![("مرحبا بالعالم", 1)]);
    }

    /// The fixture's line 3 in a right-to-left paragraph: "FerrisPad 2.0"
    /// is one left-to-right run (level 2) inside it, and the runs come in
    /// visual order, the line's logical end at the left.
    #[test]
    fn mixed_arabic_line_in_rtl_paragraph() {
        assert_eq!(
            runs("هذا الإصدار FerrisPad 2.0 جديد", true),
            vec![(" جديد", 1), ("FerrisPad 2.0", 2), ("هذا الإصدار ", 1)]
        );
    }

    /// The same line by default: its first strong letter is Arabic, so it
    /// reads right to left as in a right-to-left paragraph (FLTK lays it
    /// out from the left).
    #[test]
    fn arabic_first_line_by_default_reads_right_to_left() {
        assert_eq!(
            runs("هذا الإصدار FerrisPad 2.0 جديد", false),
            vec![(" جديد", 1), ("FerrisPad 2.0", 2), ("هذا الإصدار ", 1)]
        );
    }

    /// A Latin-first line by default reads left to right: the Arabic word
    /// is a right-to-left run inside it (the fixture's line 8).
    #[test]
    fn latin_first_line_by_default_reads_left_to_right() {
        assert_eq!(
            runs("Hello مرحبا world 42", false),
            vec![("Hello ", 0), ("مرحبا", 1), (" world 42", 0)]
        );
    }

    /// A Latin line in a right-to-left paragraph is one left-to-right run
    /// (level 2), right-aligned by FLTK.
    #[test]
    fn latin_line_in_rtl_paragraph() {
        assert_eq!(runs("Hello world", true), vec![("Hello world", 2)]);
    }

    /// Rule L1: a tab goes to the paragraph's level, so it splits a
    /// left-to-right run in a right-to-left paragraph.
    #[test]
    fn tab_takes_the_paragraph_level() {
        assert_eq!(
            runs("abc\tdef", true),
            vec![("def", 2), ("\t", 1), ("abc", 2)]
        );
    }

    /// The hook: runs as int triples, the count when they do not fit, 0
    /// for a line on today's path, -1 for bytes that are not UTF-8.
    #[test]
    fn hook_writes_triples_and_asks_for_room() {
        let line = "abc אבג";
        let mut out = [0 as c_int; 6];
        // SAFETY: line.len() readable bytes, 2 triples of room.
        let n = unsafe {
            bidi_hook(
                line.as_ptr().cast(),
                line.len() as c_int,
                0,
                out.as_mut_ptr(),
                2,
            )
        };
        assert_eq!(n, 2);
        assert_eq!(out, [0, 4, 0, 4, line.len() as c_int, 1]);
        // SAFETY: as above, no room.
        let n = unsafe {
            bidi_hook(
                line.as_ptr().cast(),
                line.len() as c_int,
                1,
                out.as_mut_ptr(),
                1,
            )
        };
        assert_eq!(n, 2, "more runs than room: the count, nothing written");
        let ascii = "plain";
        // SAFETY: as above.
        let n = unsafe {
            bidi_hook(
                ascii.as_ptr().cast(),
                ascii.len() as c_int,
                0,
                out.as_mut_ptr(),
                2,
            )
        };
        assert_eq!(n, 0);
        let bad = [0xD7u8, 0x28];
        // SAFETY: as above.
        let n = unsafe { bidi_hook(bad.as_ptr().cast(), 2, 1, out.as_mut_ptr(), 2) };
        assert_eq!(n, -1);
    }
}
