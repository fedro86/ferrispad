//! The rule "Left always goes left on screen, and Right right" (T0229), for
//! any test that moves the cursor with these keys.
//!
//! Take a [`caret`] before the key and one after it, and give both to
//! [`arrow_problem`].

use ferris_pad::app::services::bidi::level_runs;
use fltk::prelude::*;
use fltk::text::TextEditor;
use unicode_bidi::{BidiClass, bidi_class};

/// The keys Left and Right, alone or with Shift, and with Ctrl.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    Left,
    Right,
    WordLeft,
    WordRight,
}

/// The editor's cursor: its position in the text, its x in the document
/// (scrolling does not change it), and the first byte of its visual line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caret {
    pub pos: usize,
    pub x: i32,
    pub row: usize,
}

/// Where the cursor is, or `None` when its line is scrolled out of view.
pub fn caret(editor: &TextEditor) -> Option<Caret> {
    let pos = editor.insert_position();
    let (x, y) = editor.position_to_xy(pos);
    ((x, y) != (0, 0)).then(|| Caret {
        pos: pos as usize,
        x: x + editor.scroll_col(),
        row: editor.line_start(pos) as usize,
    })
}

/// Where a visible character begins in `line`: not at a combining mark or an
/// invisible character, not after a joiner, not at the alef of a lam-alef, and
/// not at an emoji's skin tone or at the second half of a flag.
pub fn letters(line: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut previous = None;
    for (at, c) in line.char_indices() {
        use BidiClass::{BN, FSI, LRE, LRI, LRO, NSM, PDF, PDI, RLE, RLI, RLO};
        let class = bidi_class(c);
        let invisible = matches!(
            class,
            BN | FSI | LRE | LRI | LRO | PDF | PDI | RLE | RLI | RLO
        ) || matches!(c, '\u{200e}' | '\u{200f}');
        if class == NSM {
            continue; // the letter before a mark still counts as the previous
        }
        let lam_alef = previous == Some('ل') && matches!(c, 'آ' | 'أ' | 'إ' | 'ا');
        let flag = |c| ('\u{1f1e6}'..='\u{1f1ff}').contains(&c);
        let half_flag = flag(c) && previous.is_some_and(flag);
        let emoji_part = half_flag || ('\u{1f3fb}'..='\u{1f3ff}').contains(&c);
        if !invisible && !lam_alef && !emoji_part && previous != Some('\u{200d}') {
            starts.push(at);
        }
        previous = (!half_flag).then_some(c); // the next one begins a new flag
    }
    starts
}

/// FLTK draws a longer line itself (`BIDI_MAX_LINE` in our fork).
const MAX_LINE: usize = 16384;
/// It also draws a visual line of more than 128 pieces: a run is up to three.
const MAX_RUNS: usize = 40;

/// What is wrong with the way `arrow` took the cursor in `editor`, whose text
/// is `text`, from `before` to `after`, or `None`. `rtl` says that the
/// paragraphs are right to left (`bidi::set_paragraph_rtl`).
/// - in one visual line, the cursor goes the way of the key on screen; when
///   FLTK draws the line, that is its position in the text (a combining mark
///   there has no width);
/// - it leaves a visual line, or stays where it is, only at the edge on that
///   side (by words it may leave earlier);
/// - it stays where it is only in the text's first or last line.
///
/// A line over the limits of the bidi layout keeps the file's order, so there
/// is no rule for it.
pub fn arrow_problem(
    editor: &TextEditor,
    text: &str,
    rtl: bool,
    arrow: Arrow,
    before: Caret,
    after: Caret,
) -> Option<String> {
    let start = text[..before.pos].rfind('\n').map_or(0, |i| i + 1);
    let end = text[before.pos..]
        .find('\n')
        .map_or(text.len(), |i| before.pos + i);
    if end - start > MAX_LINE {
        return None;
    }
    let row_end = (editor.line_end(before.row as i32, true) as usize).max(before.row);
    let line = text[start..end].trim_end_matches('\r');
    let visual = before.row - start..(row_end - start).min(line.len());
    let runs = level_runs(line, visual, rtl);
    if runs.as_ref().is_some_and(|runs| runs.len() > MAX_RUNS) {
        return None;
    }
    let left = matches!(arrow, Arrow::Left | Arrow::WordLeft);
    // How far the cursor went the way of the key.
    let ahead = |x: i32| if left { before.x - x } else { x - before.x };
    if before.row == after.row && before != after {
        // FLTK's own path: the file's order, whatever its xs say.
        let good = match runs {
            None => (after.pos < before.pos) == left,
            Some(_) => ahead(after.x) > 0,
        };
        return (!good).then(|| format!("{arrow:?} goes from {before:?} to {after:?}"));
    }
    let word = matches!(arrow, Arrow::WordLeft | Arrow::WordRight);
    // FLTK's previous word does not go to a separator that begins the text.
    if before == after && start > 0 && end < text.len() && !(word && before.pos == 1) {
        return Some(format!("{arrow:?} does not move from {before:?}"));
    }
    if word {
        return None;
    }
    runs.as_ref()?;
    // A row can be cut between a letter and its marks, which go with it.
    let skipped = letters(&text[before.row..row_end])
        .into_iter()
        .map(|i| before.row + i)
        .find(|&at| {
            let (x, y) = editor.position_to_xy(at as i32);
            (x, y) != (0, 0) && ahead(x + editor.scroll_col()) > 0
        });
    skipped.map(|at| format!("{arrow:?} ends the line at {before:?}, before position {at}"))
}
