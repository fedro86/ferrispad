//! Files opened from Finder on macOS (T0137).
//!
//! Finder never starts a second FerrisPad to open a document. LaunchServices
//! sends an open-document event to the running app, and at first launch too,
//! with no file in `argv`. FLTK turns each event into a call of the callback
//! registered with FLTK's `Fl_open_callback`, one path per call, on the
//! main thread. Each path takes the command line's way in
//! (`Message::DeferredOpenCliFile`, then `resolve_cli_open_target` and
//! `FileController::open_cli_path`), with the same checks (and, with tabs
//! off, the unsaved-changes prompt once T0138 lands). Nothing here drops
//! duplicates: opening a file that is already open switches to its tab
//! (`open_file`), so a file from both `argv` and an event, or opened twice,
//! never makes a second tab. The window is then shown, restored if it was
//! minimized (`Message::ShowMainWindow`, T0134).

/// How long after an open-document event its file is opened. At launch, the
/// session restore and the `argv` files are queued with delays from 0 to
/// about 0.01 s after the window is built; an event comes later, so a file
/// from Finder opens after them, in the order the events came.
pub const OPEN_DOCUMENT_DELAY: f64 = 0.01;

/// The path an open-document event names, if FerrisPad should open it: valid
/// UTF-8, absolute, and free of NUL bytes. LaunchServices sends absolute
/// paths; anything else is not a file Finder asked for and is dropped.
pub fn open_document_path(raw: &[u8]) -> Option<String> {
    let path = std::str::from_utf8(raw).ok()?;
    if path.is_empty() || path.contains('\0') || !std::path::Path::new(path).is_absolute() {
        return None;
    }
    Some(path.to_string())
}

/// Register the open-document handler. Call it right after the message
/// channel exists and before the event loop first runs: FLTK drops the files
/// of a launch event that arrives while no handler is registered.
#[cfg(target_os = "macos")]
pub fn register_open_document_handler() {
    // Registered directly, not through `fltk::app::raw_open_callback`, which
    // transmutes a Rust-ABI fn pointer into FLTK's C callback type.
    // SAFETY: `on_open_document` has exactly the C signature FLTK expects
    // (`void (*)(const char *)`), captures nothing, and does not unwind: its
    // body runs inside `catch_unwind`.
    unsafe { fltk_sys::fl::Fl_open_callback(Some(on_open_document)) };
}

/// FLTK's open-document callback, with FLTK's C signature: one path per
/// call, on the main thread. Also built for the tests, so its code compiles
/// off macOS too; there it is only called with input that never reaches
/// FLTK. No panic may cross into FLTK's C++ code, so the body runs inside
/// `catch_unwind`, and a panic is logged and the path dropped.
#[cfg(any(target_os = "macos", test))]
extern "C" fn on_open_document(raw: *const std::os::raw::c_char) {
    let handled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        open_document_event(raw);
    }));
    if handled.is_err() {
        eprintln!("[open-document] a panic while handling an open-document event");
    }
}

/// The body of [`on_open_document`].
#[cfg(any(target_os = "macos", test))]
fn open_document_event(raw: *const std::os::raw::c_char) {
    use crate::app::domain::messages::Message;
    use crate::app::infrastructure::defer::defer_send;

    if raw.is_null() {
        return;
    }
    // SAFETY: FLTK (Fl_cocoa.mm, `application:openFile:` and
    // `drain_dropped_files_list`) passes a NUL-terminated C string that it
    // owns and keeps alive for the whole call; it is only read here, and
    // copied before the call returns.
    let bytes = unsafe { std::ffi::CStr::from_ptr(raw) }.to_bytes();
    match open_document_path(bytes) {
        Some(path) => {
            let sender = fltk::app::Sender::<Message>::get();
            defer_send(
                sender,
                OPEN_DOCUMENT_DELAY,
                Message::DeferredOpenCliFile(path),
            );
            // A file opened from Finder brings a minimized window back, as
            // a launch forwarded to the running window does (T0134).
            defer_send(sender, OPEN_DOCUMENT_DELAY, Message::ShowMainWindow);
        }
        None => eprintln!("[open-document] ignored a path that is not absolute UTF-8"),
    }
}

#[cfg(test)]
mod tests {
    use super::{on_open_document, open_document_path};

    #[test]
    fn open_document_absolute_utf8_path_is_kept() {
        assert_eq!(
            open_document_path("/Users/me/notes é.txt".as_bytes()),
            Some("/Users/me/notes é.txt".to_string())
        );
    }

    #[test]
    fn open_document_relative_empty_or_non_utf8_is_dropped() {
        assert_eq!(open_document_path(b"notes.txt"), None);
        assert_eq!(open_document_path(b"./notes.txt"), None);
        assert_eq!(open_document_path(b""), None);
        assert_eq!(open_document_path(b"/Users/me/\xff.txt"), None);
        assert_eq!(open_document_path(b"/Users/me/a\0b"), None);
    }

    /// The callback returns at once on input it must not open, before any
    /// FLTK call: a null pointer, a relative path, a non-UTF-8 name. It also
    /// has the exact type `Fl_open_callback` takes, checked here off macOS.
    #[test]
    fn open_document_callback_ignores_what_it_must_not_open() {
        let _: Option<unsafe extern "C" fn(*const std::os::raw::c_char)> = Some(on_open_document);
        on_open_document(std::ptr::null());
        let relative = std::ffi::CString::new("notes.txt").expect("C string");
        on_open_document(relative.as_ptr());
        let bad = std::ffi::CString::new(b"/tmp/\xff.txt".to_vec()).expect("C string");
        on_open_document(bad.as_ptr());
    }
}
