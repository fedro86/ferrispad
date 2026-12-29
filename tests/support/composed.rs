//! FLTK's composed characters: a letter with its marks, an emoji sequence, all
//! that U+200D ties together. Left and Right step over each as one.

use std::ffi::{CString, c_char};
use std::ops::Range;

unsafe extern "C" {
    fn fl_utf8_next_composed_char(from: *const c_char, end: *const c_char) -> *const c_char;
}

/// Where the cursor can stand in `range` of `line`: before each composed
/// character.
pub fn stops(line: &str, range: Range<usize>) -> Vec<usize> {
    let mut stops = Vec::new();
    let text = CString::new(line).unwrap(); // the function looks at the end
    let bytes = text.as_bytes_with_nul();
    let mut at = range.start;
    while at < range.end {
        stops.push(at);
        let (from, end) = (bytes[at..].as_ptr(), bytes[range.end..].as_ptr());
        // SAFETY: the function reads UTF-8 from its first argument to its
        // second, and at most the character there.
        let next = unsafe { fl_utf8_next_composed_char(from.cast(), end.cast()) };
        at += (next as usize - from as usize).max(1);
    }
    stops
}
