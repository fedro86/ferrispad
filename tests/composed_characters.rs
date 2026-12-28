//! T0229: where FLTK's text display steps from one character to the next, over
//! what is composed of several (an emoji sequence, all that U+200D ties
//! together). In our fork a line end, a space or a tab is never tied to its
//! neighbors, and nothing after a whole flag is tied to the flag. In the texts
//! here the steps back stop where the steps on do. Loose parts can still differ:
//! three halves of flags in a row, or a joiner between an emoji and a flag. No
//! window.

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

/// What comes after a whole flag is not part of it, so no step stops between
/// the flag's two halves, and Backspace never leaves one of them.
#[test]
fn what_follows_a_flag_is_not_tied_to_it() {
    const WALES: &str = "🏴\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}";
    for flag in ["🇧🇪", "🇧🇪🇮🇹", WALES] {
        let n = flag.len();
        let mut flags = vec![0];
        flags.extend((flag.len() == 16).then_some(8));
        flags.push(n);
        for (after, stop) in [
            ("\u{200d}", vec![3]),
            ("\u{fe0f}", vec![3]),
            ("\u{1f3fd}", vec![4]),
            ("\u{20e3}", vec![3]),
            ("\u{fe0f}\u{200d}", vec![6]),
            ("\u{200d}\u{fe0f}", vec![6]),
            ("\u{200d} b", vec![3, 4, 5]),
            ("\u{200d}b", vec![3, 4]),
            ("\u{200d}👩", vec![3, 7]),
            ("\u{fe0f}\u{200d}b", vec![7]),
            ("b", vec![1]),
        ] {
            let text = format!("{flag}{after}");
            let mut want = flags.clone();
            want.extend(stop.iter().map(|at| n + at));
            assert_eq!(stops(&text), (want.clone(), want), "{text:?}");
        }
    }
}

/// The steps back never read before the start of the text: here the memory
/// before it cannot be read, so doing it ends the test with a signal.
#[cfg(unix)]
#[test]
fn the_steps_back_read_nothing_before_the_text() {
    // SAFETY: two new pages, the first one closed; the texts are shorter than
    // the second, which is zero after them.
    unsafe {
        let page = libc::sysconf(libc::_SC_PAGESIZE) as usize;
        let map = libc::mmap(
            std::ptr::null_mut(),
            2 * page,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANON,
            -1,
            0,
        );
        assert_ne!(map, libc::MAP_FAILED);
        assert_eq!(libc::mprotect(map, page, libc::PROT_NONE), 0);
        let begin = map.cast::<c_char>().add(page);
        for text in [
            "a",
            "🇧",
            "🇧🇪",
            "🇧\u{200d}",
            "🇧🇪\u{200d}",
            "\u{e007f}",
            "\u{e0067}\u{e007f}",
            "\u{e007f}\u{200d}",
            "\u{200d}",
            "\u{200d}a",
            "\u{fe0f}",
            "\u{1f3fd}",
            "\u{20e3}",
        ] {
            begin.write_bytes(0, 64);
            begin.copy_from(text.as_ptr().cast(), text.len());
            for (at, _) in text.char_indices().chain([(text.len(), ' ')]).skip(1) {
                let previous = fl_utf8_previous_composed_char(begin.add(at), begin);
                assert!(previous >= begin && previous < begin.add(at), "{text:?}");
            }
        }
        assert_eq!(libc::munmap(map, 2 * page), 0);
    }
}
