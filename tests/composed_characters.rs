//! T0229: where FLTK's text display steps from one character to the next, over
//! what is composed of several (an emoji sequence, all that U+200D ties
//! together). In our fork a line end, a space or a tab is never tied to its
//! neighbors, and the steps back stop where the steps on do. No window.

use std::ffi::{CString, c_char};

use fltk as _; // links FLTK

unsafe extern "C" {
    fn fl_utf8_next_composed_char(from: *const c_char, end: *const c_char) -> *const c_char;
    fn fl_utf8_previous_composed_char(from: *const c_char, begin: *const c_char) -> *const c_char;
}

/// The stops from the start of `text` to its end, and from its end back.
fn stops(text: &str) -> (Vec<usize>, Vec<usize>) {
    let owned = CString::new(text).unwrap();
    let begin = owned.as_ptr();
    // SAFETY: both functions read UTF-8 inside the string and its final zero,
    // and return a pointer into it; a bad one ends the loop.
    unsafe {
        let end = begin.add(text.len());
        let (mut on, mut back) = (vec![0], vec![text.len()]);
        while on[on.len() - 1] < text.len() {
            let next = fl_utf8_next_composed_char(begin.add(on[on.len() - 1]), end);
            on.push(next.offset_from(begin) as usize);
        }
        while back[back.len() - 1] > 0 && back.len() <= text.len() {
            let from = begin.add(back[back.len() - 1]);
            let previous = fl_utf8_previous_composed_char(from, begin);
            back.push(previous.offset_from(begin).max(0) as usize);
        }
        back.reverse();
        (on, back)
    }
}

#[test]
fn a_line_end_is_never_tied_to_its_neighbors() {
    for (text, want) in [
        ("a\u{200d}\nb", vec![0, 4, 5, 6]),
        ("a\u{200d}\r\nb", vec![0, 4, 5, 6, 7]),
        ("a\n\u{200d}b", vec![0, 1, 2, 5, 6]),
        ("a\n\u{200d}\nb", vec![0, 1, 2, 5, 6, 7]),
        ("a\n\u{fe0f}\nb", vec![0, 1, 2, 5, 6, 7]),
        ("a\n\u{fe0f}b", vec![0, 1, 2, 5, 6]),
        ("a\n\u{1f3fd}b", vec![0, 1, 2, 6, 7]),
        ("ه\u{200d}\nس", vec![0, 5, 6, 8]),
        ("ه\u{200d}", vec![0, 5]),
        ("\u{200d}ه", vec![0, 3, 5]),
    ] {
        assert_eq!(stops(text), (want.clone(), want), "{text:?}");
    }
}

#[test]
fn a_space_is_never_tied_to_its_neighbors() {
    for (text, want) in [
        ("ه \u{200d}هس", vec![0, 2, 3, 6, 8, 10]),
        ("ه\u{200d} س", vec![0, 5, 6, 8]),
        ("a \u{200d} b", vec![0, 1, 2, 5, 6, 7]),
        ("a\t\u{200d}b", vec![0, 1, 2, 5, 6]),
        ("a \u{200d}🇧🇪b", vec![0, 1, 2, 5, 13, 14]),
    ] {
        assert_eq!(stops(text), (want.clone(), want), "{text:?}");
    }
}

#[test]
fn a_sequence_inside_a_line_is_one_character() {
    for (text, want) in [
        ("a👩\u{200d}🚀b", vec![0, 1, 12, 13]),
        ("👩\u{200d}👩\u{200d}👧\n", vec![0, 18, 19]),
        ("👩🏽\u{200d}✈\u{fe0f}b", vec![0, 17, 18]),
        ("9\u{fe0f}\u{20e3}🇧🇪👍🏽", vec![0, 7, 15, 23]),
        ("a\u{200d}b", vec![0, 5]),
        ("日本 e", vec![0, 3, 6, 7, 8]),
    ] {
        assert_eq!(stops(text), (want.clone(), want), "{text:?}");
    }
}
