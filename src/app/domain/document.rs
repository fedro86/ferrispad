use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;

use fltk::app::Sender;
use fltk::text::TextBuffer;

use super::messages::Message;
use super::reading_order::ReadingOrder;
use crate::app::controllers::tabs::GroupId;
use crate::app::plugins::{Diagnostic, TreeViewRequest};
use crate::app::services::current_line::CurrentLineTwin;
use crate::app::services::disk_state::DiskState;
use crate::app::services::encoding::TextEncoding;
use crate::app::services::file_size::{FilePart, PartKind, max_editable_bytes, part_in_text};
use crate::app::services::line_endings::{
    LineEnding, LineEndingCounts, LineEndingScan, LineEndingStyle,
};
use crate::app::services::syntax::checkpoint::SparseCheckpoints;
use crate::app::services::text_ops::{DiskFormat, NulBytes, extract_filename};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DocumentId(pub u64);

/// A document and how many edits its text had ([`Document::text_version`]).
pub type TextVersion = (DocumentId, u64);

/// The closure type stored behind the FFI `void* cbArg`.
type ModifyCb = dyn FnMut(i32, i32, i32, i32, *const std::ffi::c_char);

/// Module-level shim passed to FLTK as the C callback.  Because this is a
/// single, fixed function pointer, `remove_modify_callback` can find it by
/// pointer equality (unlike fltk-rs's wrapper which creates a new shim each
/// time and therefore can never match).
///
/// # Safety
///
/// This function is called by FLTK's C++ code. The `cb_arg` parameter must be
/// a valid pointer to `Box<ModifyCb>` created in `register_modify_callback()`.
/// The pointer remains valid until `cleanup()` removes the callback and frees
/// the box.
unsafe extern "C" fn modify_shim(
    pos: std::ffi::c_int,
    n_inserted: std::ffi::c_int,
    n_deleted: std::ffi::c_int,
    n_restyled: std::ffi::c_int,
    deleted_text: *const std::ffi::c_char,
    cb_arg: *mut c_void,
) {
    // SAFETY: cb_arg was created via Box::into_raw in register_modify_callback
    // and is guaranteed valid until cleanup() is called. We add a null check
    // as defensive programming against unexpected FLTK behavior.
    if cb_arg.is_null() {
        eprintln!("WARN: modify_shim called with null callback argument");
        return;
    }
    // SAFETY: After the null check above, cb_arg points to a valid Box<ModifyCb>
    // that was allocated in register_modify_callback and will remain valid until
    // cleanup() is called for this Document.
    unsafe {
        let cb: &mut Box<ModifyCb> = &mut *(cb_arg as *mut Box<ModifyCb>);
        cb(pos, n_inserted, n_deleted, n_restyled, deleted_text);
    }
}

unsafe extern "C" {
    fn Fl_Text_Buffer_add_modify_callback(
        buf: *mut c_void,
        cb: Option<
            unsafe extern "C" fn(
                std::ffi::c_int,
                std::ffi::c_int,
                std::ffi::c_int,
                std::ffi::c_int,
                *const std::ffi::c_char,
                *mut c_void,
            ),
        >,
        cb_arg: *mut c_void,
    );
    fn Fl_Text_Buffer_remove_modify_callback(
        buf: *mut c_void,
        cb: Option<
            unsafe extern "C" fn(
                std::ffi::c_int,
                std::ffi::c_int,
                std::ffi::c_int,
                std::ffi::c_int,
                *const std::ffi::c_char,
                *mut c_void,
            ),
        >,
        cb_arg: *mut c_void,
    );
}

// A `DirtyChanged` is queued and not yet handled (T0093). Every document's
// modify callback runs on the UI thread and shares it, so N clean -> dirty
// flips in one step queue one refresh, not N.
thread_local! {
    static DIRTY_REFRESH_QUEUED: Cell<bool> = const { Cell::new(false) };
}

/// The queued `DirtyChanged` was taken off the queue: later flips queue a
/// new refresh.
pub fn dirty_refresh_handled() {
    DIRTY_REFRESH_QUEUED.with(|q| q.set(false));
}

/// Called for every message the main loop takes off the queue, before
/// dispatch, through the one dequeue hook `AppState::note_dequeued`. Clearing the flag here, not in the handler, keeps the reset
/// independent of whether the handler runs; otherwise one skipped handler
/// would leave the flag set and silence every later flip.
pub fn note_dequeued(msg: &Message) {
    if matches!(msg, Message::DirtyChanged(_)) {
        dirty_refresh_handled();
    }
}

/// Queue a `DirtyChanged` unless one is already waiting.
fn queue_dirty_refresh(sender: &Sender<Message>, doc_id: DocumentId) {
    if !DIRTY_REFRESH_QUEUED.with(|q| q.replace(true)) {
        sender.send(Message::DirtyChanged(doc_id));
    }
}

/// How much of a buffer one read takes when its line endings are counted
/// (T0220): the whole text is never copied at once.
const LINE_ENDING_SCAN_CHUNK: i32 = 1 << 20;

/// Count the line endings of `[start, end)` of `buf` into `scan`, 1 MiB at a
/// time.
fn scan_line_endings(buf: &TextBuffer, start: i32, end: i32, scan: &mut LineEndingScan) {
    let mut at = start;
    while at < end {
        let to = end.min(at.saturating_add(LINE_ENDING_SCAN_CHUNK));
        scan.feed(&crate::app::infrastructure::buffer::text_range_bytes_no_leak(buf, at, to));
        at = to;
    }
}

/// The line endings of all of `buf`.
fn count_line_endings(buf: &TextBuffer) -> LineEndingCounts {
    let mut scan = LineEndingScan::default();
    scan_line_endings(buf, 0, buf.length(), &mut scan);
    scan.finish()
}

/// `counts` after FLTK replaced `deleted` bytes at `pos` of `buf` by
/// `inserted` ones, with `deleted_text` the bytes removed (T0220): only
/// the edited bytes and one byte on each side are read, so typing costs
/// nothing, whatever the size of the file. `None` when the removed bytes
/// are not given: the caller counts the buffer again.
fn line_endings_after_edit(
    counts: LineEndingCounts,
    buf: &TextBuffer,
    pos: i32,
    inserted: i32,
    deleted: i32,
    deleted_text: *const std::ffi::c_char,
) -> Option<LineEndingCounts> {
    if deleted > 0 && deleted_text.is_null() {
        return None;
    }
    let len = buf.length();
    let before_byte = |at: i32| {
        (at > 0)
            .then(|| crate::app::infrastructure::buffer::text_range_bytes_no_leak(buf, at - 1, at))
    };
    let prev = before_byte(pos).unwrap_or_default();
    let next_at = pos.saturating_add(inserted);
    let next = if next_at < len {
        crate::app::infrastructure::buffer::text_range_bytes_no_leak(buf, next_at, next_at + 1)
    } else {
        Vec::new()
    };
    let mut old = LineEndingScan::default();
    old.feed(&prev);
    if deleted > 0 {
        // SAFETY: FLTK passes the `deleted` bytes it removed, a copy it
        // frees only after every modify callback has returned.
        let removed =
            unsafe { std::slice::from_raw_parts(deleted_text.cast::<u8>(), deleted as usize) };
        old.feed(removed);
    }
    old.feed(&next);
    let mut new = LineEndingScan::default();
    new.feed(&prev);
    scan_line_endings(buf, pos, next_at, &mut new);
    new.feed(&next);
    Some(counts.replaced(old.finish(), new.finish()))
}

/// What the modify callback keeps about a document's text, so the status bar
/// never reads the buffer while idle.
#[derive(Debug, Clone, Copy)]
struct TextFacts {
    /// How many of each line ending the text holds (T0220).
    line_endings: LineEndingCounts,
    /// How many edits the text had: typing, undo, a load, a plugin's
    /// rewrite (T0223).
    edits: u64,
}

impl TextFacts {
    fn new(buf: &TextBuffer) -> Self {
        Self {
            line_endings: count_line_endings(buf),
            edits: 0,
        }
    }
}

/// Box the closure and register it via FFI.  Returns the `cbArg` pointer
/// that must be stored for later cleanup.
fn register_modify_callback(
    buffer: &TextBuffer,
    style_buffer: &TextBuffer,
    has_unsaved_changes: &Rc<Cell<bool>>,
    current_line: &Rc<Cell<CurrentLineTwin>>,
    text_facts: &Rc<Cell<TextFacts>>,
    doc_id: DocumentId,
    sender: Sender<Message>,
) -> *mut c_void {
    let changes = has_unsaved_changes.clone();
    let current_line = current_line.clone();
    let text_facts = text_facts.clone();
    let text_buf = buffer.clone();
    let mut style_buf = style_buffer.clone();

    let cb: Box<ModifyCb> = Box::new(
        move |pos: i32,
              inserted: i32,
              deleted: i32,
              _restyled: i32,
              deleted_text: *const std::ffi::c_char| {
            if inserted > 0 || deleted > 0 {
                let facts = text_facts.get();
                let counts = line_endings_after_edit(
                    facts.line_endings,
                    &text_buf,
                    pos,
                    inserted,
                    deleted,
                    deleted_text,
                )
                .unwrap_or_else(|| count_line_endings(&text_buf));
                text_facts.set(TextFacts {
                    line_endings: counts,
                    edits: facts.edits + 1,
                });
                // Report the clean -> dirty flip once, so the window title
                // and the tab bar show it (T0093); later edits don't.
                let was_clean = !changes.get();
                changes.set(true);
                // A streamed file over the highlight limit has no style
                // bytes (`new_from_buffer`, `skip_style_init`): it keeps
                // none, so a whole-text edit (a line-ending conversion,
                // T0220) never builds a full-size style buffer for it.
                let len_before = text_buf.length() - inserted + deleted;
                let unstyled = len_before > 0 && style_buf.length() == 0;
                if inserted > 0 && !unstyled {
                    let filler = "A".repeat(inserted as usize);
                    style_buf.insert(pos, &filler);
                }
                if deleted > 0 && !unstyled {
                    style_buf.remove(pos, pos + deleted);
                }
                // The style bytes moved with the text: follow the twinned
                // current line (T0081). A Cell, not a RefCell: no borrow
                // can fail inside this FLTK callback.
                let mut twin = current_line.get();
                twin.on_modify(pos, inserted, deleted);
                current_line.set(twin);
                sender.send(Message::BufferModified {
                    id: doc_id,
                    pos,
                    inserted,
                    deleted,
                    after: text_buf.length() - pos - inserted,
                });
                if was_clean {
                    queue_dirty_refresh(&sender, doc_id);
                }
            }
        },
    );

    let data = Box::into_raw(Box::new(cb)) as *mut c_void;

    // SAFETY: We register our module-level modify_shim as the callback function.
    // The `data` pointer (Box<Box<ModifyCb>>) will be passed to modify_shim on
    // every buffer modification. This pointer must remain valid until we call
    // remove_modify_callback in cleanup(). The Document struct stores this
    // pointer in modify_cb_data and cleanup() is called via Drop.
    unsafe {
        Fl_Text_Buffer_add_modify_callback(buffer.as_ptr() as *mut c_void, Some(modify_shim), data);
    }

    data
}

/// Whether `len` bytes of text are more than the `max_bytes` FerrisPad
/// edits at once, or than FLTK's buffer holds ([`FileText::exceeds`]).
pub fn exceeds(len: usize, max_bytes: u64) -> bool {
    u64::try_from(len).unwrap_or(u64::MAX) > max_bytes.min(max_editable_bytes(u64::MAX))
}

/// A file's text as the editor holds it (T0205, T0206): what was read from
/// disk, without its byte order mark and with each NUL byte shown as a
/// placeholder, and how it sat on disk. Every load of a file into a document
/// goes through [`Document::load_text`] with one of these, so no path can
/// hand FLTK a NUL that would cut the text short, or put the byte order
/// mark in the buffer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileText {
    /// The text for the buffer: no byte order mark, no NUL byte.
    pub text: String,
    /// How it sat on disk: the byte order mark and the NUL placeholder.
    pub format: DiskFormat,
}

impl FileText {
    /// Whether its text is more than the `max_bytes` FerrisPad edits at
    /// once, and never more than FLTK's buffer holds (review of #455). A
    /// file can be larger as text than on disk: read in ISO-8859-1, each
    /// byte from 0x80 is two bytes of UTF-8; a byte shown as U+FFFD, three.
    pub fn exceeds(&self, max_bytes: u64) -> bool {
        exceeds(self.text.len(), max_bytes)
    }

    /// The text read from a whole file, or from a copy of one (the
    /// session's copy of unsaved edits is written the same way).
    pub fn from_file(raw: String) -> Self {
        Self::from_range(raw, true)
    }

    /// The bytes of a whole file (T0221), in the encoding its byte order
    /// mark names, else in `otherwise`: UTF-8 for an open, the document's
    /// own for a reload, the session's for a restore. Bytes that are not
    /// valid in it are shown as U+FFFD, and the format says so, so a save
    /// asks first (T0210).
    pub fn from_bytes(bytes: Vec<u8>, otherwise: TextEncoding) -> Self {
        let encoding = TextEncoding::sniff(&bytes).unwrap_or(otherwise);
        Self::decoded_as(bytes, encoding)
    }

    /// The bytes of a whole file read in `encoding`, whatever its byte
    /// order mark says: File > Reopen with Encoding (T0221). Only a
    /// Unicode encoding has a byte order mark; in another one a leading
    /// U+FEFF is a character of the text.
    pub fn decoded_as(bytes: Vec<u8>, encoding: TextEncoding) -> Self {
        let (raw, invalid) = encoding.decode(bytes);
        let mut text = Self::from_range(raw, encoding.has_bom());
        text.format.encoding = encoding;
        text.format.invalid_bytes = invalid;
        text
    }

    /// The text read from a range of a file (a tail or a chunk);
    /// `at_file_start` when the range starts at the file's byte 0.
    pub fn from_range(raw: String, at_file_start: bool) -> Self {
        let (text, format) = DiskFormat::decode(raw, at_file_start);
        Self { text, format }
    }
}

/// Unsaved edits the session restore could not read back (T0213).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadEdits {
    /// Their temp file in the session folder.
    pub temp_file: String,
    /// The name of the tab they were made in.
    pub tab: String,
}

/// Describes how a document maps to its source file on disk.
#[derive(Debug, Clone, Default)]
pub enum PartialFileInfo {
    /// Normal file — the buffer contains the entire file.
    #[default]
    Full,
    /// A part of the file (a tail, a line range, a viewer page): the bytes
    /// it was read from, which its save writes over only while the file
    /// still holds them (T0209).
    Part(FilePart),
}

/// What a tab holds of its file: all of it, or a part (T0262). It finds the
/// tab's own text in a text of the whole file, such as the one a plugin read
/// from git.
#[derive(Debug, Clone)]
pub struct OpenText {
    path: Option<String>,
    part: PartialFileInfo,
    format: DiskFormat,
}

impl OpenText {
    /// The part's name (`tail`, `lines 2-10`); `None` for a whole file.
    pub fn part_label(&self) -> Option<String> {
        match &self.part {
            PartialFileInfo::Full => None,
            PartialFileInfo::Part(part) => Some(part.kind.label()),
        }
    }

    /// The tab's own text in `whole`, a text of the whole file: `whole`
    /// itself for a whole file; for a part, the text that makes the file
    /// `whole` when the part is saved ([`part_in_text`]), or `None` when
    /// there is none or it cannot be told.
    pub fn of(&self, whole: String) -> Option<String> {
        let PartialFileInfo::Part(part) = &self.part else {
            return Some(whole);
        };
        let path = std::path::Path::new(self.path.as_deref()?);
        let raw = part_in_text(path, part, &whole).ok()??;
        // As the tab shows it, only if a save writes the same bytes back.
        let text = FileText::from_range(raw.to_string(), part.start == 0).text;
        (self.format.encode(text.clone()).as_deref() == Some(raw)).then_some(text)
    }
}

/// What [`Document::convert_line_endings`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEndingConversion {
    /// The text was converted; the cursor's new byte offset.
    Converted { cursor: i32 },
    /// Nothing to do: every line already ends so, or there is none.
    Unchanged,
    /// A part of a file (a tail, a line range, a viewer page).
    RefusedPart,
    /// A file the user may not write.
    RefusedReadOnly,
    /// The converted text would be over `max_bytes`, the most the editor
    /// takes in a tab (an LF file near the limit grows by a byte a line
    /// as CRLF).
    RefusedTooLarge { bytes: u64, max_bytes: u64 },
    /// A text with no line break yet: nothing to convert; `to` is what its
    /// new lines get from now on.
    Chosen,
}

impl LineEndingConversion {
    /// The message that says why the conversion was refused.
    pub fn refusal(self) -> Option<&'static str> {
        match self {
            LineEndingConversion::RefusedPart => Some(
                "This tab holds only a part of the file. Its line endings \
                 cannot be converted: the save writes back only the lines \
                 it shows.\n\nOpen the whole file to convert them.",
            ),
            LineEndingConversion::RefusedReadOnly => Some(
                "This file is read-only. Its line endings cannot be \
                 converted.",
            ),
            LineEndingConversion::RefusedTooLarge { .. } => Some(
                "The text would be too large for the editor with these line \
                 endings: each line would grow by a byte.",
            ),
            LineEndingConversion::Converted { .. }
            | LineEndingConversion::Unchanged
            | LineEndingConversion::Chosen => None,
        }
    }
}

pub struct Document {
    pub id: DocumentId,
    pub buffer: TextBuffer,
    pub style_buffer: TextBuffer,
    pub file_path: Option<String>,
    pub has_unsaved_changes: Rc<Cell<bool>>,
    pub display_name: String,
    pub cursor_position: i32,
    pub checkpoints: SparseCheckpoints,
    pub syntax_name: Option<String>,
    pub group_id: Option<GroupId>,
    /// How the editor lays out its lines (T0231). A choice about the view:
    /// setting it changes neither the text nor the file.
    pub reading_order: ReadingOrder,
    /// How many times another file took this one's place, with tabs off.
    pub replaced: u32,
    /// Diagnostics from the last lint run (persisted across tab switches)
    pub diagnostics: Vec<Diagnostic>,
    /// Whether this document has been linted at least once
    pub has_been_linted: bool,
    /// Why plugins failed at the last save (T0271), apart from what a lint
    /// found: the next save replaces these only
    pub save_failures: Vec<Diagnostic>,
    /// Cached tree view (plugin_name, request) — invalidated on content change
    pub cached_tree: Option<(String, TreeViewRequest)>,
    /// Cached line count — updated on every edit, avoids O(n) scan on tab switch
    pub cached_line_count: usize,
    /// Last-known modification time of the on-disk file (None for untitled docs)
    pub disk_mtime: Option<std::time::SystemTime>,
    /// The file this text was read from or written to last (T0236): a save
    /// asks before it replaces another one. A change the user was told of
    /// without a load (a Reload that failed) moves `disk_mtime` only.
    pub disk: DiskState,
    /// The focus check could not even look at the file (its folder cannot
    /// be read), and the user was told (T0213). `disk_mtime` stays, so the
    /// check goes on when the file is back, which clears this.
    pub unreachable_told: Cell<bool>,
    /// For tail/chunk documents: byte offsets into the original file so edits
    /// can be saved back to the correct position.
    pub partial_info: PartialFileInfo,
    /// Current-line twin state (T0081), shared with the modify callback.
    pub current_line: Rc<Cell<CurrentLineTwin>>,
    /// The line endings and the number of edits of the text, kept by the
    /// modify callback: see [`Document::line_ending_style`] and
    /// [`Document::text_version`].
    text_facts: Rc<Cell<TextFacts>>,
    /// The `n` of "Untitled n" this document was created with (T0091). It
    /// only counts while the document has no path: see
    /// [`Document::untitled_number`].
    untitled_number: Option<u32>,
    /// The line ending chosen in Format → Line Endings for a text with no
    /// line break yet (T0220): its new lines get it, until the text has
    /// line endings of its own. Cleared by a load.
    chosen_line_ending: Option<LineEnding>,
    /// Unsaved edits of this file that the session restore could not read
    /// (T0213): closing the tab asks whether to discard them for good.
    pub unread_edits: Vec<UnreadEdits>,
    /// How the loaded file sat on disk (T0205, T0206): its byte order mark
    /// and NUL placeholder, which every save writes back, see
    /// [`Document::text_for_disk`].
    format: DiskFormat,
    /// Pointer to the heap-allocated closure passed to FLTK's modify callback.
    /// Must be freed in cleanup() after removing the callback.
    modify_cb_data: *mut c_void,
}

/// The document that a plugin's view was opened for (T0274). With tabs off a
/// file that is opened takes the place of the one before in the same document,
/// so the id alone does not tell them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewedDocument {
    pub id: DocumentId,
    replaced: u32,
}

impl Document {
    /// This document, for a view to remember.
    pub fn viewed(&self) -> ViewedDocument {
        ViewedDocument {
            id: self.id,
            replaced: self.replaced,
        }
    }

    /// Rewrite the whole style buffer. Every whole-buffer style write goes
    /// through here so the current-line twin is re-applied afterwards (T0081).
    pub fn set_style_text(&mut self, styles: &str) {
        self.style_buffer.set_text(styles);
        self.mark_style_stale();
    }

    /// Rewrite part of the style buffer (incremental highlight, chunks) with
    /// the same number of style bytes. Only a rewrite that touches the
    /// twinned current line makes the twin stale (T0096).
    pub fn replace_styles(&mut self, start: i32, end: i32, styles: &str) {
        self.style_buffer.replace(start, end, styles);
        let mut twin = self.current_line.get();
        twin.mark_stale_in(start, end);
        self.current_line.set(twin);
    }

    /// The style bytes were rewritten: twin chars there may be gone.
    pub fn mark_style_stale(&self) {
        let mut twin = self.current_line.get();
        twin.mark_stale();
        self.current_line.set(twin);
    }

    /// The display name of untitled document number `n`: "Untitled" for 1,
    /// "Untitled n" from 2 on.
    pub fn untitled_name(n: u32) -> String {
        if n <= 1 {
            "Untitled".to_string()
        } else {
            format!("Untitled {n}")
        }
    }

    /// The untitled number this document holds: its creation number while
    /// it has no path, `None` once it has one (saved or opened) — a saved
    /// document frees its number.
    pub fn untitled_number(&self) -> Option<u32> {
        if self.file_path.is_none() {
            self.untitled_number
        } else {
            None
        }
    }

    /// Turn this document back into untitled document number `n` (the
    /// tabs-off "New", which reuses the single document).
    pub fn set_untitled(&mut self, n: u32) {
        self.file_path = None;
        self.disk = DiskState::NoFile;
        self.untitled_number = Some(n);
        self.display_name = Self::untitled_name(n);
    }

    pub fn new_untitled(id: DocumentId, number: u32, sender: Sender<Message>) -> Self {
        let display_name = Self::untitled_name(number);

        let buffer = TextBuffer::default();
        let mut style_buffer = TextBuffer::default();
        style_buffer.can_undo(false);
        let has_unsaved_changes = Rc::new(Cell::new(false));
        let current_line = Rc::new(Cell::new(CurrentLineTwin::default()));
        let text_facts = Rc::new(Cell::new(TextFacts::new(&buffer)));

        let modify_cb_data = register_modify_callback(
            &buffer,
            &style_buffer,
            &has_unsaved_changes,
            &current_line,
            &text_facts,
            id,
            sender,
        );

        Self {
            id,
            buffer,
            style_buffer,
            file_path: None,
            has_unsaved_changes,
            display_name,
            cursor_position: 0,
            checkpoints: SparseCheckpoints::new(),
            syntax_name: None,
            group_id: None,
            reading_order: ReadingOrder::default(),
            replaced: 0,
            diagnostics: Vec::new(),
            has_been_linted: false,
            save_failures: Vec::new(),
            cached_tree: None,
            cached_line_count: 0,
            disk_mtime: None,
            disk: DiskState::NoFile,
            unreachable_told: Cell::new(false),
            partial_info: PartialFileInfo::Full,
            current_line,
            text_facts,
            untitled_number: Some(number),
            chosen_line_ending: None,
            unread_edits: Vec::new(),
            format: DiskFormat::default(),
            modify_cb_data,
        }
    }

    pub fn new_from_file(
        id: DocumentId,
        path: String,
        text: &FileText,
        sender: Sender<Message>,
    ) -> Self {
        let mut doc = Self::new_untitled(id, 0, sender);
        doc.untitled_number = None;
        doc.set_path(path);
        doc.load_text(text);
        doc
    }

    /// Which text this is: the same value means the same document with no
    /// edit in between (T0223). Reads a counter, never the buffer.
    pub fn text_version(&self) -> TextVersion {
        (self.id, self.text_facts.get().edits)
    }

    /// Keep what a lint found, for as long as the document is open.
    pub fn set_diagnostics(&mut self, diagnostics: Vec<Diagnostic>) {
        self.diagnostics = diagnostics;
        self.has_been_linted = true;
    }

    /// A save is done, and `failures` says why plugins failed at it. True
    /// when the panel has to change for it.
    pub fn set_save_failures(&mut self, failures: Vec<Diagnostic>) -> bool {
        let old = std::mem::replace(&mut self.save_failures, failures);
        !(old.is_empty() && self.save_failures.is_empty())
    }

    /// Put a file's text in this document, as it is on disk: the one load
    /// that opening, reloading and restoring a file all go through (T0205).
    /// The text, plain styles, no unsaved changes, no highlight checkpoints
    /// or lint results of the old text, a full-file document (a tail or
    /// chunk sets its range afterwards), and how the file sat on disk.
    pub fn load_text(&mut self, text: &FileText) {
        // Fires the modify callback, which marks the document dirty: cleared
        // below, once the text and its styles are in.
        self.buffer.set_text(&text.text);
        self.set_style_text(&"A".repeat(text.text.len()));
        self.has_unsaved_changes.set(false);
        self.checkpoints.clear();
        self.diagnostics.clear();
        self.has_been_linted = false;
        self.save_failures.clear();
        self.cached_tree = None;
        self.cached_line_count = text.text.lines().count();
        self.partial_info = PartialFileInfo::Full;
        self.format = text.format;
        self.chosen_line_ending = None;
    }

    /// Make the loaded text `part` of the document's file (T0209, T0211):
    /// the tab names the part, and a save writes over the part's bytes
    /// only while the file still holds them. Opening a part and restoring
    /// one from the session both go through here.
    pub fn set_part(&mut self, part: FilePart) {
        if let Some(path) = &self.file_path {
            self.display_name = part_label(path, part.kind);
        }
        self.partial_info = PartialFileInfo::Part(part);
    }

    /// What this tab holds of its file.
    pub fn open_text(&self) -> OpenText {
        OpenText {
            path: self.file_path.clone(),
            part: self.partial_info.clone(),
            format: self.format,
        }
    }

    /// What to put in this tab for `text`, a plugin's new text of the file
    /// (T0262): every text that a plugin puts in a tab goes through here. In
    /// a tab that holds a part it is the part's own text in it, or `Err` with
    /// the message that says why nothing changes: the whole file in the place
    /// of a part would damage the file at the next save.
    pub fn text_from_plugin(&self, text: String) -> Result<String, String> {
        let open = self.open_text();
        if open.part_label().is_none() {
            return Ok(text);
        }
        if text == crate::app::infrastructure::buffer::buffer_text_no_leak(&self.buffer) {
            return Ok(text);
        }
        // Short, so that the narrowest window shows it whole. The tab's name
        // says which part.
        open.of(text)
            .ok_or_else(|| "Not changed: only a part of the file is open".to_string())
    }

    /// How the loaded file's NUL bytes are shown (T0205).
    pub fn nul_bytes(&self) -> NulBytes {
        self.format.nul
    }

    /// The document's file is `disk` now: this text was read from it or
    /// written to it, or the user chose it over that file (T0236).
    pub fn set_disk(&mut self, disk: DiskState) {
        self.disk_mtime = disk.mtime();
        self.disk = disk;
    }

    /// "Keep Mine" (T0213, T0236): the user keeps this text over `asked`,
    /// the file as it was when they were asked.
    pub fn keep_mine(&mut self, asked: DiskState) {
        if asked == DiskState::NoFile {
            // Gone, or out of reach: as after a Reload that failed.
            self.change_told();
        } else {
            self.set_disk(asked);
        }
    }

    /// A write of this text stopped half way and left the file as `left`
    /// (T0236): that is no other program's change, and this text is the only
    /// whole copy, so it is unsaved, edited before or not. (With no unsaved
    /// changes, the focus check would load the cut file over it.)
    pub fn half_written(&mut self, left: DiskState) {
        self.set_disk(left);
        self.has_unsaved_changes.set(true);
    }

    /// The user was told of a change on disk that this text does not have
    /// (a Reload that failed, a save cancelled): take the file's mtime, so
    /// the change is told once. A save still asks (T0236). A deleted file,
    /// and one that cannot be looked at, keep the old mtime: the focus check
    /// skips a tab without one (T0213).
    pub fn change_told(&mut self) {
        let Some(path) = &self.file_path else {
            return;
        };
        match std::fs::metadata(path).and_then(|m| m.modified()) {
            Ok(mtime) => self.disk_mtime = Some(mtime),
            Err(e) => self
                .unreachable_told
                .set(e.kind() != std::io::ErrorKind::NotFound),
        }
    }

    /// The text was just written whole to the document's file: the file
    /// holds what the text says now, so no byte of it is shown as U+FFFD
    /// any more (T0210).
    /// Only after a successful write.
    pub fn written_whole(&mut self) {
        self.format.invalid_bytes = false;
    }

    /// The encoding and byte order mark the next saves write (File > Save
    /// with Encoding, T0221). `bom` only counts in a Unicode encoding.
    pub fn set_encoding(&mut self, encoding: TextEncoding, bom: bool) {
        self.format.encoding = encoding;
        self.format.bom = bom && encoding.has_bom();
    }

    /// How the loaded file sat on disk: its byte order mark and NUL
    /// placeholder (T0206).
    pub fn disk_format(&self) -> DiskFormat {
        self.format
    }

    /// The buffer's text as it goes to the file: the byte order mark first
    /// if the file had one (T0206), each NUL placeholder written back as a
    /// NUL byte (T0205). `None` when the file held both placeholders as
    /// well, so no placeholder is safe: such a text is never written. Every
    /// save goes through here.
    pub fn text_for_disk(&self) -> Option<String> {
        self.format
            .encode(crate::app::infrastructure::buffer::buffer_text_no_leak(
                &self.buffer,
            ))
    }

    /// The text for the session's copy of unsaved edits: as it goes to the
    /// file, so the restore reads it with the same decode as the file
    /// (T0206). A text that cannot be written keeps its NUL placeholders,
    /// with the byte order mark still in front.
    pub fn text_for_session_copy(&self) -> String {
        self.text_for_disk().unwrap_or_else(|| {
            self.format
                .with_bom(crate::app::infrastructure::buffer::buffer_text_no_leak(
                    &self.buffer,
                ))
        })
    }

    /// Replace the text with an unsaved one (a session's copy of unsaved
    /// edits, T0205, T0206): an edit, so the document shows unsaved changes,
    /// with the copy's own disk format, its byte order mark and NUL
    /// placeholder, whatever the file holds today. A file whose NUL bytes
    /// have no safe placeholder keeps that mark: its copy could not hold
    /// them.
    pub fn restore_unsaved_text(&mut self, text: &FileText) {
        self.buffer.set_text(&text.text);
        let nul = match self.format.nul {
            unsafe_mark @ NulBytes::Unsafe(_) => unsafe_mark,
            _ => text.format.nul,
        };
        // The copy's mark of bytes that are not UTF-8 (T0210) travels with
        // it, as its byte order mark does: the caller sets it from the file
        // the copy stands for (the session restore).
        self.format = DiskFormat {
            encoding: text.format.encoding,
            bom: text.format.bom,
            nul,
            invalid_bytes: text.format.invalid_bytes,
        };
    }

    /// Create a document from a pre-populated TextBuffer (memory-optimized path).
    ///
    /// This avoids copying the file content: the buffer already contains the text
    /// from streaming load. We only need to initialize the style buffer.
    ///
    /// Note: For large files (>100MB), we skip the style buffer initialization
    /// to avoid another full-size allocation.
    ///
    /// `format`: how the streaming load found the file on disk, its byte
    /// order mark and NUL placeholder (T0205, T0206).
    pub fn new_from_buffer(
        id: DocumentId,
        path: String,
        buffer: TextBuffer,
        sender: Sender<Message>,
        skip_style_init: bool,
        format: DiskFormat,
    ) -> Self {
        let display_name = extract_filename(&path);

        let mut style_buffer = TextBuffer::default();
        style_buffer.can_undo(false);
        let has_unsaved_changes = Rc::new(Cell::new(false));
        let current_line = Rc::new(Cell::new(CurrentLineTwin::default()));
        let text_facts = Rc::new(Cell::new(TextFacts::new(&buffer)));

        let modify_cb_data = register_modify_callback(
            &buffer,
            &style_buffer,
            &has_unsaved_changes,
            &current_line,
            &text_facts,
            id,
            sender,
        );

        // Initialize style buffer for syntax highlighting
        // For large files, skip this to save memory (no highlighting anyway)
        if !skip_style_init {
            let content_len = buffer.length() as usize;
            let default_style = "A".repeat(content_len);
            style_buffer.set_text(&default_style);
        }
        has_unsaved_changes.set(false);

        let cached_line_count = buffer.count_lines(0, buffer.length()) as usize;

        Self {
            id,
            buffer,
            style_buffer,
            file_path: Some(path),
            has_unsaved_changes,
            display_name,
            cursor_position: 0,
            checkpoints: SparseCheckpoints::new(),
            syntax_name: None,
            group_id: None,
            reading_order: ReadingOrder::default(),
            replaced: 0,
            diagnostics: Vec::new(),
            has_been_linted: false,
            save_failures: Vec::new(),
            cached_tree: None,
            cached_line_count,
            disk_mtime: None,
            disk: DiskState::NoFile,
            unreachable_told: Cell::new(false),
            partial_info: PartialFileInfo::Full,
            current_line,
            text_facts,
            untitled_number: None,
            chosen_line_ending: None,
            unread_edits: Vec::new(),
            format,
            modify_cb_data,
        }
    }

    /// Which line ending the text uses (T0220), from counts the modify
    /// callback keeps: reading it costs nothing.
    pub fn line_ending_style(&self) -> LineEndingStyle {
        self.text_facts.get().line_endings.style()
    }

    /// Make every line ending of the text `to` (T0220, Format → Line
    /// Endings): one edit, so one Undo brings the text back, and the
    /// document shows unsaved changes. `cursor`, a byte offset, is where
    /// the same character is afterwards, returned with `Converted`.
    ///
    /// Refused for a part of a file, whose save writes back only its own
    /// bytes and so cannot change the rest of the file's lines, and for a
    /// file the user may not write.
    /// Refused too when the converted text would be over `max_bytes`
    /// (computed from the counts, before anything is read), and, as a
    /// message only, never for a text with no line break: that one keeps
    /// `to` for its new lines ([`Document::line_ending_for_new_lines`]).
    pub fn convert_line_endings(
        &mut self,
        to: LineEnding,
        cursor: i32,
        max_bytes: u64,
    ) -> LineEndingConversion {
        if matches!(self.partial_info, PartialFileInfo::Part(_)) {
            return LineEndingConversion::RefusedPart;
        }
        if self
            .file_path
            .as_deref()
            .and_then(|p| std::fs::metadata(p).ok())
            .is_some_and(|m| m.permissions().readonly())
        {
            return LineEndingConversion::RefusedReadOnly;
        }
        if self.line_ending_style() == LineEndingStyle::None {
            self.chosen_line_ending = Some(to);
            return LineEndingConversion::Chosen;
        }
        if self.line_ending_style() == LineEndingStyle::One(to) {
            self.chosen_line_ending = Some(to);
            return LineEndingConversion::Unchanged;
        }
        let len = u64::try_from(self.buffer.length()).unwrap_or(0);
        let bytes = self.text_facts.get().line_endings.converted_len(len, to);
        // A text that grows past the editable limit is refused; one that
        // shrinks (CRLF to LF or CR) never is, even above the limit. Past
        // FLTK's own buffer limit nothing goes.
        let fltk_limit = crate::app::services::file_size::max_editable_bytes(u64::MAX);
        if bytes > fltk_limit || (bytes > len && bytes > max_bytes) {
            return LineEndingConversion::RefusedTooLarge {
                bytes,
                max_bytes: max_bytes.min(fltk_limit),
            };
        }
        // Kept for the text's new lines should it lose every line break.
        self.chosen_line_ending = Some(to);
        let text = crate::app::infrastructure::buffer::buffer_text_no_leak(&self.buffer);
        let cursor = usize::try_from(cursor).unwrap_or(0);
        let (converted, cursor) =
            crate::app::services::line_endings::convert(text.as_bytes(), to, cursor);
        drop(text);
        // Only ASCII line-ending bytes changed: still UTF-8.
        let converted = String::from_utf8(converted)
            .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
        let len = self.buffer.length();
        self.buffer.replace(0, len, &converted);
        LineEndingConversion::Converted {
            cursor: i32::try_from(cursor).unwrap_or(i32::MAX),
        }
    }

    /// What the new lines of this text end with when it has none yet:
    /// the one chosen in Format → Line Endings, else `platform`.
    pub fn line_ending_for_new_lines(&self, platform: LineEnding) -> LineEnding {
        self.chosen_line_ending.unwrap_or(platform)
    }

    pub fn is_dirty(&self) -> bool {
        self.has_unsaved_changes.get()
    }

    pub fn mark_clean(&self) {
        self.has_unsaved_changes.set(false);
    }

    /// The name Save As prefills for this document: see
    /// [`suggested_save_name`].
    pub fn suggested_save_name(&self) -> String {
        match (&self.partial_info, self.file_path.as_deref()) {
            (PartialFileInfo::Part(part), Some(path)) => part_save_name(path, part.kind),
            _ => suggested_save_name(self.file_path.as_deref(), &self.display_name),
        }
    }

    /// The document's file is at `path` now: saved there, or moved there
    /// (T0258). A part's tab keeps naming the part.
    pub fn set_path(&mut self, path: String) {
        self.display_name = match &self.partial_info {
            PartialFileInfo::Full => extract_filename(&path),
            PartialFileInfo::Part(part) => part_label(&path, part.kind),
        };
        self.file_path = Some(path);
    }

    /// Clean up FFI resources. Called automatically by Drop.
    ///
    /// This method is idempotent - safe to call multiple times.
    pub fn cleanup(&mut self) {
        // Guard: already cleaned up (Drop may call after explicit cleanup)
        if self.modify_cb_data.is_null() {
            return;
        }

        // SAFETY: We remove the modify callback from FLTK FIRST (so it stops
        // calling modify_shim with our pointer), then free the closure data.
        // Order is critical: if we freed first, FLTK could call modify_shim
        // with a dangling pointer.
        //
        // We use the same `modify_shim` function pointer that was passed to
        // add_modify_callback, so FLTK can find the entry by pointer equality.
        //
        // After this, we set modify_cb_data to null to prevent double-free.
        unsafe {
            Fl_Text_Buffer_remove_modify_callback(
                self.buffer.as_ptr() as *mut c_void,
                Some(modify_shim),
                self.modify_cb_data,
            );
            // Reconstruct the Box and let it drop to free memory
            let _ = Box::from_raw(self.modify_cb_data as *mut Box<ModifyCb>);
        }
        self.modify_cb_data = std::ptr::null_mut();

        self.buffer.set_text("");
        self.style_buffer.set_text("");
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        self.cleanup();
    }
}

/// The name File → Save As prefills (T0202): a document with a path keeps
/// its own file name (`Makefile`, `a.rs`), an untitled one gets its tab name
/// plus `.txt` (`Untitled.txt`, `Untitled 2.txt`). Only a suggestion:
/// outside Windows' Text filter, the path the dialog returns is written as
/// typed. (macOS's panel shows the `.txt` because it gets a filter, see
/// `native_save_filter` in `ui::file_dialogs`.)
pub fn suggested_save_name(file_path: Option<&str>, display_name: &str) -> String {
    let own_name = file_path.and_then(|path| {
        std::path::Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
    });
    match own_name {
        Some(name) => name.to_string(),
        None => format!("{display_name}.txt"),
    }
}

/// The name Save As suggests for a part of `path` (T0209): the file's
/// name with the part in brackets before its extension, `app (tail).log`,
/// `app (lines 2-10000).log`, never the file's own name, which would
/// replace the whole file with the part's lines.
pub fn part_save_name(path: &str, kind: PartKind) -> String {
    let path = std::path::Path::new(path);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    match path.extension() {
        Some(ext) => format!("{stem} ({}).{}", kind.label(), ext.to_string_lossy()),
        None => format!("{stem} ({})", kind.label()),
    }
}

/// A part's tab name: `app.log (tail)`, `app.log (lines 3-4)`.
pub fn part_label(path: &str, kind: PartKind) -> String {
    let filename = std::path::Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    format!("{filename} ({})", kind.label())
}

/// Checks that build documents (hence FLTK `TextBuffer`s), so they must run
/// on the process main thread: on macOS the first `Fl::lock()` opens the
/// display through AppKit, which aborts off the main thread, where libtest
/// runs unit tests. Called by the `harness = false` test binary
/// `tests/fltk_main_thread.rs` (T0089); not part of the public API.
#[doc(hidden)]
pub mod main_thread_checks {
    use super::*;

    /// How many `DirtyChanged` messages for `ids` are waiting. fltk-rs
    /// channels share one global queue: drain it and filter by this test's
    /// own ids. This check is the ONLY drainer of the channel (main.rs is the
    /// only other consumer): extend it rather than adding another drainer.
    fn dirty_flips(receiver: &fltk::app::Receiver<Message>, ids: &[DocumentId]) -> usize {
        let mut n = 0;
        while let Some(msg) = receiver.recv() {
            if matches!(msg, Message::DirtyChanged(m) if ids.contains(&m)) {
                n += 1;
            }
        }
        n
    }

    /// T0220: the line ending the document reports follows every edit,
    /// typing, deleting, undo, a load, without reading the buffer again,
    /// and a CRLF across the 1 MiB edge the buffer is read in counts once.
    pub fn line_ending_follows_every_edit() {
        use crate::app::services::line_endings::{LineEnding, LineEndingCounts};
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut doc = Document::new_untitled(DocumentId(930_220), 1, sender);
        let mut buf = doc.buffer.clone();
        let counts = |doc: &Document| doc.text_facts.get().line_endings;
        let check = |doc: &Document, what: &str| {
            let text = crate::app::infrastructure::buffer::buffer_text_no_leak(&doc.buffer);
            assert_eq!(
                counts(doc),
                LineEndingCounts::of(text.as_bytes()),
                "{what}: {text:?}"
            );
        };
        assert_eq!(doc.line_ending_style(), LineEndingStyle::None);
        buf.insert(0, "one");
        check(&doc, "one line");
        buf.insert(3, "\r\ntwo\r\n");
        check(&doc, "CRLF typed");
        assert_eq!(
            doc.line_ending_style(),
            LineEndingStyle::One(LineEnding::Crlf)
        );
        // An LF typed after a lone CR makes a CRLF of it; deleting the CR
        // of a CRLF leaves an LF.
        buf.insert(buf.length(), "three\r");
        check(&doc, "a lone CR");
        buf.insert(buf.length(), "\n");
        check(&doc, "LF after the CR");
        buf.remove(3, 4);
        check(&doc, "the CR of a CRLF deleted");
        assert_eq!(
            doc.line_ending_style(),
            LineEndingStyle::Mixed(LineEnding::Crlf)
        );
        buf.replace(0, 5, "x\ry");
        check(&doc, "a replace across a line ending");
        let _ = buf.undo();
        check(&doc, "undo");
        let mut text = "a".repeat((LINE_ENDING_SCAN_CHUNK - 1) as usize);
        text.push_str("\r\nb\r\n");
        doc.load_text(&FileText::from_file(text.clone()));
        check(&doc, "a CRLF across the 1 MiB edge");
        assert_eq!(
            counts(&doc),
            LineEndingCounts {
                crlf: 2,
                lf: 0,
                cr: 0
            }
        );
        // A document made from a filled buffer (the streaming load) counts
        // it at once.
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut filled = TextBuffer::default();
        filled.set_text(&text);
        let streamed = Document::new_from_buffer(
            DocumentId(930_221),
            "/tmp/streamed.txt".into(),
            filled,
            sender,
            true,
            DiskFormat::default(),
        );
        check(&streamed, "the streamed buffer");
    }

    /// T0220: Format → Line Endings converts the whole text in one edit:
    /// one Undo brings every byte back. The cursor stays on its character.
    /// A part of a file and a read-only file refuse it.
    pub fn line_ending_conversion_is_one_undo_step() {
        use crate::app::infrastructure::buffer::buffer_text_no_leak;
        use crate::app::services::line_endings::LineEnding;
        const CRLF: &str = "one\r\ntwo\r\n\r\nthree é\r\n";
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut doc = Document::new_untitled(DocumentId(930_222), 1, sender);
        doc.load_text(&FileText::from_file(CRLF.to_string()));
        assert!(!doc.is_dirty());
        // The cursor on the 't' of "two".
        assert_eq!(
            doc.convert_line_endings(LineEnding::Lf, 5, u64::MAX),
            LineEndingConversion::Converted { cursor: 4 }
        );
        assert_eq!(buffer_text_no_leak(&doc.buffer), "one\ntwo\n\nthree é\n");
        assert!(doc.is_dirty(), "the conversion is an unsaved change");
        assert_eq!(
            doc.line_ending_style(),
            LineEndingStyle::One(LineEnding::Lf)
        );
        assert_eq!(
            doc.convert_line_endings(LineEnding::Lf, 0, u64::MAX),
            LineEndingConversion::Unchanged
        );
        let mut buf = doc.buffer.clone();
        let _ = buf.undo();
        assert_eq!(buffer_text_no_leak(&doc.buffer), CRLF, "one undo");
        for to in [LineEnding::Cr, LineEnding::Lf, LineEnding::Crlf] {
            let _ = doc.convert_line_endings(to, 0, u64::MAX);
        }
        assert_eq!(buffer_text_no_leak(&doc.buffer), CRLF, "round trip");

        // Review of #452: a conversion that would grow the text past the
        // editable limit is refused before the text is read.
        let mut lf_doc = Document::new_untitled(DocumentId(930_223), 2, doc_sender());
        lf_doc.load_text(&FileText::from_file("a\nb\n".to_string()));
        let refused = lf_doc.convert_line_endings(LineEnding::Crlf, 0, 5);
        assert_eq!(
            refused,
            LineEndingConversion::RefusedTooLarge {
                bytes: 6,
                max_bytes: 5
            }
        );
        assert!(refused.refusal().is_some());
        assert_eq!(buffer_text_no_leak(&lf_doc.buffer), "a\nb\n", "unchanged");
        assert!(matches!(
            lf_doc.convert_line_endings(LineEnding::Crlf, 0, 6),
            LineEndingConversion::Converted { .. }
        ));
        // Re-review of #452: a shrinking conversion is never refused, even
        // of a text already over the limit (6 bytes, limit 3).
        assert!(matches!(
            lf_doc.convert_line_endings(LineEnding::Lf, 0, 3),
            LineEndingConversion::Converted { .. }
        ));
        assert_eq!(buffer_text_no_leak(&lf_doc.buffer), "a\nb\n");
        // Re-review of #452: the last conversion's line ending is kept when
        // the text then loses every line break.
        assert!(matches!(
            lf_doc.convert_line_endings(LineEnding::Cr, 0, u64::MAX),
            LineEndingConversion::Converted { .. }
        ));
        let mut lf_buf = lf_doc.buffer.clone();
        lf_buf.set_text("ab");
        assert_eq!(lf_doc.line_ending_style(), LineEndingStyle::None);
        assert_eq!(
            lf_doc.line_ending_for_new_lines(LineEnding::platform()),
            LineEnding::Cr
        );

        // Review of #452: a text with no line break keeps the chosen line
        // ending for its new lines; a load forgets it.
        lf_doc.load_text(&FileText::from_file("one line".to_string()));
        let other = if LineEnding::platform() == LineEnding::Crlf {
            LineEnding::Cr
        } else {
            LineEnding::Crlf
        };
        assert_eq!(
            lf_doc.convert_line_endings(other, 0, u64::MAX),
            LineEndingConversion::Chosen
        );
        assert_eq!(buffer_text_no_leak(&lf_doc.buffer), "one line");
        assert_eq!(
            lf_doc.line_ending_for_new_lines(LineEnding::platform()),
            other
        );
        lf_doc.load_text(&FileText::from_file("x".to_string()));
        assert_eq!(
            lf_doc.line_ending_for_new_lines(LineEnding::platform()),
            LineEnding::platform()
        );

        // Review of #452: a streamed file with no style bytes (over the
        // highlight limit) gets none from a whole-text conversion.
        let mut filled = TextBuffer::default();
        filled.set_text("a\nb\nc\n");
        let mut streamed = Document::new_from_buffer(
            DocumentId(930_224),
            "/tmp/streamed-t0220.txt".into(),
            filled,
            doc_sender(),
            true,
            DiskFormat::default(),
        );
        assert!(matches!(
            streamed.convert_line_endings(LineEnding::Crlf, 0, u64::MAX),
            LineEndingConversion::Converted { .. }
        ));
        assert_eq!(buffer_text_no_leak(&streamed.buffer), "a\r\nb\r\nc\r\n");
        assert_eq!(streamed.style_buffer.length(), 0, "no style bytes built");

        doc.partial_info = PartialFileInfo::Part(FilePart::new(
            0,
            CRLF.as_bytes(),
            PartKind::Tail { lines: 4 },
        ));
        let refused = doc.convert_line_endings(LineEnding::Lf, 0, u64::MAX);
        assert_eq!(refused, LineEndingConversion::RefusedPart);
        assert!(refused.refusal().is_some());
        assert_eq!(
            buffer_text_no_leak(&doc.buffer),
            CRLF,
            "a part is unchanged"
        );

        let dir = std::env::temp_dir().join(format!("ferrispad-t0220-ro-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("read-only.txt");
        std::fs::write(&file, CRLF).expect("fixture");
        let mut perms = std::fs::metadata(&file).expect("fixture").permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&file, perms).expect("read-only");
        doc.partial_info = PartialFileInfo::Full;
        doc.file_path = Some(file.to_string_lossy().into_owned());
        let refused = doc.convert_line_endings(LineEnding::Lf, 0, u64::MAX);
        make_writable(&file);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(refused, LineEndingConversion::RefusedReadOnly);
        assert!(refused.refusal().is_some());
        assert_eq!(
            buffer_text_no_leak(&doc.buffer),
            CRLF,
            "read-only is unchanged"
        );
    }

    /// A sender for a test document.
    fn doc_sender() -> Sender<Message> {
        fltk::app::channel::<Message>().0
    }

    /// Undo a test's read-only mark, so Windows lets its folder go.
    // The lint warns that this makes the file writable for everyone on
    // Unix: wanted here, for a scratch file about to be deleted.
    #[allow(clippy::permissions_set_readonly_false)]
    fn make_writable(file: &std::path::Path) {
        if let Ok(meta) = std::fs::metadata(file) {
            let mut perms = meta.permissions();
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(file, perms);
        }
    }

    /// T0205, review of #422: `load_text` keeps nothing of the old text: the
    /// range, the highlight checkpoints, the lint results, the line count,
    /// the styles and the unsaved changes all start again from the new one.
    pub fn load_text_keeps_nothing_of_the_old_text() {
        use crate::app::plugins::DiagnosticLevel;
        use syntect::highlighting::{HighlightState, Highlighter, Theme};
        use syntect::parsing::{ParseState, ScopeStack, SyntaxSetBuilder};

        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut doc = Document::new_untitled(DocumentId(930_205), 1, sender);
        doc.buffer.set_text("old text\nwith three\nlines\n");
        doc.set_style_text(&"B".repeat(26));
        doc.partial_info = PartialFileInfo::Part(FilePart::new(
            5,
            b"old",
            crate::app::services::file_size::PartKind::Tail { lines: 1 },
        ));
        let mut builder = SyntaxSetBuilder::new();
        builder.add_plain_text_syntax();
        let syntaxes = builder.build();
        let theme = Theme::default();
        doc.checkpoints.push(
            ParseState::new(syntaxes.find_syntax_plain_text()),
            HighlightState::new(&Highlighter::new(&theme), ScopeStack::new()),
        );
        doc.checkpoints.line_count = 3;
        doc.diagnostics.push(Diagnostic {
            line: 1,
            column: None,
            message: "old".into(),
            level: DiagnosticLevel::Error,
            source: "check".into(),
            fix_message: None,
            url: None,
        });
        doc.has_been_linted = true;
        doc.save_failures = doc.diagnostics.clone();
        doc.cached_line_count = 99;
        assert!(doc.is_dirty());

        let text = "one\ntwo\n";
        doc.load_text(&FileText::from_file(text.into()));

        assert_eq!(
            crate::app::infrastructure::buffer::buffer_text_no_leak(&doc.buffer),
            text
        );
        assert!(
            matches!(doc.partial_info, PartialFileInfo::Full),
            "the old range stayed: {:?}",
            doc.partial_info
        );
        assert!(doc.checkpoints.is_empty(), "old checkpoints stayed");
        assert_eq!(
            doc.checkpoints.line_count, 0,
            "the old checkpoint count stayed"
        );
        assert!(doc.diagnostics.is_empty(), "old diagnostics stayed");
        assert!(!doc.has_been_linted, "the old lint state stayed");
        assert!(doc.save_failures.is_empty(), "an old save's failure stayed");
        assert_eq!(doc.cached_line_count, 2, "the line count is the old one");
        assert_eq!(
            crate::app::infrastructure::buffer::buffer_text_no_leak(&doc.style_buffer),
            "A".repeat(text.len()),
            "the old styles stayed"
        );
        assert!(!doc.is_dirty(), "a fresh load shows unsaved changes");
        assert_eq!(doc.nul_bytes(), NulBytes::None);
        doc.cleanup();
    }

    /// T0093: the first edit of a clean document reports the clean → dirty
    /// flip once, so the title and the tab bar can show it; later edits do
    /// not; after a save (mark_clean) and the handler run, the next edit does
    /// again. N documents flipping in one step queue ONE refresh, i.e. one
    /// tab-bar rebuild, not N.
    pub fn dirty_flip_is_reported_once() {
        let (sender, receiver) = fltk::app::channel::<Message>();
        dirty_refresh_handled();
        let id = DocumentId(930_093);
        let mut doc = Document::new_untitled(id, 1, sender);
        assert!(!doc.is_dirty());

        doc.buffer.insert(0, "x");
        assert!(doc.is_dirty());
        assert_eq!(dirty_flips(&receiver, &[id]), 1, "first edit");
        dirty_refresh_handled();

        doc.buffer.insert(1, "y");
        doc.buffer.remove(0, 1);
        assert_eq!(dirty_flips(&receiver, &[id]), 0, "already dirty");

        doc.mark_clean();
        doc.buffer.insert(0, "z");
        assert_eq!(dirty_flips(&receiver, &[id]), 1, "dirty again after save");
        dirty_refresh_handled();
        doc.cleanup();

        // Ten clean documents flipping before the handler runs: one message.
        let ids: Vec<DocumentId> = (0..10).map(|i| DocumentId(930_100 + i)).collect();
        let mut docs: Vec<Document> = ids
            .iter()
            .map(|&id| Document::new_untitled(id, 1, sender))
            .collect();
        for doc in &mut docs {
            doc.buffer.insert(0, "t");
        }
        assert!(docs.iter().all(Document::is_dirty));
        assert_eq!(dirty_flips(&receiver, &ids), 1, "coalesced");
        // Once handled, the next flip queues a new refresh.
        dirty_refresh_handled();
        docs[3].mark_clean();
        docs[3].buffer.insert(0, "u");
        assert_eq!(dirty_flips(&receiver, &ids), 1, "next refresh");

        // The main loop takes the message off the queue but never reaches
        // the refresh handler (e.g. it is skipped with 0 tabs): the next
        // flip must still send, or "*" is gone for the rest of the process.
        note_dequeued(&Message::DirtyChanged(ids[3]));
        docs[4].mark_clean();
        docs[4].buffer.insert(0, "w");
        assert_eq!(
            dirty_flips(&receiver, &ids),
            1,
            "after an unhandled dequeue"
        );
        for doc in &mut docs {
            doc.cleanup();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An untitled document suggests its tab name with `.txt` (T0202).
    #[test]
    fn suggested_save_name_untitled_gets_txt() {
        let first = Document::untitled_name(1);
        let second = Document::untitled_name(2);
        assert_eq!(suggested_save_name(None, &first), "Untitled.txt");
        assert_eq!(suggested_save_name(None, &second), "Untitled 2.txt");
    }

    /// A part suggests a name of its own, the extension kept (T0209).
    #[test]
    fn part_save_name_keeps_the_extension() {
        let lines = PartKind::Lines {
            first: 2,
            last: 10000,
        };
        let tail = PartKind::Tail { lines: 10 };
        assert_eq!(
            part_save_name("/x/app.log", lines),
            "app (lines 2-10000).log"
        );
        assert_eq!(part_save_name("/x/app.log", tail), "app (tail).log");
        assert_eq!(part_save_name("/x/Makefile", tail), "Makefile (tail)");
        assert_eq!(part_save_name("/x/a.tar.gz", tail), "a.tar (tail).gz");
        assert_eq!(part_save_name("/x/.bashrc", tail), ".bashrc (tail)");
    }

    /// A document with a path suggests its own file name, unchanged: no
    /// extension added, none replaced (T0202).
    #[test]
    fn suggested_save_name_keeps_the_current_file_name() {
        assert_eq!(
            suggested_save_name(Some("/x/Makefile"), "Makefile"),
            "Makefile"
        );
        assert_eq!(suggested_save_name(Some("/x/a.rs"), "a.rs"), "a.rs");
        assert_eq!(
            suggested_save_name(Some("/x/notes.md"), "notes.md"),
            "notes.md"
        );
    }
}
