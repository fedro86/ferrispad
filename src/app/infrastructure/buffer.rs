use fltk::prelude::*;
use fltk::text::{TextBuffer, TextEditor};

use crate::app::services::file_size::{format_size, max_editable_bytes};

/// Read text from an FLTK TextBuffer without leaking the C-allocated copy.
///
/// # Why This Exists
///
/// fltk-rs's `TextBuffer::text()` calls FLTK's `Fl_Text_Buffer_text()` which
/// returns a `malloc()`'d C string. The Rust wrapper copies this to a String
/// but never frees the original C pointer, causing a memory leak of the full
/// buffer size on every call.
///
/// This helper calls the FFI directly and properly frees the C allocation.
///
/// See `docs/temp/memory-optimization.md` for details on the leak discovery.
pub fn buffer_text_no_leak(buf: &fltk::text::TextBuffer) -> String {
    unsafe extern "C" {
        fn Fl_Text_Buffer_text(buf: *mut std::ffi::c_void) -> *mut std::ffi::c_char;
    }

    // SAFETY: We call FLTK's C API directly to get the text pointer, copy it
    // to a Rust String, then free the C pointer. The sequence is:
    //   1. buf.as_ptr() returns the internal FLTK buffer pointer (valid while buf exists)
    //   2. Fl_Text_Buffer_text returns a malloc'd, null-terminated C string (or null if empty)
    //   3. CStr::from_ptr reads until null terminator (safe for valid C string)
    //   4. to_string_lossy handles any invalid UTF-8 gracefully
    //   5. free() releases the malloc'd memory (matches FLTK's allocation)
    //
    // Preconditions:
    //   - buf must be a valid TextBuffer (guaranteed by fltk-rs type system)
    //   - FLTK must be initialized (guaranteed by App existing before any buffers)
    unsafe {
        let inner = buf.as_ptr() as *mut std::ffi::c_void;
        let ptr = Fl_Text_Buffer_text(inner);
        ffi_string_no_leak(ptr)
    }
}

/// Read the raw bytes of `[start, end)` from an FLTK TextBuffer without
/// leaking the C-allocated copy (fltk-rs's `text_range` never frees it, the
/// same leak as `text()`). Raw bytes, not a lossy `String`: a range that
/// cuts a UTF-8 character must not shift later offsets. The range is clamped
/// to the buffer. An embedded NUL truncates the C string, so callers that
/// rely on offsets must check the returned length.
pub fn text_range_bytes_no_leak(buf: &fltk::text::TextBuffer, start: i32, end: i32) -> Vec<u8> {
    unsafe extern "C" {
        fn Fl_Text_Buffer_text_range(
            buf: *const std::ffi::c_void,
            start: std::ffi::c_int,
            end: std::ffi::c_int,
        ) -> *mut std::ffi::c_char;
        fn free(ptr: *mut std::ffi::c_void);
    }
    let len = buf.length();
    let end = end.clamp(0, len);
    let start = start.clamp(0, end);
    // SAFETY: same contract as `buffer_text_no_leak`: FLTK returns a
    // malloc'd, null-terminated copy of the (clamped) range, copied out here
    // and then released with free().
    unsafe {
        let ptr = Fl_Text_Buffer_text_range(buf.as_ptr() as *const std::ffi::c_void, start, end);
        if ptr.is_null() {
            return Vec::new();
        }
        let bytes = std::ffi::CStr::from_ptr(ptr).to_bytes().to_vec();
        free(ptr as *mut std::ffi::c_void);
        bytes
    }
}

/// `text_range_bytes_no_leak` as a `String` (lossy), for ASCII-only buffers
/// such as the style buffer.
pub fn text_range_no_leak(buf: &fltk::text::TextBuffer, start: i32, end: i32) -> String {
    String::from_utf8_lossy(&text_range_bytes_no_leak(buf, start, end)).into_owned()
}

/// Read the selected text from an FLTK TextBuffer without leaking the C-allocated copy.
/// Same leak pattern as `text()` — see `buffer_text_no_leak` for details.
pub fn selection_text_no_leak(buf: &fltk::text::TextBuffer) -> String {
    unsafe extern "C" {
        fn Fl_Text_Buffer_selection_text(buf: *mut std::ffi::c_void) -> *mut std::ffi::c_char;
    }

    unsafe {
        let inner = buf.as_ptr() as *mut std::ffi::c_void;
        let ptr = Fl_Text_Buffer_selection_text(inner);
        ffi_string_no_leak(ptr)
    }
}

/// The largest changes of the whole text, in bytes (T0249).
#[derive(Clone, Copy, Debug)]
pub struct ChangeLimits {
    /// The new text.
    pub text: usize,
    /// What one change keeps for Undo, on each side: what it takes out and
    /// what it puts in.
    pub undo: usize,
}

impl Default for ChangeLimits {
    fn default() -> Self {
        Self {
            // FLTK's buffer crashes at 2 GiB.
            text: usize::try_from(max_editable_bytes(u64::MAX)).unwrap_or(usize::MAX),
            undo: 100 * 1024 * 1024,
        }
    }
}

/// What became of a change of the whole text.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// It is one undo step.
    CanUndo,
    /// It is over [`ChangeLimits::undo`]: nothing can be undone any more.
    CannotUndo,
    /// The new text is over [`ChangeLimits::text`]: nothing was changed.
    Refused,
}

impl Change {
    /// What the user is told, if anything.
    pub fn warning(self) -> Option<String> {
        match self {
            Change::CanUndo => None,
            Change::CannotUndo => Some(
                "This change is too large to undo. Earlier edits cannot be undone any more either."
                    .to_string(),
            ),
            Change::Refused => Some(format!(
                "The new text would be larger than the {} FerrisPad edits at once. \
                 Nothing was changed.",
                format_size(max_editable_bytes(u64::MAX))
            )),
        }
    }
}

/// Where `old` and `new` differ, from the first to the last difference: the
/// range in `old`, and what `new` has there. `None` when they are the same.
fn changed_part<'a>(old: &str, new: &'a str) -> Option<(std::ops::Range<usize>, &'a str)> {
    if old == new {
        return None;
    }
    let same = |(a, b): &(u8, u8)| a == b;
    let mut start = old.bytes().zip(new.bytes()).take_while(same).count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1;
    }
    let (old_rest, new_rest) = (old[start..].bytes().rev(), new[start..].bytes().rev());
    let mut after = old_rest.zip(new_rest).take_while(same).count();
    while !old.is_char_boundary(old.len() - after) || !new.is_char_boundary(new.len() - after) {
        after -= 1;
    }
    Some((start..old.len() - after, &new[start..new.len() - after]))
}

/// The next change begins an undo step of its own, also where FLTK would join
/// it to the step before (typing on, or where something was just deleted).
fn close_undo_step(buf: &TextBuffer) {
    // SAFETY: the buffer is alive as long as `buf` is.
    unsafe { fltk_sys::text::Fl_Text_Buffer_close_undo_action(buf.as_ptr()) }
}

/// Makes `new` the whole text of `buf`, which is `old` now, with the cursor
/// of `ed` at `cursor`, in view (T0249). With no `cursor` it
/// stays on its character, or as far into the changed part. `buf.set_text` would
/// empty the undo list. This is one undo step, whatever was typed before it or
/// is typed after it.
pub fn change_text(
    buf: &mut TextBuffer,
    ed: &mut TextEditor,
    old: String,
    new: &str,
    cursor: Option<usize>,
    limits: ChangeLimits,
) -> Change {
    let Some((range, by)) = changed_part(&old, new) else {
        return Change::CanUndo;
    };
    if new.len() > limits.text {
        return Change::Refused;
    }
    let cursor = cursor.unwrap_or_else(|| {
        let at = ed.insert_position() as usize;
        if at >= range.end {
            at - range.len() + by.len()
        } else {
            new.floor_char_boundary(at.min(range.start + by.len()))
        }
    });
    drop(old);
    let can_undo = range.len().max(by.len()) <= limits.undo;
    if can_undo {
        close_undo_step(buf);
        // As `set_text` does: a selection could end inside a character of `new`.
        buf.unselect();
        buf.replace(range.start as i32, range.end as i32, by);
        close_undo_step(buf);
    } else {
        buf.set_text(new);
    }
    ed.set_insert_position(cursor as i32);
    ed.show_insert_position();
    if can_undo {
        Change::CanUndo
    } else {
        Change::CannotUndo
    }
}

/// Convert a C-allocated string pointer to a Rust String and free the C memory.
/// Returns an empty string if the pointer is null.
unsafe fn ffi_string_no_leak(ptr: *mut std::ffi::c_char) -> String {
    unsafe extern "C" {
        fn free(ptr: *mut std::ffi::c_void);
    }

    if ptr.is_null() {
        return String::new();
    }
    unsafe {
        let cstr = std::ffi::CStr::from_ptr(ptr);
        let result = cstr.to_string_lossy().into_owned();
        free(ptr as *mut std::ffi::c_void);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::changed_part;

    #[test]
    fn the_changed_part_is_made_of_whole_characters() {
        for (old, new, expected) in [
            ("same", "same", None),
            ("a cat b", "a dog b", Some((2..5, "dog"))),
            ("aaa", "aa", Some((2..3, ""))),
            ("aa", "aaa", Some((2..2, "a"))),
            ("", "a", Some((0..0, "a"))),
            // è and é begin with the same byte, é and ũ end with the same one.
            ("xèy", "xéy", Some((1..3, "é"))),
            ("xéy", "xũy", Some((1..3, "ũ"))),
            ("日本", "日木", Some((3..6, "木"))),
        ] {
            assert_eq!(changed_part(old, new), expected, "{old:?} {new:?}");
        }
    }
}
