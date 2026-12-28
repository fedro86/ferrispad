//! Large file warning and error dialogs.
//!
//! Provides user-facing dialogs for files that may be too large to load safely.
//! Also provides progress dialog for loading large files.

use super::DialogTheme;
use super::{escape_symbols, label_width};
use crate::app::domain::document::exceeds;
use crate::app::services::encoding::TextEncoding;
use crate::app::services::text_ops::{DiskFormat, DiskStream, shorten_middle_to_fit};
use fltk::{
    app,
    enums::{Align, FrameType},
    frame::Frame,
    group::Flex,
    prelude::*,
    text::TextBuffer,
    window::Window,
};
use std::cell::RefCell;
use std::io::{self, Read};
use std::path::Path;
use std::rc::Rc;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

use crate::app::services::file_size::format_size;

/// The "Large File Warning" message for `filename` of `size` bytes, as
/// written: the themed popup makes its label show it literally (a seam for
/// the tests).
pub fn large_file_warning_message(filename: &str, size: u64) -> String {
    format!(
        "\"{}\" is {} which may take a while to load \
        and use significant memory.\n\n\
        Do you want to continue?",
        filename,
        format_size(size)
    )
}

/// Show warning for large file, return true if user wants to proceed
pub fn show_large_file_warning(path: &Path, size: u64, theme_bg: (u8, u8, u8)) -> bool {
    let filename = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let msg = large_file_warning_message(filename, size);

    // b0 = "Open" (rightmost), b1 = "Cancel" (the Enter default, as before)
    super::show_themed_choice(theme_bg, "Large File Warning", &msg, "Open", "Cancel", "") == Some(0)
}

/// Result of the "file too large" dialog
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TooLargeAction {
    /// User cancelled - don't open the file
    Cancel,
    /// Open the last N lines of the file
    OpenTail,
    /// Open in read-only viewer mode
    ViewReadOnly,
    /// Open a specific line range (start_line, end_line)
    OpenChunk(usize, usize),
    /// Open Lines, but a field does not hold a line number (T0215)
    NotLineNumbers,
}

/// What Open Lines does with the text of its two fields.
fn lines_asked(first: &str, last: &str) -> TooLargeAction {
    match (line_number(first), line_number(last)) {
        (Some(first), Some(last)) => TooLargeAction::OpenChunk(first, last),
        _ => TooLargeAction::NotLineNumbers,
    }
}

/// The number in `text`: digits, with or without a comma between groups of
/// three, `200000` or `200,000`.
fn line_number(text: &str) -> Option<usize> {
    let text = text.trim();
    let grouped = text
        .split(',')
        .enumerate()
        .all(|(i, group)| group.len() == 3 || (i == 0 && matches!(group.len(), 1 | 2)));
    if text.contains(',') && !grouped {
        return None;
    }
    let digits = text.replace(',', "");
    // `parse` alone takes a sign, "+1".
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The "File Too Large" dialog's window and widgets, built but not shown (a
/// seam for the layout tests).
pub struct FileTooLargeUi {
    pub dialog: Window,
    pub view_btn: fltk::button::Button,
    pub tail_btn: fltk::button::Button,
    pub lines_btn: fltk::button::Button,
    pub start_input: fltk::input::Input,
    pub end_input: fltk::input::Input,
    pub cancel_btn: fltk::button::Button,
}

/// `filename` shortened in the middle with "…" until `line(name)` fits
/// `width` px as a label of `size` pt, measured as the layout check does:
/// 2 pt larger and with a margin on each side (`label_width`). `line`
/// returns the line as it is drawn, before '@' is doubled for the label
/// (T0165): `label_width` measures without symbols, so that is the width
/// FLTK draws for the escaped label, where "@@" is one '@'. Measuring the
/// escaped text would count each '@' twice and cut the name for nothing.
/// A file name can be 255 characters long, and with no space FLTK cannot
/// wrap it, so it ran past both large-file dialogs. A character limit
/// cannot bound the width: capitals and CJK characters are much wider than
/// lowercase Latin letters (T0164).
fn fit_name(filename: &str, width: i32, size: i32, line: impl Fn(&str) -> String) -> String {
    shorten_middle_to_fit(filename, |name| label_width(&line(name), size) <= width)
}

/// Build the "File Too Large" dialog for `filename` of `size` bytes, over the
/// `max_editable_mb` limit.
pub fn build_file_too_large_dialog(
    theme: &DialogTheme,
    filename: &str,
    size: u64,
    max_editable_mb: u32,
) -> FileTooLargeUi {
    // Built top-level even if another group is current (T0058).
    let top_level = super::TopLevelScope::new();
    let mut dialog = Window::new(100, 100, 450, 298, "File Too Large");
    dialog.set_color(theme.bg);

    let mut main_flex = Flex::new(15, 15, 420, 268, None);
    main_flex.set_type(fltk::group::FlexType::Column);
    main_flex.set_spacing(10);

    // Message, with a long name shortened so the quoted name fits a line of
    // its own; the rest of the sentence wraps after it (T0164).
    // The name is the user's own text: '@' is doubled when the label is
    // set, so FLTK draws it as written, not as a symbol (T0165).
    let mut msg_frame = Frame::default();
    let name = fit_name(filename, main_flex.w(), msg_frame.label_size(), |n| {
        format!("\"{n}\"")
    });
    let msg = format!(
        "\"{name}\" is {} which exceeds the maximum\n\
        editable file size ({} MB).\n\n\
        Choose an option:",
        format_size(size),
        max_editable_mb
    );
    msg_frame.set_label(&escape_symbols(&msg));
    msg_frame.set_align(Align::Left | Align::Inside | Align::Wrap);
    msg_frame.set_label_color(theme.text);
    msg_frame.set_frame(FrameType::FlatBox);
    msg_frame.set_color(theme.bg);
    // Room for five lines with a 2 pt larger font, in Noto Sans (the
    // tallest lines) and DejaVu Sans (the widest, on CI). Any name longer
    // than a few characters wraps the first sentence onto two lines
    // (T0162, T0164).
    main_flex.fixed(&msg_frame, 104);

    // View Read-Only button
    let view_btn = theme
        .button()
        .with_label("View Read-Only (browse entire file, no editing)");
    main_flex.fixed(&view_btn, 30);

    // Open Tail button
    let tail_btn = theme
        .button()
        .with_label("Open Tail (last 10,000 lines, editable)");
    main_flex.fixed(&tail_btn, 30);

    // Open Lines row
    let mut lines_row = Flex::default();
    lines_row.set_type(fltk::group::FlexType::Row);
    lines_row.set_spacing(5);

    let lines_btn = theme.button().with_label("Open Lines:");
    // Measured from the label (T0110), never below the old 100px; the row's
    // spacer gives up the difference. Buttons use FLTK's default label size.
    let lines_btn_w = super::label_width("Open Lines:", app::font_size()).max(100);
    lines_row.fixed(&lines_btn, lines_btn_w);

    let mut start_input = theme.input();
    start_input.set_value("1");
    start_input.set_tooltip("Start line");
    lines_row.fixed(&start_input, 80);

    let mut dash_label = Frame::default().with_label("-");
    dash_label.set_label_color(theme.text);
    lines_row.fixed(&dash_label, 20);

    let mut end_input = theme.input();
    end_input.set_value("10000");
    end_input.set_tooltip("End line");
    lines_row.fixed(&end_input, 80);

    Frame::default(); // Spacer

    lines_row.end();
    main_flex.fixed(&lines_row, 30);

    Frame::default(); // Spacer

    // Cancel button — visually distinct (secondary)
    let cancel_btn = theme.secondary_button().with_label("Cancel");
    main_flex.fixed(&cancel_btn, 30);

    main_flex.end();
    dialog.end();
    drop(top_level);
    FileTooLargeUi {
        dialog,
        view_btn,
        tail_btn,
        lines_btn,
        start_input,
        end_input,
        cancel_btn,
    }
}

/// Show dialog for file that exceeds the configured max editable size, offering view and tail options
pub fn show_file_too_large_dialog(
    path: &Path,
    size: u64,
    theme_bg: (u8, u8, u8),
    max_editable_mb: u32,
) -> TooLargeAction {
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();

    let theme = DialogTheme::from_theme_bg(theme_bg);

    // Use Rc<RefCell> to store the result from button callbacks
    let result = Rc::new(RefCell::new(TooLargeAction::Cancel));

    let FileTooLargeUi {
        mut dialog,
        mut view_btn,
        mut tail_btn,
        mut lines_btn,
        start_input,
        end_input,
        mut cancel_btn,
    } = build_file_too_large_dialog(&theme, &filename, size, max_editable_mb);
    dialog.make_modal(true);
    dialog.show();
    theme.apply_titlebar(&dialog);

    // Set up callbacks
    let result_view = Rc::clone(&result);
    let mut dialog_view = dialog.clone();
    view_btn.set_callback(move |_| {
        *result_view.borrow_mut() = TooLargeAction::ViewReadOnly;
        dialog_view.hide();
    });

    let result_tail = Rc::clone(&result);
    let mut dialog_tail = dialog.clone();
    tail_btn.set_callback(move |_| {
        *result_tail.borrow_mut() = TooLargeAction::OpenTail;
        dialog_tail.hide();
    });

    let result_lines = Rc::clone(&result);
    let mut dialog_lines = dialog.clone();
    let start_input_clone = start_input.clone();
    let end_input_clone = end_input.clone();
    lines_btn.set_callback(move |_| {
        *result_lines.borrow_mut() =
            lines_asked(&start_input_clone.value(), &end_input_clone.value());
        dialog_lines.hide();
    });

    let mut dialog_cancel = dialog.clone();
    cancel_btn.set_callback(move |_| {
        dialog_cancel.hide();
    });

    // Run dialog event loop (shared modal loop with quit handling, T0017)
    super::run_dialog(&dialog);

    // Return the result
    Rc::try_unwrap(result)
        .unwrap_or_else(|rc| RefCell::new(rc.borrow().clone()))
        .into_inner()
}

/// Result of streaming load directly to TextBuffer
pub enum StreamLoadResult {
    /// File loaded successfully into TextBuffer. `format`: how the file
    /// sat on disk: whether it started with a byte order mark, which the
    /// buffer does not hold (T0206), and how the buffer shows its NUL bytes
    /// (T0205, always U+00A4 here).
    Success {
        buffer: TextBuffer,
        format: DiskFormat,
    },
    /// User cancelled the loading
    Cancelled,
    /// The file, read in this encoding, is more text than FerrisPad edits
    /// at once (review of #455): a UTF-16 file's text can be half as large
    /// again as the file, a byte shown as U+FFFD is three. The load stopped
    /// there.
    TooLarge(TextEncoding),
    /// Error reading file
    Error(io::Error),
}

/// Message sent from reader thread to main thread
enum ChunkMessage {
    /// The next bytes of the file, as read: the main thread's
    /// [`DiskStream`] decodes them (T0207).
    Chunk(Vec<u8>),
    /// Reading completed successfully
    Done,
    /// Error occurred
    Error(io::Error),
}

/// What one message from the reader thread did to the load.
enum Step {
    /// A block of this many bytes was read and its text appended.
    Read(usize),
    /// The whole file is in: how it sat on disk.
    Done(DiskFormat),
    /// Reading failed.
    Failed(io::Error),
    /// The text is now more than the limit: nothing more was appended.
    TooLarge(TextEncoding),
}

/// Takes one message from the reader thread: decodes a block through the
/// stream and hands its text to `append`, or ends the load. The text of a
/// character cut off by a block waits in `disk`; it is appended only with
/// the block that completes it, or as U+FFFD at the end of the file. A load
/// that fails or is cancelled appends nothing more (T0207). `held` is the
/// length of the text appended so far: a block that would take it past
/// `max_bytes` is not appended, and ends the load (review of #455).
fn take_message(
    msg: ChunkMessage,
    disk: &mut DiskStream,
    held: &mut usize,
    max_bytes: u64,
    mut append: impl FnMut(&str),
) -> Step {
    let mut add = |text: String| {
        let total = held.saturating_add(text.len());
        if exceeds(total, max_bytes) {
            return false;
        }
        *held = total;
        if !text.is_empty() {
            append(&text);
        }
        true
    };
    match msg {
        ChunkMessage::Chunk(bytes) => {
            // FLTK would end the text at a NUL byte (T0205); the byte order
            // mark stays out of the buffer (T0206).
            if !add(disk.push(&bytes)) {
                return Step::TooLarge(disk.finish().encoding);
            }
            Step::Read(bytes.len())
        }
        ChunkMessage::Done => {
            if !add(disk.flush()) {
                return Step::TooLarge(disk.finish().encoding);
            }
            Step::Done(disk.finish())
        }
        ChunkMessage::Error(e) => Step::Failed(e),
    }
}

/// The "Loading File" progress window for `filename` of `size` bytes, built
/// but not shown (so the layout tests can measure it).
pub struct LoadingUi {
    pub dialog: Window,
    pub progress: fltk::misc::Progress,
    pub size_label: Frame,
    pub cancel_btn: fltk::button::Button,
}

/// Build the "Loading File" progress window (see [`LoadingUi`]).
pub fn build_loading_dialog(theme: &DialogTheme, filename: &str, size: u64) -> LoadingUi {
    // Create progress dialog
    // Built top-level even if another group is current (T0058).
    let top_level = super::TopLevelScope::new();
    let mut dialog = Window::new(100, 100, 400, 155, "Loading File");
    dialog.make_modal(true);
    dialog.set_color(theme.bg);

    let mut flex = Flex::new(10, 10, 380, 135, None);
    flex.set_type(fltk::group::FlexType::Column);
    flex.set_spacing(10);

    // One line, with a long name shortened so it fits the width (T0164),
    // and '@' doubled so the name shows as written (T0165).
    let mut status = Frame::default();
    status.set_label_size(14);
    let loading = |name: &str| format!("Loading \"{name}\"...");
    status.set_label(&escape_symbols(&loading(&fit_name(
        filename,
        flex.w(),
        14,
        loading,
    ))));
    status.set_label_color(theme.text);
    flex.fixed(&status, 25);

    let mut progress = theme.progress();
    progress.set_minimum(0.0);
    progress.set_maximum(size as f64);
    progress.set_value(0.0);
    flex.fixed(&progress, 25);

    let size_text = format!("0 / {}", format_size(size));
    let mut size_label = Frame::default().with_label(&size_text);
    size_label.set_label_size(11);
    size_label.set_label_color(theme.text_dim);
    flex.fixed(&size_label, 20);

    // Cancel button, right-aligned (T0039). It only hides the dialog, exactly
    // like FLTK's default window callback does for the title-bar X (and
    // Escape), so all three leave `load_to_buffer_with_progress`'s loop by the
    // same path and end in `cancel_stream`.
    let mut button_row = Flex::default();
    button_row.set_type(fltk::group::FlexType::Row);
    Frame::default(); // Spacer
    let cancel_btn = theme.secondary_button().with_label("Cancel");
    button_row.fixed(&cancel_btn, 90);
    button_row.end();
    flex.fixed(&button_row, 28);

    flex.end();
    dialog.end();
    drop(top_level);
    LoadingUi {
        dialog,
        progress,
        size_label,
        cancel_btn,
    }
}

/// Load a large file with progress, streaming directly to TextBuffer.
///
/// This is a memory-optimized version that avoids keeping the full file
/// content in memory twice. Chunks are read in a background thread and
/// appended directly to the TextBuffer on the main thread.
///
/// Memory usage: ~1x file size (TextBuffer) + 1MB chunk buffer
/// vs. old method: ~2x file size (String + TextBuffer copy)
///
/// The dialog is themed like every other popup (T0053), but it keeps its own
/// event loop instead of `run_dialog`, because it must drain the reader
/// thread's chunks between FLTK events.
pub fn load_to_buffer_with_progress(
    path: &Path,
    size: u64,
    max_bytes: u64,
    theme_bg: (u8, u8, u8),
) -> StreamLoadResult {
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();

    let theme = DialogTheme::from_theme_bg(theme_bg);
    let LoadingUi {
        mut dialog,
        progress,
        size_label,
        mut cancel_btn,
    } = build_loading_dialog(&theme, &filename, size);
    dialog.show();
    theme.apply_titlebar(&dialog);

    let mut dialog_cancel = dialog.clone();
    cancel_btn.set_callback(move |_| dialog_cancel.hide());

    app::flush();
    app::awake();

    // Create TextBuffer to receive content
    let buffer = TextBuffer::default();

    // Cancellation flag
    let cancelled = Arc::new(AtomicBool::new(false));

    // Channel for receiving chunks from reader thread
    let (tx, rx) = mpsc::channel::<ChunkMessage>();

    let path_owned = path.to_path_buf();
    let cancelled_thread = Arc::clone(&cancelled);

    // Spawn reader thread that sends chunks
    std::thread::spawn(move || {
        read_file_in_chunks(&path_owned, &cancelled_thread, tx);
    });

    let mut progress_bar = progress.clone();
    let mut size_frame = size_label.clone();
    let total_size = size;
    let mut bytes_loaded: u64 = 0;
    let mut buf = buffer.clone();
    let mut disk = DiskStream::default();
    let mut held = 0;

    // Event loop - process chunks and FLTK events
    while dialog.shown() {
        app::wait_for(0.01).ok(); // 10ms timeout for responsiveness

        // Process all available chunks (don't block)
        loop {
            match rx.try_recv() {
                Ok(msg) => match take_message(msg, &mut disk, &mut held, max_bytes, |text| {
                    buf.append(text)
                }) {
                    Step::Read(n) => {
                        bytes_loaded += n as u64;
                        // Update progress UI
                        progress_bar.set_value(bytes_loaded as f64);
                        size_frame.set_label(&format!(
                            "{} / {}",
                            format_size(bytes_loaded),
                            format_size(total_size)
                        ));
                    }
                    Step::Done(format) => {
                        dialog.hide();
                        return StreamLoadResult::Success { buffer, format };
                    }
                    Step::Failed(e) => {
                        dialog.hide();
                        return StreamLoadResult::Error(e);
                    }
                    Step::TooLarge(encoding) => {
                        // The reader thread stops at its next block.
                        cancelled.store(true, Ordering::Relaxed);
                        dialog.hide();
                        return StreamLoadResult::TooLarge(encoding);
                    }
                },
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    dialog.hide();
                    return StreamLoadResult::Error(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        "Reader thread disconnected",
                    ));
                }
            }
        }
    }

    // Dialog was closed (Cancel button, title-bar X or Escape)
    cancel_stream(&cancelled)
}

/// Cancel a streaming load: tell the reader thread to stop and report the load
/// as cancelled. The single exit for every way the user closes the progress
/// dialog (T0039).
fn cancel_stream(cancelled: &AtomicBool) -> StreamLoadResult {
    cancelled.store(true, Ordering::Relaxed);
    StreamLoadResult::Cancelled
}

/// Read file in chunks and send each chunk to the channel.
/// This runs in a background thread.
fn read_file_in_chunks(path: &Path, cancelled: &AtomicBool, tx: mpsc::Sender<ChunkMessage>) {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) => {
            let _ = tx.send(ChunkMessage::Error(e));
            return;
        }
    };

    let mut reader = std::io::BufReader::with_capacity(1024 * 1024, file);
    let mut buffer = vec![0u8; 1024 * 1024]; // 1MB chunks

    loop {
        if cancelled.load(Ordering::Relaxed) {
            let _ = tx.send(ChunkMessage::Error(io::Error::new(
                io::ErrorKind::Interrupted,
                "Cancelled",
            )));
            return;
        }

        let n = match reader.read(&mut buffer) {
            Ok(n) => n,
            Err(e) => {
                let _ = tx.send(ChunkMessage::Error(e));
                return;
            }
        };

        if n == 0 {
            let _ = tx.send(ChunkMessage::Done);
            return;
        }

        // The bytes as read: a block may end inside a character, which
        // only the main thread's stream can join with the next block (T0207).
        if tx.send(ChunkMessage::Chunk(buffer[..n].to_vec())).is_err() {
            // Receiver dropped, likely cancelled
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T0215 (review of #476), red first: Open Lines takes a number as the
    /// messages write it, with commas between groups of three digits, and
    /// anything else is refused, an emptied field too. (It opened lines
    /// 1-10000 instead, without a word.)
    #[test]
    fn open_lines_takes_line_numbers_only() {
        let lines = TooLargeAction::OpenChunk;
        let refused = TooLargeAction::NotLineNumbers;
        let mut wrong = Vec::new();
        for (first, last, asked) in [
            ("1", "10000", lines(1, 10_000)),
            (" 2 ", "3", lines(2, 3)),
            ("199,990", "200,000", lines(199_990, 200_000)),
            ("1", "1,234,567", lines(1, 1_234_567)),
            ("", "10000", refused.clone()),
            ("1", " ", refused.clone()),
            ("1", "ten", refused.clone()),
            ("199.990", "200000", refused.clone()),
            ("1", "200 000", refused.clone()),
            ("+1", "2", refused.clone()),
            ("-1", "2", refused.clone()),
            ("1,5", "20", refused.clone()),
            ("1", "1000,000", refused.clone()),
            ("1", ",200", refused.clone()),
            ("1", "200,", refused.clone()),
            ("1", "99999999999999999999", refused.clone()),
        ] {
            let got = lines_asked(first, last);
            if got != asked {
                wrong.push(format!("{first:?} {last:?}: {got:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    // T0039: closing the progress dialog (Cancel / X / Escape) ends in
    // `cancel_stream`, which must flag the reader thread and report Cancelled.
    #[test]
    fn cancel_stream_flags_reader_and_reports_cancelled() {
        let cancelled = AtomicBool::new(false);
        let result = cancel_stream(&cancelled);
        assert!(
            cancelled.load(Ordering::Relaxed),
            "reader must be told to stop"
        );
        assert!(matches!(result, StreamLoadResult::Cancelled));
    }

    // T0039: once `cancelled` is set the reader thread must stop before
    // reading anything more, not stream the rest of the file.
    #[test]
    fn reader_stops_without_reading_when_cancelled() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("big.txt");
        std::fs::write(&path, vec![b'x'; 3 * 1024 * 1024]).expect("write");

        let cancelled = AtomicBool::new(true);
        let (tx, rx) = mpsc::channel();
        read_file_in_chunks(&path, &cancelled, tx);

        let messages: Vec<ChunkMessage> = rx.iter().collect();
        assert_eq!(messages.len(), 1, "expected only the cancellation message");
        assert!(
            matches!(&messages[0], ChunkMessage::Error(e) if e.kind() == io::ErrorKind::Interrupted),
            "expected an Interrupted error"
        );
    }

    // T0207: a load that ends while a character waits for its next block
    // (the user cancels, or reading fails) appends nothing more and does
    // not panic; Done turns the waiting bytes into one U+FFFD.
    #[test]
    fn a_load_that_stops_with_a_cut_character_appends_nothing_more() {
        let block = || ChunkMessage::Chunk(b"ab\xE2\x82".to_vec());

        let mut disk = DiskStream::default();
        let mut text = String::new();
        let step = take_message(block(), &mut disk, &mut 0, u64::MAX, |t| text.push_str(t));
        assert!(matches!(step, Step::Read(4)));
        assert_eq!(text, "ab", "the cut character waits");
        let cancelled = AtomicBool::new(false);
        assert!(matches!(
            cancel_stream(&cancelled),
            StreamLoadResult::Cancelled
        ));
        assert_eq!(text, "ab", "cancel: nothing more appended");

        let mut disk = DiskStream::default();
        let mut text = String::new();
        take_message(block(), &mut disk, &mut 0, u64::MAX, |t| text.push_str(t));
        let error = ChunkMessage::Error(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
        let step = take_message(error, &mut disk, &mut 0, u64::MAX, |t| text.push_str(t));
        assert!(matches!(step, Step::Failed(_)));
        assert_eq!(text, "ab", "an error: nothing more appended");

        let mut disk = DiskStream::default();
        let mut text = String::new();
        take_message(block(), &mut disk, &mut 0, u64::MAX, |t| text.push_str(t));
        let step = take_message(ChunkMessage::Done, &mut disk, &mut 0, u64::MAX, |t| {
            text.push_str(t)
        });
        assert!(matches!(step, Step::Done(_)));
        assert_eq!(text, "ab\u{FFFD}", "the end of the file");
    }

    // Pin: without cancellation the whole file arrives, in 1 MB chunks, then Done.
    #[test]
    fn reader_streams_whole_file_when_not_cancelled() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("big.txt");
        std::fs::write(&path, vec![b'x'; 3 * 1024 * 1024 + 7]).expect("write");

        let cancelled = AtomicBool::new(false);
        let (tx, rx) = mpsc::channel();
        read_file_in_chunks(&path, &cancelled, tx);

        let mut total = 0;
        let mut done = false;
        for msg in rx.iter() {
            match msg {
                ChunkMessage::Chunk(text) => total += text.len(),
                ChunkMessage::Done => done = true,
                ChunkMessage::Error(e) => panic!("unexpected error: {e}"),
            }
        }
        assert!(done);
        assert_eq!(total, 3 * 1024 * 1024 + 7);
    }
}
