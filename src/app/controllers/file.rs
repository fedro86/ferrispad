use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

use super::preview::{PreviewController, wrap_html_for_preview};
use super::tabs::TabManager;
use crate::app::domain::document::PartialFileInfo;
use crate::app::domain::document::{Document, DocumentId, FileText};
use crate::app::domain::settings::AppSettings;
use crate::app::infrastructure::buffer::buffer_text_no_leak;
use crate::app::plugins::hooks::StatusMessage;
use crate::app::plugins::{HookResult, PluginHook, PluginManager};
use crate::app::services::disk_state::{DiskState, write_whole};
use crate::app::services::encoding::{SaveEncoding, TextEncoding};
use crate::app::services::file_size::{
    FilePart, FileSizeCheck, NoSuchLines, PartKind, PartSaveError, TAIL_LINE_COUNT,
    check_file_size, format_size, max_editable_bytes, part_on_disk, read_chunk, read_part,
    read_tail, read_whole, same_file, save_partial,
};
use crate::app::services::text_ops::{DiskFormat, NulBytes};
use crate::ui::dialogs::large_file::{
    StreamLoadResult, TooLargeAction, load_to_buffer_with_progress, show_file_too_large_dialog,
    show_large_file_warning,
};
use crate::ui::file_dialogs::{
    native_open_dialog, native_open_multi_dialog, native_save_dialog, save_dialog_confirms,
};

/// Files larger than this threshold defer plugin hooks / tree refresh
/// to the next event loop iteration so the UI stays responsive.
const DEFERRED_THRESHOLD: usize = 512_000; // 500 KB

/// Actions that FileController cannot execute directly because they
/// require access to AppState fields (editor, highlight, widgets, etc.).
/// AppState dispatches these after each FileController call.
pub enum FileAction {
    SwitchToDocument(DocumentId),
    RebuildTabBar,
    DetectAndHighlight(DocumentId, String),
    /// Re-bind style buffer to editor after detect_and_highlight (file_save_as).
    BindHighlightData(DocumentId),
    UpdateWindowTitle,
    UpdateMenusForFileType,
    /// Run plugin on_document_open hooks with content (normal files).
    RunOpenHooks {
        path: String,
        content: String,
    },
    /// Defer plugin hooks to next event loop iteration (large files).
    DeferOpenHooks {
        path: String,
        content: String,
    },
    /// Process lint result from save hooks.
    ProcessLintResult(Box<HookResult>),
    /// What the active document has for the panel changed, without a change
    /// of tab: show it, or hide the panel when it has nothing (T0271).
    RefreshDiagnostics,
    /// Show a plugin's own status message, as a toast.
    ShowPluginStatus(StatusMessage),
    /// Update markdown preview file if applicable.
    UpdatePreviewFile {
        doc_id: u64,
        path: String,
        text: String,
    },
    /// Tell the user a file operation failed (themed error popup).
    ShowError(String),
    /// Tell the user something about the file just opened, without
    /// stopping them (a warning toast): a file with NUL bytes (T0205).
    Notice(String),
    /// A named file was opened or saved as: put it at the top of the
    /// recent-files list (T0116).
    RememberRecent(String),
    /// With tabs off, `Replace` would discard the one document's unsaved
    /// changes: ask Save / Discard / Cancel first, then run it through
    /// [`FileController::replace_with_consent`] (T0138).
    ConfirmReplace(Replace),
}

/// A request that, with tabs off, replaces the one document's text (T0138).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Replace {
    /// File → New.
    New,
    /// File → Open: the file dialog comes after the answer.
    OpenDialog,
    /// Open this file (Open Recent, a deferred open, an agent's open).
    /// `remember` puts it in the recent files (an agent's open does not).
    OpenPath { path: String, remember: bool },
    /// A path from the command line, which may be a new file.
    OpenCliPath(String),
}

/// Proof that the active document may be replaced: with tabs on nothing is
/// replaced, with tabs off it has no unsaved changes, or the user answered
/// the prompt (T0138). Only [`clear_replace`] and
/// [`FileController::replace_with_consent`] make one, and
/// [`replace_active`], the one way to the document a tabs-off open or New
/// overwrites, takes it: a new path that forgets to ask does not compile.
pub struct Cleared(());

/// Whether `request` may replace the active document now: `Err` holds the
/// action that asks the user first.
fn clear_replace(
    tab_manager: &TabManager,
    tabs_enabled: bool,
    request: impl FnOnce() -> Replace,
) -> Result<Cleared, Vec<FileAction>> {
    if replace_needs_consent(tab_manager, tabs_enabled) {
        Err(vec![FileAction::ConfirmReplace(request())])
    } else {
        Ok(Cleared(()))
    }
}

/// True when replacing the active document would discard unsaved changes:
/// tabs are off and the one document is dirty (T0138).
pub fn replace_needs_consent(tab_manager: &TabManager, tabs_enabled: bool) -> bool {
    !tabs_enabled && tab_manager.active_doc().is_some_and(|doc| doc.is_dirty())
}

/// The active document, for a tabs-off New or open to overwrite. The
/// reading order was the replaced document's (T0231): it does not stay. A
/// plugin's view of it is not about the new one (T0274).
fn replace_active<'a>(
    tab_manager: &'a mut TabManager,
    _cleared: &Cleared,
) -> Option<&'a mut crate::app::domain::document::Document> {
    tab_manager.bring_to_front();
    let doc = tab_manager.active_doc_mut()?;
    doc.reading_order = Default::default();
    doc.replaced += 1;
    Some(doc)
}

/// The active document's text as it goes to the file (T0205): each NUL
/// placeholder written back as a NUL byte, through
/// [`Document::text_for_disk`]. A file that held NUL bytes, U+FFFD and
/// U+00A4 has no safe placeholder: it is refused, with the reason. Save and
/// Save As both ask here first, before the plugin save hooks and before any
/// dialog.
fn disk_text(doc: &Document) -> Result<String, FileAction> {
    doc.text_for_disk().ok_or_else(|| {
        FileAction::ShowError(format!(
            "{} was not saved.\n\nThe file contains NUL bytes, and also both \u{FFFD} and \u{A4}, the characters FerrisPad shows NUL bytes with. It could not tell them apart when writing the file, so it does not save it.",
            doc.display_name
        ))
    })
}

/// `text` as the file's bytes in `format`'s encoding (T0221), or the
/// refusal that names the first character the encoding cannot hold: a save
/// never writes `?` in its place. `name`: the tab's name.
fn disk_bytes<'a>(
    format: DiskFormat,
    text: &'a str,
    name: &str,
) -> Result<std::borrow::Cow<'a, [u8]>, FileAction> {
    format.to_bytes(text).map_err(|refused| {
        FileAction::ShowError(format!(
            "{name} was not saved.\n\n{}\n\nRemove it, or choose another encoding in File > Save with Encoding.",
            refused.describe(format.encoding)
        ))
    })
}

/// The text and the part that the read-only viewer's Open puts in a tab
/// (T0210): the whole lines it showed, read again as Open Lines reads them,
/// so no character and no line is cut, and lines that are not UTF-8 are
/// refused, with a message of the viewer's own (Open Lines keeps T0208's).
/// Lines longer than `max_bytes` in all are refused, by `read_part` as
/// every part is (T0211). `Err`: the message for the user, which says
/// "Line N" for one line.
pub(crate) fn viewer_part(
    path: &std::path::Path,
    req: crate::ui::dialogs::readonly_viewer::ViewerOpenRequest,
    max_bytes: u64,
) -> Result<(String, FilePart), String> {
    let (first, last) = (req.first, req.last);
    let kind = PartKind::Lines { first, last };
    let name = crate::app::services::text_ops::extract_filename(&path.to_string_lossy());
    let (lines, holds, they) = lines_words(kind);
    read_part(path, kind, max_bytes).map_err(|e| match e.kind() {
        // The viewer knows the lines' size: its message says it.
        std::io::ErrorKind::FileTooLarge => format!(
            "{lines} of '{name}' {holds} {}, more than the {} FerrisPad edits at once, so {they} not opened.\n\nUse Open Lines with a smaller range.",
            format_size(req.len),
            format_size(max_bytes)
        ),
        // `InvalidData` is read_part's refusal of bytes that are not UTF-8.
        std::io::ErrorKind::InvalidData => format!(
            "{lines} of '{name}' {holds} bytes that are not UTF-8, so {they} not opened for editing."
        ),
        _ => no_such_lines_message(&path.to_string_lossy(), kind, &e, false)
            .unwrap_or_else(|| format!("Failed to read file chunk: {e}")),
    })
}

/// How a message names a part's lines, with the verb and pronoun that
/// agree: "Lines 3-4 … hold … they were", "Line 3 … holds … it was",
/// "The last 10000 lines … hold … they were".
fn lines_words(kind: PartKind) -> (String, &'static str, &'static str) {
    match kind {
        PartKind::Tail { lines: 1 } => ("The last line".to_string(), "holds", "it was"),
        PartKind::Tail { lines } => (format!("The last {lines} lines"), "hold", "they were"),
        PartKind::Lines { first, last } if first == last => {
            (format!("Line {first}"), "holds", "it was")
        }
        PartKind::Lines { first, last } => (format!("Lines {first}-{last}"), "hold", "they were"),
    }
}

/// What the user is told when `kind`'s lines of `path` are more than the
/// `max_bytes` FerrisPad edits at once (T0211): by Open Tail and Open
/// Lines (`reload` false), or by a part's Reload, which keeps the lines
/// the tab had.
fn part_too_large_message(path: &str, kind: PartKind, max_bytes: u64, reload: bool) -> String {
    let name = crate::app::services::text_ops::extract_filename(path);
    let (lines, holds, they) = lines_words(kind);
    let max = format_size(max_bytes);
    if reload {
        format!(
            "{lines} of '{name}' now {holds} more than the {max} FerrisPad edits at once, so {they} not reloaded: the tab keeps the lines it had."
        )
    } else {
        format!(
            "{lines} of '{name}' {holds} more than the {max} FerrisPad edits at once, so {they} not opened.\n\nUse Open Lines with a smaller range."
        )
    }
}

/// What the user is told when `error` is `read_part`'s refusal of `kind`'s
/// line numbers, which name no line of `path` (T0215); `None` for any other
/// error. `reload`: as for [`part_too_large_message`].
fn no_such_lines_message(
    path: &str,
    kind: PartKind,
    error: &std::io::Error,
    reload: bool,
) -> Option<String> {
    let why: &NoSuchLines = error.get_ref()?.downcast_ref()?;
    let PartKind::Lines { first, last } = kind else {
        return None;
    };
    let name = crate::app::services::text_ops::extract_filename(path);
    let (lines, were) = if first == last {
        (format!("line {first}"), "was")
    } else {
        (kind.label(), "were")
    };
    let done = if reload {
        format!("{were} not reloaded: the tab keeps the lines it had.")
    } else {
        format!("{were} not opened.")
    };
    Some(match why {
        NoSuchLines::PastTheEnd { lines: count } => {
            let has = if reload { "now has" } else { "has" };
            let s = if *count == 1 { "" } else { "s" };
            let count = grouped(*count);
            format!("'{name}' {has} {count} line{s}, so {lines} {done}")
        }
        NoSuchLines::Reversed => {
            format!("Line {first} comes after line {last}, so {lines} of '{name}' {done}")
        }
        NoSuchLines::FromZero => {
            format!("Line numbers start at 1, so {lines} of '{name}' {done}")
        }
    })
}

/// `n` with its digits in groups of three, `200,000`, as the File Too
/// Large dialog writes its 10,000.
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// What the user is told when `path` is now larger on disk than the
/// `max_bytes` FerrisPad edits at once, so it was not read again (T0213).
/// `verb`: "reloaded" or "reopened".
fn file_too_large_message(path: &str, max_bytes: u64, verb: &str) -> String {
    let name = crate::app::services::text_ops::extract_filename(path);
    let max = format_size(max_bytes);
    format!(
        "'{name}' is now larger than the {max} FerrisPad edits at once, so it was not {verb}: the tab keeps the text it had."
    )
}

/// What the user is told when the text of `path`, read in `encoding`, is
/// more than the `max_bytes` FerrisPad edits at once (review of #455): a
/// file can be larger as text than on disk. `again` is `None` for an open,
/// else what was not done ("reloaded", "reopened"), the tab keeping the
/// text it had.
pub(crate) fn text_too_large_message(
    path: &str,
    encoding: TextEncoding,
    max_bytes: u64,
    again: Option<&str>,
) -> String {
    let name = crate::app::services::text_ops::extract_filename(path);
    let max = format_size(max_bytes.min(max_editable_bytes(u64::MAX)));
    let enc = encoding.label();
    let head = format!("'{name}', read as {enc}, is more than the {max} FerrisPad edits at once");
    match again {
        None => format!("{head}, so it was not opened."),
        Some(verb) => format!("{head}, so it was not {verb}: the tab keeps the text it had."),
    }
}

/// The question a save puts before it writes U+FFFD where the file had
/// bytes that are not UTF-8 (T0210), or `None` when there is nothing to
/// ask: the file had none, or the text no longer holds a U+FFFD (a real
/// U+FFFD in such a file cannot be told apart, so it still asks). `name`:
/// the file's path or the tab's name; `save_as`: the text goes to another
/// file.
fn not_utf8_question(format: DiskFormat, text: &str, name: &str, save_as: bool) -> Option<String> {
    if !format.invalid_bytes || !text.contains('\u{FFFD}') {
        return None;
    }
    let name = crate::app::services::text_ops::extract_filename(name);
    let r = '\u{FFFD}';
    let encoding = format.encoding.label();
    let what = if save_as {
        format!("The new file gets the character {r} in their place; '{name}' keeps its bytes.")
    } else {
        format!(
            "Saving writes each of them as the character {r}, on every line, edited or not: the original bytes are lost."
        )
    };
    Some(format!(
        "'{name}' contained bytes that are not {encoding}, shown as {r}. {what}\n\nSave anyway?"
    ))
}

/// Whether a save of the text read from `disk` may replace the file at
/// `path` now (T0236, T0213): `ask` when another program changed it since.
/// Called right before the write. `Err`: what the save returns instead.
/// (A part asks nothing: its save writes only while the file still holds
/// its bytes, T0209.)
fn may_replace(
    path: &str,
    disk: &DiskState,
    ask: impl FnOnce(SaveQuestion, &str) -> bool,
) -> Result<(), Vec<FileAction>> {
    match disk.changed(std::path::Path::new(path)) {
        Ok(false) => Ok(()),
        Ok(true) => {
            let name = crate::app::services::text_ops::extract_filename(path);
            let question = format!(
                "'{name}' was changed on disk: this tab holds the text from before the change. Saving replaces what the file holds now.\n\nSave anyway?"
            );
            if ask(SaveQuestion::Changed, &question) {
                Ok(())
            } else {
                Err(vec![])
            }
        }
        Err(e) => Err(vec![FileAction::ShowError(format!(
            "Error saving file: {e}"
        ))]),
    }
}

/// Whether Save As may write to `path`, the name as it will be written
/// (T0251): `ask` when a file is there. `Err`: what the save returns
/// instead; when it cannot be told whether a file is there, nothing is
/// written.
fn may_replace_existing(
    path: &str,
    ask: impl FnOnce(SaveQuestion, &str) -> bool,
) -> Result<(), Vec<FileAction>> {
    match std::path::Path::new(path).try_exists() {
        Ok(false) => Ok(()),
        Ok(true) => {
            let name = crate::app::services::text_ops::extract_filename(path);
            let question = format!("{name} already exists.\nDo you want to replace it?");
            if ask(SaveQuestion::Replace, &question) {
                Ok(())
            } else {
                Err(vec![])
            }
        }
        Err(e) => Err(vec![FileAction::ShowError(format!(
            "Error saving file: {e}"
        ))]),
    }
}

/// The user was just told that the active document's file changed, and did
/// not save: the focus check, which runs when the question closes, does not
/// ask about the same change (T0236). A tab without edits stays its to load.
fn not_replaced(tab_manager: &mut TabManager) {
    if let Some(doc) = tab_manager.active_doc_mut()
        && doc.is_dirty()
    {
        doc.change_told();
    }
}

/// What a write of the active document over its own file left behind when
/// it failed, for Save and Save As alike (T0236), and what the user is told.
/// - The file was not touched (`left` is `None`): the tab knows no more of
///   it than before, so the next save asks again about another program's
///   change, "Save Anyway" or not.
/// - The write stopped half way: see [`Document::half_written`].
fn write_failed(
    tab_manager: &mut TabManager,
    left: Option<DiskState>,
    message: String,
) -> Vec<FileAction> {
    let mut actions = vec![FileAction::ShowError(message)];
    match left {
        None => not_replaced(tab_manager),
        Some(left) => {
            if let Some(doc) = tab_manager.active_doc_mut() {
                doc.half_written(left);
            }
            // The tab may show unsaved changes only now.
            actions.push(FileAction::UpdateWindowTitle);
            actions.push(FileAction::RebuildTabBar);
        }
    }
    actions
}

/// The refusal of a save to `path` when it is there but is not a regular
/// file (T0213): a FIFO blocks the window until somebody reads it.
fn not_a_file_refusal(path: &str) -> Option<FileAction> {
    if fs::metadata(path).map_or(true, |m| m.is_file()) {
        return None;
    }
    let name = crate::app::services::text_ops::extract_filename(path);
    Some(FileAction::ShowError(format!(
        "'{name}' is not a regular file, so nothing was saved.\n\nUse Save As to keep your text in another file."
    )))
}

/// What a save asks the user about, each in its own popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveQuestion {
    /// [`not_utf8_question`] (T0210).
    NotUtf8,
    /// [`may_replace`] (T0213, T0236).
    Changed,
    /// [`may_replace_existing`] (T0251).
    Replace,
}

impl SaveQuestion {
    /// The popup's title. The focus check has the same one for a changed
    /// file.
    fn title(self) -> &'static str {
        match self {
            Self::NotUtf8 => "Bytes That Are Not UTF-8",
            Self::Changed => "File Changed on Disk",
            Self::Replace => "Confirm Save As",
        }
    }

    /// The popup's buttons, as `show_themed_choice`'s `b0`, `b1`, `b2`.
    /// `b1`, Cancel, is the default: Enter does not lose the bytes that are
    /// in the file, only `b0` does (the user's review). Delete Theme and
    /// the Large File Warning use the same layout.
    fn buttons(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::NotUtf8 | Self::Changed => ("Save Anyway", "Cancel", ""),
            Self::Replace => ("Replace", "Cancel", ""),
        }
    }

    /// Whether to save: what `ask` answers, unless the Save As dialog asked
    /// this question itself (`dialog_confirms`, T0251). No dialog asks the
    /// other two, so they never look at it.
    fn answer(
        self,
        dialog_confirms: impl FnOnce() -> bool,
        ask: impl FnOnce(Self) -> bool,
    ) -> bool {
        (self == Self::Replace && dialog_confirms()) || ask(self)
    }
}

/// Ask the user, in the themed popup, a question whose yes loses bytes of
/// the file: `true` to save.
fn ask_to_save(theme_bg: (u8, u8, u8), question: SaveQuestion, message: &str) -> bool {
    let (b0, b1, b2) = question.buttons();
    save_anyway(crate::ui::dialogs::show_themed_choice(
        theme_bg,
        question.title(),
        message,
        b0,
        b1,
        b2,
    ))
}

/// [`ask_to_save`] for the app's own saves, whose path [`native_save_dialog`]
/// gives.
fn ask_unless_the_dialog_did(
    theme_bg: (u8, u8, u8),
    question: SaveQuestion,
    message: &str,
) -> bool {
    question.answer(save_dialog_confirms, |question| {
        ask_to_save(theme_bg, question, message)
    })
}

/// Whether the answer to a save's question is to save.
fn save_anyway(choice: Option<usize>) -> bool {
    choice == Some(0)
}

/// Why File > Reopen with Encoding and Save with Encoding refuse a part of
/// a file (T0221).
const PART_ENCODING_REFUSAL: &str = "This tab holds only a part of the file. Its encoding cannot be changed: the save writes back only the lines it shows, in the file's own encoding.\n\nOpen the whole file to change it.";

/// The most characters of a file name in a notice (T0210).
const NOTICE_NAME_CHARS: usize = 40;

/// The notice for a file that was just loaded with NUL bytes (T0205) or
/// bytes that are not UTF-8 (T0210). One toast shows one message, so a file
/// with both gets one notice that says both.
///
/// The toast is one line that does not wrap: the name is shortened in its
/// middle to [`NOTICE_NAME_CHARS`], and the messages stay short.
fn format_notice(format: DiskFormat, path: &str) -> Option<FileAction> {
    use crate::app::services::text_ops::{extract_filename, shorten_middle};
    let name = shorten_middle(&extract_filename(path), NOTICE_NAME_CHARS);
    let r = '\u{FFFD}';
    let encoding = format.encoding.label();
    let message = match (format.nul, format.invalid_bytes) {
        (NulBytes::None, false) => return None,
        // T0221: File > Reopen with Encoding reads it in the right one.
        (NulBytes::None, true) => format!(
            "{name} contains bytes that are not {encoding}, shown as {r}: try File > Reopen with Encoding"
        ),
        (NulBytes::Shown(c), false) => {
            format!("{name} contains NUL bytes, shown as {c}: they are kept when you save")
        }
        (NulBytes::Shown(c), true) => format!(
            "{name} contains bytes that are not {encoding}, shown as {r}, and NUL bytes, shown as {c}: Save keeps the NUL bytes and asks before writing {r}"
        ),
        (NulBytes::Unsafe(c), _) => format!(
            "{name} contains NUL bytes, shown as {c}, and also \u{FFFD} and \u{A4}: FerrisPad will not save it"
        ),
    };
    Some(FileAction::Notice(message))
}

/// Kind of external change detected for an open document.
pub enum ExternalChange {
    /// File content changed on disk (mtime differs).
    Modified,
    /// File no longer exists on disk.
    Deleted,
}

/// True when `actions` show a file: a tab was switched to or the window
/// title changed, and nothing failed. A cancelled open returns no action.
fn opened(actions: &[FileAction]) -> bool {
    !actions
        .iter()
        .any(|a| matches!(a, FileAction::ShowError(_)))
        && actions.iter().any(|a| {
            matches!(
                a,
                FileAction::SwitchToDocument(_) | FileAction::UpdateWindowTitle
            )
        })
}

/// Manages file I/O operations (open, save, new).
///
/// The folder a file dialog should start in after `path` was opened or
/// saved: its parent, or `None` when that is empty (a bare relative name
/// such as `notes.txt`), which the dialogs would otherwise read as the
/// root (review of #415).
fn dialog_parent(path: &str) -> Option<String> {
    std::path::Path::new(path)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_string_lossy().to_string())
}

/// Where Save As starts: the document's own folder when it has a path,
/// else the last folder used; never an empty string (review of #415).
fn save_as_start_dir(doc_path: Option<&str>, last_dir: Option<&str>) -> Option<String> {
    doc_path
        .and_then(dialog_parent)
        .or_else(|| last_dir.filter(|d| !d.is_empty()).map(str::to_string))
}

/// Holds file-dialog state (`last_open_directory`). All cross-cutting
/// side effects (tab switching, highlighting, plugin hooks) are returned
/// as `Vec<FileAction>` for AppState to dispatch.
#[derive(Default)]
pub struct FileController {
    pub last_open_directory: Option<String>,
}

impl FileController {
    // ===== Public API =====

    /// Open `path` (or switch to its tab). Every way of opening a file goes
    /// through here, so this is where an open is remembered as recent
    /// (T0116): when it shows the file, not when it was cancelled or failed.
    pub fn open_file(
        &mut self,
        path: String,
        tab_manager: &mut TabManager,
        settings: &Rc<RefCell<AppSettings>>,
        theme_bg: (u8, u8, u8),
        tabs_enabled: bool,
    ) -> Vec<FileAction> {
        let request = || Replace::OpenPath {
            path: path.clone(),
            remember: true,
        };
        match clear_replace(tab_manager, tabs_enabled, request) {
            Ok(cleared) => self.open_file_cleared(
                path,
                tab_manager,
                settings,
                theme_bg,
                tabs_enabled,
                &cleared,
            ),
            Err(ask) => ask,
        }
    }

    /// Run `request` once the user has answered Save or Discard to the
    /// unsaved-changes prompt of [`FileAction::ConfirmReplace`] (T0138).
    pub fn replace_with_consent(
        &mut self,
        request: Replace,
        tab_manager: &mut TabManager,
        settings: &Rc<RefCell<AppSettings>>,
        theme_bg: (u8, u8, u8),
        tabs_enabled: bool,
    ) -> Vec<FileAction> {
        let cleared = Cleared(());
        match request {
            Replace::New => self.new_document(tab_manager, tabs_enabled, &cleared),
            Replace::OpenDialog => {
                self.open_dialog(tab_manager, settings, theme_bg, tabs_enabled, &cleared)
            }
            Replace::OpenPath { path, remember } => {
                let actions = self.open_file_cleared(
                    path,
                    tab_manager,
                    settings,
                    theme_bg,
                    tabs_enabled,
                    &cleared,
                );
                if remember {
                    actions
                } else {
                    Self::without_recent(actions)
                }
            }
            Replace::OpenCliPath(path) => self.open_cli_path_cleared(
                path,
                tab_manager,
                settings,
                theme_bg,
                tabs_enabled,
                &cleared,
            ),
        }
    }

    fn open_file_cleared(
        &mut self,
        path: String,
        tab_manager: &mut TabManager,
        settings: &Rc<RefCell<AppSettings>>,
        theme_bg: (u8, u8, u8),
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        let mut actions = self.open_file_unrecorded(
            path.clone(),
            tab_manager,
            settings,
            theme_bg,
            tabs_enabled,
            cleared,
        );
        if opened(&actions) {
            actions.push(FileAction::RememberRecent(path));
        }
        actions
    }

    /// `actions` without [`FileAction::RememberRecent`]: for opens that are
    /// not the user's own, such as an MCP agent's (T0116).
    pub fn without_recent(actions: Vec<FileAction>) -> Vec<FileAction> {
        actions
            .into_iter()
            .filter(|a| !matches!(a, FileAction::RememberRecent(_)))
            .map(|a| match a {
                FileAction::ConfirmReplace(Replace::OpenPath { path, .. }) => {
                    FileAction::ConfirmReplace(Replace::OpenPath {
                        path,
                        remember: false,
                    })
                }
                other => other,
            })
            .collect()
    }

    fn open_file_unrecorded(
        &mut self,
        path: String,
        tab_manager: &mut TabManager,
        settings: &Rc<RefCell<AppSettings>>,
        theme_bg: (u8, u8, u8),
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        // Remember the parent directory for future open/save dialogs
        let path_ref = std::path::Path::new(&path);
        if let Some(parent) = dialog_parent(&path) {
            self.last_open_directory = Some(parent);
        }

        // Pre-flight size check to prevent crashes on huge files
        let warning_mb = settings.borrow().large_file_warning_mb as u64;
        let max_editable_mb = settings.borrow().max_editable_size_mb as u64;
        match check_file_size(path_ref, warning_mb, max_editable_mb) {
            Ok(FileSizeCheck::TooLarge(size)) => {
                let max_mb = settings.borrow().max_editable_size_mb;
                match show_file_too_large_dialog(path_ref, size, theme_bg, max_mb) {
                    TooLargeAction::Cancel => return vec![],
                    TooLargeAction::ViewReadOnly => {
                        let (code_font, code_size) = {
                            let s = settings.borrow();
                            (s.current_font(), s.font_size as i32)
                        };
                        if let Some(req) = crate::ui::dialogs::readonly_viewer::show_readonly_viewer(
                            path_ref, theme_bg, code_font, code_size,
                        ) {
                            let max_bytes = max_editable_bytes(u64::from(max_mb));
                            return match viewer_part(path_ref, req, max_bytes) {
                                Ok((content, part)) => self.open_part_content(
                                    path,
                                    content,
                                    part,
                                    tab_manager,
                                    tabs_enabled,
                                    cleared,
                                ),
                                Err(message) => vec![FileAction::ShowError(message)],
                            };
                        }
                        return vec![];
                    }
                    TooLargeAction::OpenTail => {
                        let kind = PartKind::Tail {
                            lines: TAIL_LINE_COUNT,
                        };
                        let max_bytes = max_editable_bytes(u64::from(max_mb));
                        return self.open_part(
                            path,
                            kind,
                            max_bytes,
                            tab_manager,
                            tabs_enabled,
                            cleared,
                        );
                    }
                    TooLargeAction::NotLineNumbers => {
                        let name = crate::app::services::text_ops::extract_filename(&path);
                        return vec![FileAction::ShowError(format!(
                            "Open Lines needs two line numbers, such as 1 and 10,000, so no lines of '{name}' were opened."
                        ))];
                    }
                    TooLargeAction::OpenChunk(first, last) => {
                        let kind = PartKind::Lines { first, last };
                        let max_bytes = max_editable_bytes(u64::from(max_mb));
                        return self.open_part(
                            path,
                            kind,
                            max_bytes,
                            tab_manager,
                            tabs_enabled,
                            cleared,
                        );
                    }
                }
            }
            Ok(FileSizeCheck::Large(size)) => {
                if !show_large_file_warning(path_ref, size, theme_bg) {
                    return vec![]; // User cancelled
                }
                // Stream directly to TextBuffer to avoid ~2x memory
                let max_bytes = max_editable_bytes(max_editable_mb);
                let disk = DiskState::stat(path_ref);
                match load_to_buffer_with_progress(path_ref, size, max_bytes, theme_bg) {
                    StreamLoadResult::Success { buffer, format } => {
                        return self.open_large_file_buffer(
                            path,
                            buffer,
                            (format, disk),
                            tab_manager,
                            tabs_enabled,
                            cleared,
                        );
                    }
                    StreamLoadResult::Cancelled => return vec![],
                    StreamLoadResult::TooLarge(encoding) => {
                        return vec![FileAction::ShowError(text_too_large_message(
                            &path, encoding, max_bytes, None,
                        ))];
                    }
                    StreamLoadResult::Error(e) => {
                        return vec![FileAction::ShowError(format!("Error opening file: {}", e))];
                    }
                }
            }
            Ok(FileSizeCheck::Normal(_)) => {
                // Normal file, proceed with direct read
            }
            Err(e) => {
                eprintln!("[file] Warning: could not check file size: {}", e);
            }
        }

        // UTF-8, or UTF-16 by its byte order mark; bytes that are not valid
        // are shown as U+FFFD and marked, as in the streamed open (T0210,
        // T0221), so File > Reopen with Encoding can read it in another one.
        let max_bytes = max_editable_bytes(max_editable_mb);
        let disk = DiskState::stat(path_ref);
        let read = fs::read(&path).map(|bytes| {
            let disk = disk.holding(&bytes);
            (FileText::from_bytes(bytes, TextEncoding::Utf8), disk)
        });
        match read {
            Ok((text, _)) if text.exceeds(max_bytes) => vec![FileAction::ShowError(
                text_too_large_message(&path, text.format.encoding, max_bytes, None),
            )],
            Ok((text, disk)) => {
                self.open_file_content(path, text, disk, tab_manager, tabs_enabled, cleared)
            }
            Err(e) => {
                vec![FileAction::ShowError(format!("Error opening file: {}", e))]
            }
        }
    }

    /// Open a path given on the command line. A missing file whose folder
    /// exists starts a new, empty, unmodified document bound to that path, so
    /// Save creates it without asking for a name (like gedit or vim).
    pub fn open_cli_path(
        &mut self,
        path: String,
        tab_manager: &mut TabManager,
        settings: &Rc<RefCell<AppSettings>>,
        theme_bg: (u8, u8, u8),
        tabs_enabled: bool,
    ) -> Vec<FileAction> {
        match clear_replace(tab_manager, tabs_enabled, || {
            Replace::OpenCliPath(path.clone())
        }) {
            Ok(cleared) => self.open_cli_path_cleared(
                path,
                tab_manager,
                settings,
                theme_bg,
                tabs_enabled,
                &cleared,
            ),
            Err(ask) => ask,
        }
    }

    fn open_cli_path_cleared(
        &mut self,
        path: String,
        tab_manager: &mut TabManager,
        settings: &Rc<RefCell<AppSettings>>,
        theme_bg: (u8, u8, u8),
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        match resolve_cli_open_target(&path) {
            CliOpenTarget::Open(path) => {
                self.open_file_cleared(path, tab_manager, settings, theme_bg, tabs_enabled, cleared)
            }
            CliOpenTarget::NewFile(path) => {
                if let Some(parent) = dialog_parent(&path) {
                    self.last_open_directory = Some(parent);
                }
                self.open_file_content(
                    path,
                    FileText::default(),
                    DiskState::NoFile,
                    tab_manager,
                    tabs_enabled,
                    cleared,
                )
            }
            CliOpenTarget::Invalid(message) => vec![FileAction::ShowError(message)],
        }
    }

    pub fn file_new(&self, tab_manager: &mut TabManager, tabs_enabled: bool) -> Vec<FileAction> {
        match clear_replace(tab_manager, tabs_enabled, || Replace::New) {
            Ok(cleared) => self.new_document(tab_manager, tabs_enabled, &cleared),
            Err(ask) => ask,
        }
    }

    fn new_document(
        &self,
        tab_manager: &mut TabManager,
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        if tabs_enabled {
            let id = tab_manager.add_untitled();
            vec![FileAction::SwitchToDocument(id), FileAction::RebuildTabBar]
        } else {
            if let Some(doc) = replace_active(tab_manager, cleared) {
                // The one load (T0205): an empty text, and nothing of the
                // old file stays, its NUL mark included.
                doc.load_text(&FileText::default());
                doc.set_untitled(1);
                doc.syntax_name = None;
            }
            vec![
                FileAction::UpdateWindowTitle,
                FileAction::UpdateMenusForFileType,
                FileAction::RefreshDiagnostics,
            ]
        }
    }

    /// File → Open. With tabs off and unsaved changes, the user answers
    /// the prompt before the file dialog shows (T0138).
    pub fn file_open(
        &mut self,
        tab_manager: &mut TabManager,
        settings: &Rc<RefCell<AppSettings>>,
        theme_bg: (u8, u8, u8),
        tabs_enabled: bool,
    ) -> Vec<FileAction> {
        match clear_replace(tab_manager, tabs_enabled, || Replace::OpenDialog) {
            Ok(cleared) => {
                self.open_dialog(tab_manager, settings, theme_bg, tabs_enabled, &cleared)
            }
            Err(ask) => ask,
        }
    }

    fn open_dialog(
        &mut self,
        tab_manager: &mut TabManager,
        settings: &Rc<RefCell<AppSettings>>,
        theme_bg: (u8, u8, u8),
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        let dir = self.last_open_directory.as_deref();
        if tabs_enabled {
            let paths = native_open_multi_dialog(dir, theme_bg);
            let mut actions = Vec::new();
            for path in paths {
                actions.extend(self.open_file_cleared(
                    path,
                    tab_manager,
                    settings,
                    theme_bg,
                    tabs_enabled,
                    cleared,
                ));
            }
            actions
        } else if let Some(path) = native_open_dialog(dir, theme_bg) {
            self.open_file_cleared(path, tab_manager, settings, theme_bg, tabs_enabled, cleared)
        } else {
            vec![]
        }
    }

    pub fn file_save(
        &mut self,
        tab_manager: &mut TabManager,
        plugins: &PluginManager,
        theme_bg: (u8, u8, u8),
        _tabs_enabled: bool,
    ) -> Vec<FileAction> {
        self.save_with(
            tab_manager,
            plugins,
            theme_bg,
            |question, message| ask_unless_the_dialog_did(theme_bg, question, message),
            native_save_dialog,
        )
    }

    /// Save, with `ask` putting a question to the user (which one, and its
    /// words) and `pick` asking Save As for a path (a document
    /// without one): the themed popup and the native dialog in the app,
    /// stand-ins in the checks (T0210).
    pub(crate) fn save_with(
        &mut self,
        tab_manager: &mut TabManager,
        plugins: &PluginManager,
        theme_bg: (u8, u8, u8),
        mut ask: impl FnMut(SaveQuestion, &str) -> bool,
        pick: impl FnOnce(Option<&str>, &str, (u8, u8, u8)) -> Option<String>,
    ) -> Vec<FileAction> {
        let (file_path, text, format, doc_id, partial_info, display_name, disk) = {
            if let Some(doc) = tab_manager.active_doc() {
                let text = match disk_text(doc) {
                    Ok(text) => text,
                    Err(refusal) => return vec![refusal],
                };
                (
                    doc.file_path.clone(),
                    text,
                    doc.disk_format(),
                    doc.id.0,
                    doc.partial_info.clone(),
                    doc.display_name.clone(),
                    doc.disk.clone(),
                )
            } else {
                return vec![];
            }
        };

        if let Some(ref path) = file_path {
            if let Some(refusal) = not_a_file_refusal(path) {
                return vec![refusal];
            }
            // Bytes shown as U+FFFD are written as U+FFFD only if the user
            // says so, before the plugins see the text (T0210).
            if let Some(question) = not_utf8_question(format, &text, path, false)
                && !ask(SaveQuestion::NotUtf8, &question)
            {
                return vec![];
            }
            // Call plugin hook - plugins can modify content before save
            let hook_result = plugins.call_save_hook(path.clone(), text.clone());
            // A changed part cannot be told from the whole file, which would
            // damage the file in the part's place: not used (T0267).
            let mut left_out = false;
            let text_to_save = match hook_result.modified_content {
                Some(changed) if matches!(partial_info, PartialFileInfo::Full) => changed,
                Some(changed) => {
                    left_out = changed != text;
                    text
                }
                None => text,
            };
            // A plugin may just have renamed a folder above it (T0258).
            let moved = plugins.moved_path(path);
            let path = moved.as_ref().unwrap_or(path);

            let save_result = match &partial_info {
                // In the file's encoding (T0221): a character it cannot
                // hold refuses the save, nothing is written.
                PartialFileInfo::Full => match disk_bytes(format, &text_to_save, &display_name) {
                    Ok(bytes) => {
                        if let Err(refused) = may_replace(path, &disk, &mut ask) {
                            not_replaced(tab_manager);
                            return refused;
                        }
                        write_whole(std::path::Path::new(path), &bytes)
                            .map(|disk| (None, disk))
                            .map_err(|e| (e.left, format!("Error saving file: {}", e.error)))
                    }
                    Err(refusal) => return vec![refusal],
                },
                PartialFileInfo::Part(part) => {
                    let file = std::path::Path::new(path);
                    match save_partial(file, &text_to_save, part) {
                        Ok(part) => Ok((Some(part), DiskState::stat(file))),
                        Err(e @ PartSaveError::HalfWritten(_)) => {
                            Err((Some(DiskState::stat(file)), part_not_saved(path, e)))
                        }
                        // Nothing was written, and a part's save looks at
                        // its own bytes, not at the file's state (T0209).
                        Err(e) => return vec![FileAction::ShowError(part_not_saved(path, e))],
                    }
                }
            };

            match save_result {
                Ok((saved_part, disk)) => {
                    let mut failures_changed = false;
                    if let Some(doc) = tab_manager.active_doc_mut() {
                        failures_changed = doc.set_save_failures(hook_result.diagnostics);
                        doc.mark_clean();
                        // What the tab holds is on disk now, in its encoding:
                        // the whole file, or a part's own lines (a part is
                        // never marked: its lines were refused if they were
                        // not UTF-8, T0208). Nothing is left to ask about
                        // (T0210).
                        doc.written_whole();
                        doc.set_disk(disk);
                        // The part now ends where the saved text ends (T0209).
                        if let Some(part) = saved_part {
                            doc.partial_info = PartialFileInfo::Part(part);
                        }
                    }

                    // The preview and the lint hook see line 1 as the editor
                    // holds it: no byte order mark (T0206).
                    let saved = format.without_bom(text_to_save);

                    // Call lint hook after successful save
                    let lint_result = plugins.call_hook(PluginHook::OnDocumentLint {
                        path: path.clone(),
                        content: saved.clone(),
                    });

                    let mut actions = vec![
                        FileAction::UpdateWindowTitle,
                        FileAction::RebuildTabBar,
                        FileAction::UpdatePreviewFile {
                            doc_id,
                            path: path.clone(),
                            text: saved,
                        },
                    ];
                    if failures_changed {
                        actions.push(FileAction::RefreshDiagnostics);
                    }
                    actions.push(FileAction::ProcessLintResult(Box::new(lint_result)));
                    // After the lint plugin's message: the last one stays.
                    if let Some(failed) = hook_result.status_message {
                        actions.push(FileAction::ShowPluginStatus(failed));
                    }
                    // Last: the panel shows a failed hook too. Short, so
                    // that the narrowest window shows it whole.
                    if left_out {
                        actions.push(FileAction::Notice(
                            "Saved without a plugin's change: only a part is open".to_string(),
                        ));
                    }
                    actions
                }
                Err((left, message)) => write_failed(tab_manager, left, message),
            }
        } else {
            self.save_as_with(tab_manager, plugins, theme_bg, ask, pick)
        }
    }

    pub fn file_save_as(
        &mut self,
        tab_manager: &mut TabManager,
        plugins: &PluginManager,
        theme_bg: (u8, u8, u8),
        _tabs_enabled: bool,
    ) -> Vec<FileAction> {
        self.save_as_with(
            tab_manager,
            plugins,
            theme_bg,
            |question, message| ask_unless_the_dialog_did(theme_bg, question, message),
            native_save_dialog,
        )
    }

    /// Save As, with `pick` asking for the path: the native dialog in the
    /// app, a stand-in in the checks (T0205 review: a document that must
    /// not be saved never reaches the dialog).
    fn save_as_with(
        &mut self,
        tab_manager: &mut TabManager,
        plugins: &PluginManager,
        theme_bg: (u8, u8, u8),
        mut ask: impl FnMut(SaveQuestion, &str) -> bool,
        pick: impl FnOnce(Option<&str>, &str, (u8, u8, u8)) -> Option<String>,
    ) -> Vec<FileAction> {
        let (text, format, suggested_name, start_dir, part_of, own, question) = {
            if let Some(doc) = tab_manager.active_doc() {
                let text = match disk_text(doc) {
                    Ok(text) => text,
                    Err(refusal) => return vec![refusal],
                };
                // The file a part was read from (T0209).
                let part_of = match doc.partial_info {
                    PartialFileInfo::Part(_) => doc.file_path.clone(),
                    PartialFileInfo::Full => None,
                };
                // The tab's own file, and what the tab knows of it (T0236).
                let own = doc.file_path.clone().map(|own| (own, doc.disk.clone()));
                let question = not_utf8_question(
                    doc.disk_format(),
                    &text,
                    doc.file_path.as_deref().unwrap_or(&doc.display_name),
                    true,
                );
                (
                    text,
                    doc.disk_format(),
                    doc.suggested_save_name(),
                    save_as_start_dir(
                        doc.file_path.as_deref(),
                        self.last_open_directory.as_deref(),
                    ),
                    part_of,
                    own,
                    question,
                )
            } else {
                return vec![];
            }
        };

        // Asked before the dialog: a cancelled question opens none (T0210).
        if let Some(question) = question
            && !ask(SaveQuestion::NotUtf8, &question)
        {
            return vec![];
        }
        // A character the encoding cannot hold is refused before the
        // dialog too (T0221).
        let bytes = match disk_bytes(format, &text, &suggested_name) {
            Ok(bytes) => bytes,
            Err(refusal) => return vec![refusal],
        };

        // The path is written as the dialog returns it: the suggestion's
        // `.txt` is only prefilled (T0202; Windows' Text filter: see
        // `native_save_dialog`).
        if let Some(path) = pick(start_dir.as_deref(), &suggested_name, theme_bg) {
            if let Some(refusal) = not_a_file_refusal(&path) {
                return vec![refusal];
            }
            // A part saved as the file it was read from would replace the
            // whole file with its lines: refused, nothing written (T0209).
            // So is one that cannot be told apart from it (T0215).
            if let Some(own) = part_of {
                match same_file(std::path::Path::new(&own), std::path::Path::new(&path)) {
                    Ok(false) => {}
                    Ok(true) => {
                        return vec![FileAction::ShowError(part_not_saved_over_its_file(&own))];
                    }
                    Err(_) => {
                        return vec![FileAction::ShowError(part_not_saved_over_unknown(&path))];
                    }
                }
            }
            if let Some(parent) = dialog_parent(&path) {
                self.last_open_directory = Some(parent);
            }
            // One question at most: that the tab's own file changed since it
            // was read (T0236), else that a file is there (T0251).
            let own = own.filter(|(own, _)| {
                *own == path
                    || same_file(std::path::Path::new(own), std::path::Path::new(&path))
                        .unwrap_or(false)
            });
            let mut asked = false;
            if let Some((_, disk)) = &own
                && let Err(refused) = may_replace(&path, disk, |question, message| {
                    asked = true;
                    ask(question, message)
                })
            {
                not_replaced(tab_manager);
                return refused;
            }
            if !asked && let Err(refused) = may_replace_existing(&path, &mut ask) {
                return refused;
            }
            match write_whole(std::path::Path::new(&path), &bytes) {
                Ok(disk) => {
                    // The preview and the lint hook see line 1 as the editor
                    // holds it: no byte order mark (T0206).
                    let saved = format.without_bom(text);
                    let mut failures_changed = false;
                    let id = {
                        if let Some(doc) = tab_manager.active_doc_mut() {
                            // Save As calls no save hook.
                            failures_changed = doc.set_save_failures(Vec::new());
                            // The new file is this text, whole: a part's
                            // range was in the file it came from (T0209).
                            doc.partial_info = PartialFileInfo::Full;
                            doc.set_path(path.clone());
                            doc.mark_clean();
                            // The new file holds what the text says (T0210).
                            doc.written_whole();
                            doc.set_disk(disk);
                            Some(doc.id)
                        } else {
                            None
                        }
                    };

                    let mut actions = vec![FileAction::RememberRecent(path.clone())];
                    if let Some(id) = id {
                        actions.push(FileAction::DetectAndHighlight(id, path.clone()));
                        actions.push(FileAction::BindHighlightData(id));
                        actions.push(FileAction::UpdatePreviewFile {
                            doc_id: id.0,
                            path: path.clone(),
                            text: saved.clone(),
                        });
                    }
                    actions.push(FileAction::UpdateWindowTitle);
                    actions.push(FileAction::RebuildTabBar);
                    actions.push(FileAction::UpdateMenusForFileType);
                    if failures_changed {
                        actions.push(FileAction::RefreshDiagnostics);
                    }

                    // Call lint hook after successful save
                    let lint_result = plugins.call_hook(PluginHook::OnDocumentLint {
                        path,
                        content: saved,
                    });
                    actions.push(FileAction::ProcessLintResult(Box::new(lint_result)));

                    actions
                }
                Err(e) => {
                    let message = format!("Error saving file: {}", e.error);
                    if own.is_some() {
                        write_failed(tab_manager, e.left, message)
                    } else {
                        // Another file: the tab's own is as it was.
                        vec![FileAction::ShowError(message)]
                    }
                }
            }
        } else {
            vec![]
        }
    }

    /// Reload a single document from disk: a whole file, or a part opened
    /// again as it is now, its same lines (T0209), unless they are now
    /// longer than `max_bytes`, the editable limit (T0211).
    pub fn reload_file(
        &self,
        doc_id: DocumentId,
        tab_manager: &mut TabManager,
        max_bytes: u64,
    ) -> Vec<FileAction> {
        self.read_again(doc_id, tab_manager, max_bytes, None)
    }

    /// File > Reopen with Encoding (T0221): read the active document's
    /// file again in `encoding`, whatever its byte order mark says. A tab
    /// with unsaved changes asks first (`ask`, `true` to discard them); a
    /// part of a file (a tail, a line range) is refused, its save writes
    /// only the bytes it was read from; an untitled tab has no file.
    pub fn reopen_with_encoding(
        &self,
        encoding: TextEncoding,
        tab_manager: &mut TabManager,
        max_bytes: u64,
        ask: impl FnOnce(&str) -> bool,
    ) -> Vec<FileAction> {
        let Some(doc) = tab_manager.active_doc() else {
            return vec![];
        };
        if doc.file_path.is_none() {
            return vec![FileAction::ShowError(
                "This tab has no file yet: there is nothing to reopen.".to_string(),
            )];
        }
        if let PartialFileInfo::Part(_) = doc.partial_info {
            return vec![FileAction::ShowError(PART_ENCODING_REFUSAL.to_string())];
        }
        let id = doc.id;
        if doc.is_dirty()
            && !ask(&format!(
                "'{}' has unsaved changes. Reopening it in {} discards them.\n\nReopen anyway?",
                doc.display_name,
                encoding.label()
            ))
        {
            return vec![];
        }
        self.read_again(id, tab_manager, max_bytes, Some(encoding))
    }

    /// File > Save with Encoding (T0221): save the active document in
    /// `target`'s encoding, with its byte order mark or not (UTF-8 offers
    /// the choice; UTF-16 always has one). Later saves keep it. A save that
    /// is cancelled or refused (a character the encoding cannot hold)
    /// leaves the document's encoding as it was. A part of a file is
    /// refused.
    pub fn save_with_encoding(
        &mut self,
        target: SaveEncoding,
        tab_manager: &mut TabManager,
        plugins: &PluginManager,
        theme_bg: (u8, u8, u8),
    ) -> Vec<FileAction> {
        self.save_with_encoding_with(
            target,
            tab_manager,
            plugins,
            theme_bg,
            |question, message| ask_unless_the_dialog_did(theme_bg, question, message),
            native_save_dialog,
        )
    }

    /// [`FileController::save_with_encoding`], with `ask` and `pick` as in
    /// [`FileController::save_with`].
    pub(crate) fn save_with_encoding_with(
        &mut self,
        target: SaveEncoding,
        tab_manager: &mut TabManager,
        plugins: &PluginManager,
        theme_bg: (u8, u8, u8),
        mut ask: impl FnMut(SaveQuestion, &str) -> bool,
        pick: impl FnOnce(Option<&str>, &str, (u8, u8, u8)) -> Option<String>,
    ) -> Vec<FileAction> {
        let Some(doc) = tab_manager.active_doc_mut() else {
            return vec![];
        };
        if let PartialFileInfo::Part(_) = doc.partial_info {
            return vec![FileAction::ShowError(PART_ENCODING_REFUSAL.to_string())];
        }
        let before = doc.disk_format();
        // Its U+FFFD stand for bytes that were not valid in the encoding it
        // was read in: asked about in that one, before it changes (T0210).
        let question = match disk_text(doc) {
            Ok(text) => not_utf8_question(
                before,
                &text,
                doc.file_path.as_deref().unwrap_or(&doc.display_name),
                doc.file_path.is_none(),
            ),
            Err(refusal) => return vec![refusal],
        };
        if let Some(question) = question
            && !ask(SaveQuestion::NotUtf8, &question)
        {
            return vec![];
        }
        doc.set_encoding(target.encoding, target.bom);
        // Answered above for the encoding it was read in; a changed file is
        // asked about by the save itself (T0236).
        let actions = self.save_with(
            tab_manager,
            plugins,
            theme_bg,
            |question, message| question == SaveQuestion::NotUtf8 || ask(question, message),
            pick,
        );
        let saved = actions
            .iter()
            .any(|a| matches!(a, FileAction::UpdateWindowTitle))
            && !actions
                .iter()
                .any(|a| matches!(a, FileAction::ShowError(_)));
        if !saved && let Some(doc) = tab_manager.active_doc_mut() {
            doc.set_encoding(before.encoding, before.bom);
        }
        actions
    }

    /// Read a document's file again (Reload, and Reopen with Encoding in
    /// `encoding`, T0221). Without `encoding`, a whole file is read in the
    /// one its byte order mark names, else in the document's own.
    fn read_again(
        &self,
        doc_id: DocumentId,
        tab_manager: &mut TabManager,
        max_bytes: u64,
        encoding: Option<TextEncoding>,
    ) -> Vec<FileAction> {
        let (path, part, own) = {
            if let Some(doc) = tab_manager.doc_by_id(doc_id) {
                let path = match doc.file_path.as_ref() {
                    Some(p) => p.clone(),
                    None => return vec![], // untitled
                };
                let part = match &doc.partial_info {
                    PartialFileInfo::Full => None,
                    PartialFileInfo::Part(part) => Some(part.kind),
                };
                (path, part, doc.disk_format().encoding)
            } else {
                return vec![];
            }
        };

        let decode = |bytes: Vec<u8>| match encoding {
            Some(encoding) => FileText::decoded_as(bytes, encoding),
            None => FileText::from_bytes(bytes, own),
        };
        // A refused or failed Reload takes the file's mtime: it is told once
        // per change on disk, not at every focus (T0209, T0213). The tab
        // still knows the file its text is from, so a save asks (T0236).
        // (A failed Reopen with Encoding, the user's own, leaves both: a
        // change on disk it did not load is still noticed.)
        let not_reloaded = |tab_manager: &mut TabManager| {
            if encoding.is_none()
                && let Some(doc) = tab_manager.doc_by_id_mut(doc_id)
            {
                doc.change_told();
            }
        };
        let verb = if encoding.is_some() {
            "reopened"
        } else {
            "reloaded"
        };
        let disk = DiskState::stat(std::path::Path::new(&path));
        let read = match part {
            None => read_whole(std::path::Path::new(&path), max_bytes)
                .map(|bytes| (disk.clone().holding(&bytes), decode(bytes), None)),
            Some(kind) => {
                read_part(std::path::Path::new(&path), kind, max_bytes).map(|(content, part)| {
                    let text = FileText::from_range(content, part.start == 0);
                    (disk, text, Some(part))
                })
            }
        };
        let (disk, text, part) = match read {
            Ok(read) => read,
            Err(e) => {
                not_reloaded(tab_manager);
                // More than the editable limit: the tab keeps the text it
                // had, a part (T0211) or a whole file (T0213).
                if e.kind() == std::io::ErrorKind::FileTooLarge {
                    return vec![FileAction::ShowError(match part {
                        Some(kind) => part_too_large_message(&path, kind, max_bytes, true),
                        None => file_too_large_message(&path, max_bytes, verb),
                    })];
                }
                let no_such_lines =
                    part.and_then(|kind| no_such_lines_message(&path, kind, &e, true));
                return vec![FileAction::ShowError(
                    no_such_lines.unwrap_or_else(|| format!("Error reloading file: {e}")),
                )];
            }
        };
        // Read in another encoding, a whole file can be more text than
        // FerrisPad edits at once (review of #455). (A part was read capped.)
        if part.is_none() && text.exceeds(max_bytes) {
            not_reloaded(tab_manager);
            return vec![FileAction::ShowError(text_too_large_message(
                &path,
                text.format.encoding,
                max_bytes,
                Some(verb),
            ))];
        }

        Self::loaded_again(doc_id, tab_manager, (path, disk), text, part)
    }

    /// Puts `text`, just read from the file at `path`, in its tab again: the
    /// whole file, or this `part` of it. A Reload, and MCP's `show_diff` with
    /// a part open (T0254).
    pub(crate) fn loaded_again(
        doc_id: DocumentId,
        tab_manager: &mut TabManager,
        (path, disk): (String, DiskState),
        text: FileText,
        part: Option<FilePart>,
    ) -> Vec<FileAction> {
        if let Some(doc) = tab_manager.doc_by_id_mut(doc_id) {
            doc.load_text(&text);
            doc.set_disk(disk);
            // With its name: the lines there are now (T0215).
            if let Some(part) = part {
                doc.set_part(part);
            }
        }

        let mut actions = vec![
            FileAction::DetectAndHighlight(doc_id, path.clone()),
            FileAction::RebuildTabBar,
            FileAction::UpdateWindowTitle,
        ];
        if tab_manager.active_id() == Some(doc_id) {
            actions.push(FileAction::RefreshDiagnostics);
        }
        actions.extend(format_notice(text.format, &path));

        let content = text.text;
        if content.len() > DEFERRED_THRESHOLD {
            actions.push(FileAction::DeferOpenHooks { path, content });
        } else {
            actions.push(FileAction::RunOpenHooks { path, content });
        }
        actions
    }

    /// Reload all file-backed documents from disk.
    pub fn reload_all_files(
        &self,
        tab_manager: &mut TabManager,
        max_bytes: u64,
    ) -> Vec<FileAction> {
        let ids: Vec<DocumentId> = tab_manager
            .documents()
            .iter()
            .filter(|d| d.file_path.is_some())
            .map(|d| d.id)
            .collect();

        let mut all_actions = Vec::new();
        for id in ids {
            all_actions.extend(self.reload_file(id, tab_manager, max_bytes));
        }
        all_actions
    }

    /// Check which open documents have been modified or deleted externally.
    ///
    /// An edited part whose own bytes are still on disk (a log that only
    /// grew after it) is not reported: its save is safe, so it takes the
    /// new mtime without a prompt (T0209). So does an edited whole file
    /// that was only touched (T0236).
    pub fn check_external_modifications(
        tab_manager: &mut TabManager,
    ) -> Vec<(DocumentId, String, bool, ExternalChange)> {
        let mut modified = Vec::new();
        let mut settled = Vec::new();
        for doc in tab_manager.documents() {
            let path = match doc.file_path.as_ref() {
                Some(p) => p,
                None => continue,
            };
            let current = fs::metadata(path).and_then(|m| m.modified());
            // No time: no file yet, or a deletion the user was told of. The
            // file that is back is looked at like a changed one (T0261).
            if doc.disk_mtime.is_none() && (doc.disk == DiskState::NoFile || current.is_err()) {
                continue;
            }
            // Still out of reach: told already, until it is back (T0213).
            let out_of_reach =
                matches!(&current, Err(e) if e.kind() != std::io::ErrorKind::NotFound);
            if !out_of_reach {
                doc.unreachable_told.set(false);
            } else if doc.unreachable_told.get() {
                continue;
            }
            match current {
                Ok(current_mtime) if Some(current_mtime) != doc.disk_mtime => {
                    let file = std::path::Path::new(path);
                    if doc.is_dirty()
                        && match &doc.partial_info {
                            PartialFileInfo::Part(part) => part_on_disk(file, part),
                            PartialFileInfo::Full => doc.disk.changed(file).map(|c| !c),
                        }
                        .unwrap_or(false)
                    {
                        settled.push((doc.id, current_mtime));
                        continue;
                    }
                    modified.push((
                        doc.id,
                        path.clone(),
                        doc.is_dirty(),
                        ExternalChange::Modified,
                    ));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    modified.push((
                        doc.id,
                        path.clone(),
                        doc.is_dirty(),
                        ExternalChange::Deleted,
                    ));
                }
                Err(_) => {
                    // Other I/O error (permissions, etc.) — treat as modified
                    modified.push((
                        doc.id,
                        path.clone(),
                        doc.is_dirty(),
                        ExternalChange::Modified,
                    ));
                }
                _ => {} // unchanged
            }
        }
        for (id, mtime) in settled {
            if let Some(doc) = tab_manager.doc_by_id_mut(id) {
                doc.disk_mtime = Some(mtime);
            }
        }
        modified
    }

    /// Update the preview HTML file if the saved file is markdown.
    pub fn update_preview_file(
        preview: &mut PreviewController,
        dark_mode: bool,
        doc_id: u64,
        path: &str,
        text: &str,
    ) {
        if !PreviewController::is_markdown_file(Some(path)) {
            return;
        }

        let raw_html = PreviewController::render_markdown(text);
        let base_dir = std::path::Path::new(path).parent();
        let wrapped = wrap_html_for_preview(&raw_html, dark_mode, base_dir);

        let _ = preview.write_html(Some(path), doc_id, &wrapped);
    }

    // ===== Internal helpers =====

    /// Open file content that has already been read, from `disk`.
    fn open_file_content(
        &self,
        path: String,
        text: FileText,
        disk: DiskState,
        tab_manager: &mut TabManager,
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        if tabs_enabled {
            if let Some(existing_id) = tab_manager.find_file(&path, None) {
                return vec![
                    FileAction::SwitchToDocument(existing_id),
                    FileAction::RebuildTabBar,
                ];
            }
            // Close empty Untitled tab if it's the only one
            let empty_untitled = tab_manager.lone_empty_untitled();
            let id = tab_manager.add_from_file(path.clone(), &text);
            if let Some(doc) = tab_manager.doc_by_id_mut(id) {
                doc.set_disk(disk);
            }
            if let Some(untitled_id) = empty_untitled {
                tab_manager.remove(untitled_id);
            }

            let mut actions = vec![
                FileAction::DetectAndHighlight(id, path.clone()),
                FileAction::SwitchToDocument(id),
                FileAction::RebuildTabBar,
            ];
            actions.extend(format_notice(text.format, &path));

            let content = text.text;
            if content.len() > DEFERRED_THRESHOLD {
                actions.push(FileAction::DeferOpenHooks { path, content });
            } else {
                actions.push(FileAction::RunOpenHooks { path, content });
            }
            actions
        } else {
            if let Some(doc) = replace_active(tab_manager, cleared) {
                doc.load_text(&text);
                doc.set_path(path.clone());
                doc.set_disk(disk);
            }
            let mut actions = Vec::new();
            if let Some(id) = tab_manager.active_id() {
                actions.push(FileAction::DetectAndHighlight(id, path.clone()));
            }
            actions.push(FileAction::UpdateWindowTitle);
            actions.push(FileAction::UpdateMenusForFileType);
            actions.push(FileAction::RefreshDiagnostics);
            actions.extend(format_notice(text.format, &path));

            let content = text.text;

            if content.len() > DEFERRED_THRESHOLD {
                actions.push(FileAction::DeferOpenHooks { path, content });
            } else {
                actions.push(FileAction::RunOpenHooks { path, content });
            }
            actions
        }
    }

    /// Open large file from a pre-populated TextBuffer (memory-optimized).
    /// Skips plugins and syntax highlighting.
    fn open_large_file_buffer(
        &self,
        path: String,
        buffer: fltk::text::TextBuffer,
        (format, disk): (DiskFormat, DiskState),
        tab_manager: &mut TabManager,
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        // The streaming load already left the byte order mark out and showed
        // each NUL as U+00A4 (T0205, T0206).
        let notice = format_notice(format, &path);
        if tabs_enabled {
            if let Some(existing_id) = tab_manager.find_file(&path, None) {
                return vec![
                    FileAction::SwitchToDocument(existing_id),
                    FileAction::RebuildTabBar,
                ];
            }
            // Close empty Untitled tab if it's the only one
            let empty_untitled = tab_manager.lone_empty_untitled();
            let id = tab_manager.add_from_buffer(path.clone(), buffer, true, format);
            if let Some(doc) = tab_manager.doc_by_id_mut(id) {
                doc.set_disk(disk);
            }
            if let Some(untitled_id) = empty_untitled {
                tab_manager.remove(untitled_id);
            }
            let mut actions = vec![FileAction::SwitchToDocument(id), FileAction::RebuildTabBar];
            actions.extend(notice);
            actions
        } else {
            if let Some(doc) = replace_active(tab_manager, cleared) {
                doc.load_text(&FileText {
                    text: buffer_text_no_leak(&buffer),
                    format,
                });
                doc.set_disk(disk);
                doc.set_path(path);
            }
            let mut actions = vec![
                FileAction::UpdateWindowTitle,
                FileAction::RefreshDiagnostics,
            ];
            actions.extend(notice);
            actions
        }
    }

    /// Open Tail and Open Lines, after the File Too Large dialog: `kind`'s
    /// lines of `path` in a tab, or the message that says why not.
    fn open_part(
        &self,
        path: String,
        kind: PartKind,
        max_bytes: u64,
        tab_manager: &mut TabManager,
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        match read_part(std::path::Path::new(&path), kind, max_bytes) {
            Ok((content, part)) => {
                self.open_part_content(path, content, part, tab_manager, tabs_enabled, cleared)
            }
            Err(e) if e.kind() == std::io::ErrorKind::FileTooLarge => {
                vec![FileAction::ShowError(part_too_large_message(
                    &path, kind, max_bytes, false,
                ))]
            }
            Err(e) => {
                let what = match kind {
                    PartKind::Tail { .. } => "tail",
                    PartKind::Lines { .. } => "chunk",
                };
                vec![FileAction::ShowError(
                    no_such_lines_message(&path, kind, &e, false)
                        .unwrap_or_else(|| format!("Failed to read file {what}: {e}")),
                )]
            }
        }
    }

    /// Open a part of a file (a tail, lines, a viewer page) in a tab:
    /// `content` is the text of the part's bytes, `part` records where they
    /// were read and how to read them again (T0209).
    fn open_part_content(
        &self,
        path: String,
        content: String,
        part: FilePart,
        tab_manager: &mut TabManager,
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        // Only a range that starts at byte 0 can hold the byte order mark.
        let text = FileText::from_range(content, part.start == 0);
        // The focus check compares it, so a part changed on disk is reloaded
        // or prompted about like a whole file (it had none, and was skipped).
        let disk = DiskState::stat(std::path::Path::new(&path));

        let mut actions = if tabs_enabled {
            if let Some(existing_id) = tab_manager.find_file(&path, Some(&part)) {
                return vec![
                    FileAction::SwitchToDocument(existing_id),
                    FileAction::RebuildTabBar,
                ];
            }
            let empty_untitled = tab_manager.lone_empty_untitled();

            let id = tab_manager.add_from_file(path.clone(), &text);
            if let Some(untitled_id) = empty_untitled {
                tab_manager.remove(untitled_id);
            }

            if let Some(doc) = tab_manager.doc_by_id_mut(id) {
                doc.set_part(part);
                doc.set_disk(disk);
            }
            vec![FileAction::SwitchToDocument(id), FileAction::RebuildTabBar]
        } else {
            if let Some(doc) = replace_active(tab_manager, cleared) {
                doc.load_text(&text);
                doc.file_path = Some(path.clone());
                doc.set_part(part);
                doc.set_disk(disk);
            }
            vec![
                FileAction::UpdateWindowTitle,
                FileAction::RefreshDiagnostics,
            ]
        };
        actions.extend(format_notice(text.format, &path));
        actions.push(FileAction::DeferOpenHooks {
            path,
            content: text.text,
        });
        actions
    }
}

/// What the user is told when a part of `path` was not saved (T0209).
fn part_not_saved(path: &str, error: PartSaveError) -> String {
    let name = std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    match error {
        PartSaveError::Changed => format!(
            "'{name}' changed on disk where these lines were read from, so nothing was saved.\n\n\
             Use Save As to keep your edit in another file, or File > Reload to open \
             the lines again (your edit will be lost)."
        ),
        PartSaveError::Io(e) if e.kind() == std::io::ErrorKind::NotFound => format!(
            "'{name}' no longer exists, so nothing was saved.\n\n\
             Use Save As to keep your edit in another file."
        ),
        PartSaveError::Io(e) | PartSaveError::HalfWritten(e) => {
            format!("Error saving file: {}", e)
        }
    }
}

/// What the user is told when a part's Save As names the file the part
/// was read from (T0209).
fn part_not_saved_over_its_file(path: &str) -> String {
    let name = std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    format!(
        "'{name}' is the file these lines were read from: saving them as \
         '{name}' would replace the whole file with them, so nothing was saved.\n\n\
         Choose another name to keep your edit in another file."
    )
}

/// What the user is told when a part's Save As names a file that could not
/// be compared with the one the part was read from (T0215).
fn part_not_saved_over_unknown(path: &str) -> String {
    let name = crate::app::services::text_ops::extract_filename(path);
    format!(
        "FerrisPad could not check whether '{name}' is the file these lines were read from, \
         so nothing was saved.\n\nChoose another name to keep your edit in another file."
    )
}

/// What a path given on the command line resolves to.
#[derive(Debug, PartialEq, Eq)]
pub enum CliOpenTarget {
    /// An existing regular file: open it as usual.
    Open(String),
    /// The file does not exist yet but its folder does: start a new, empty
    /// document bound to this path (the parent is canonicalized).
    NewFile(String),
    /// Refuse the path; the string is the message shown to the user.
    Invalid(String),
}

/// Decide how to open a path that came from the command line.
///
/// The path is untrusted input, so this fails closed: an existing path must
/// be a regular file (symlinks are followed, dangling ones are refused); a
/// missing path is only accepted when its parent canonicalizes to an existing
/// directory. Nothing is created on disk here, and directories never are.
pub fn resolve_cli_open_target(path: &str) -> CliOpenTarget {
    let path_ref = std::path::Path::new(path);
    match fs::symlink_metadata(path_ref) {
        Ok(_) => {
            // Follow symlinks: the target must be a regular file.
            return match fs::metadata(path_ref) {
                Ok(meta) if meta.is_file() => CliOpenTarget::Open(path.to_string()),
                _ => CliOpenTarget::Invalid(format!(
                    "Cannot open '{}': it is not a regular file.",
                    path
                )),
            };
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return CliOpenTarget::Invalid(format!("Cannot open '{}': {}", path, e)),
    }

    // `file_name()` is None for paths ending in `..` or a root.
    let Some(file_name) = path_ref.file_name() else {
        return CliOpenTarget::Invalid(format!("Cannot open '{}': not a file path.", path));
    };
    let parent = match path_ref.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => std::path::Path::new("."),
    };
    let canonical_parent = match fs::canonicalize(parent) {
        Ok(p) if p.is_dir() => p,
        _ => {
            return CliOpenTarget::Invalid(format!(
                "Cannot create '{}': the folder '{}' does not exist.",
                path,
                parent.display()
            ));
        }
    };

    let new_path = strip_verbatim_prefix(canonical_parent.join(file_name));
    // Re-check after canonicalization: the resolved path must still be free.
    if fs::symlink_metadata(&new_path).is_ok() {
        return CliOpenTarget::Invalid(format!(
            "Cannot create '{}': the path already exists.",
            path
        ));
    }
    match new_path.to_str() {
        Some(s) => CliOpenTarget::NewFile(s.to_string()),
        None => CliOpenTarget::Invalid(format!("Cannot create '{}': the path is not UTF-8.", path)),
    }
}

/// `fs::canonicalize` returns `\\?\C:\...` on Windows; keep the plain drive
/// form so titles and saved sessions show the usual path.
#[cfg(windows)]
fn strip_verbatim_prefix(p: std::path::PathBuf) -> std::path::PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => std::path::PathBuf::from(rest),
        _ => p,
    }
}

#[cfg(not(windows))]
fn strip_verbatim_prefix(p: std::path::PathBuf) -> std::path::PathBuf {
    p
}

/// With tabs off there is one document, and New or Open replace it (T0138).
/// These build documents (FLTK text buffers), so they run on the main
/// thread from `tests/fltk_main_thread.rs` (T0089); not public API.
#[doc(hidden)]
pub mod main_thread_checks {
    use super::*;
    use crate::app::domain::messages::Message;
    use std::cell::Cell;

    /// The question a save of a file that was all UTF-8 must never put
    /// (T0210): it fails the check that reaches it.
    pub(crate) fn never_asked(_: SaveQuestion, message: &str) -> bool {
        panic!("a save asked when it had no reason to: {message}")
    }

    /// The Save As dialog a save with a path must never open: it fails the
    /// check that reaches it.
    pub(crate) fn never_picked(_: Option<&str>, name: &str, _: (u8, u8, u8)) -> Option<String> {
        panic!("a save opened the Save As dialog for {name}")
    }

    /// File > Save, where a question or a dialog fails the check instead
    /// of opening a modal on the private display, which would wait for a
    /// click that never comes and hang the checks (T0210, ferrispad-a0's
    /// review: a regression in when the save asks must fail, not hang).
    /// The checks never call the real `file_save`.
    pub(crate) fn save_unasked(
        files: &mut FileController,
        tabs: &mut TabManager,
        plugins: &PluginManager,
    ) -> Vec<FileAction> {
        files.save_with(tabs, plugins, (0, 0, 0), never_asked, never_picked)
    }

    /// One untitled document holding "hello", typed and not saved.
    fn dirty_single_document() -> TabManager {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let doc = tabs.active_doc_mut().expect("the untitled document");
        doc.buffer.set_text("hello");
        doc.has_unsaved_changes.set(true);
        tabs
    }

    fn assert_kept(tabs: &TabManager, what: &str) {
        let doc = tabs.active_doc().expect("the document");
        assert_eq!(
            buffer_text_no_leak(&doc.buffer),
            "hello",
            "{what} replaced the unsaved text without asking"
        );
        assert!(doc.is_dirty(), "{what} marked the unsaved text as saved");
    }

    fn settings() -> Rc<RefCell<AppSettings>> {
        Rc::new(RefCell::new(AppSettings::default()))
    }

    /// A folder of this process's own under the system temp dir (`tempfile`
    /// is a dev-dependency, and these checks live in the library).
    fn scratch_dir(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ferrispad-checks-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    /// `actions` is exactly the request to ask about `request` first.
    fn assert_asks(actions: &[FileAction], request: &Replace) {
        assert!(
            matches!(actions, [FileAction::ConfirmReplace(r)] if r == request),
            "expected only ConfirmReplace({request:?}), got {} action(s)",
            actions.len()
        );
    }

    fn asks_nothing(actions: &[FileAction]) -> bool {
        !actions
            .iter()
            .any(|a| matches!(a, FileAction::ConfirmReplace(_)))
    }

    pub fn tabs_off_dirty_file_new_keeps_the_text() {
        let mut tabs = dirty_single_document();
        let actions = FileController::default().file_new(&mut tabs, false);
        assert_kept(&tabs, "File → New");
        assert_asks(&actions, &Replace::New);
    }

    pub fn tabs_off_dirty_open_keeps_the_text() {
        let dir = scratch_dir("open");
        let file = dir.join("other.txt");
        std::fs::write(&file, "other").expect("fixture");
        let mut tabs = dirty_single_document();
        let path = file.to_string_lossy().into_owned();
        let mut files = FileController::default();
        let actions = files.open_file(path.clone(), &mut tabs, &settings(), (0, 0, 0), false);
        assert_kept(&tabs, "Opening a file");
        let request = Replace::OpenPath {
            path: path.clone(),
            remember: true,
        };
        assert_asks(&actions, &request);
        // An agent's open (MCP) asks too, and stays out of the recent files.
        assert_asks(
            &FileController::without_recent(actions),
            &Replace::OpenPath {
                path: path.clone(),
                remember: false,
            },
        );

        // After Save or Discard, the open runs and is remembered as recent.
        let done = files.replace_with_consent(request, &mut tabs, &settings(), (0, 0, 0), false);
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_dir(&dir);
        let doc = tabs.active_doc().expect("the document");
        assert_eq!(buffer_text_no_leak(&doc.buffer), "other");
        assert!(!doc.is_dirty());
        assert_eq!(doc.file_path.as_deref(), Some(path.as_str()));
        assert!(
            done.iter()
                .any(|a| matches!(a, FileAction::RememberRecent(p) if *p == path))
        );
    }

    pub fn tabs_off_dirty_cli_new_file_keeps_the_text() {
        let dir = scratch_dir("cli");
        let missing = dir.join("new.txt");
        let mut tabs = dirty_single_document();
        let path = missing.to_string_lossy().into_owned();
        let actions = FileController::default().open_cli_path(
            path.clone(),
            &mut tabs,
            &settings(),
            (0, 0, 0),
            false,
        );
        let _ = std::fs::remove_dir(&dir);
        assert_kept(&tabs, "A new file from the command line");
        assert_asks(&actions, &Replace::OpenCliPath(path));
    }

    /// File → Open asks before the file dialog: the request is the dialog
    /// itself, and nothing is shown until the answer.
    pub fn tabs_off_dirty_file_open_asks_before_the_dialog() {
        let mut tabs = dirty_single_document();
        let actions = FileController::default().file_open(&mut tabs, &settings(), (0, 0, 0), false);
        assert_kept(&tabs, "File → Open");
        assert_asks(&actions, &Replace::OpenDialog);
    }

    /// After the user's Discard, File → New empties the document.
    pub fn tabs_off_dirty_new_after_consent_empties_it() {
        let mut tabs = dirty_single_document();
        let _ = FileController::default().replace_with_consent(
            Replace::New,
            &mut tabs,
            &settings(),
            (0, 0, 0),
            false,
        );
        let doc = tabs.active_doc().expect("the document");
        assert_eq!(buffer_text_no_leak(&doc.buffer), "");
        assert!(!doc.is_dirty());
    }

    /// T0231: with tabs off, New reuses the one document, but not its
    /// reading order.
    pub fn reading_order_does_not_pass_to_a_new_document() {
        use crate::app::domain::reading_order::ReadingOrder;
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        tabs.active_doc_mut().expect("a document").reading_order = ReadingOrder::RightToLeft;
        FileController::default().file_new(&mut tabs, false);
        let order = tabs.active_doc().expect("a document").reading_order;
        assert_eq!(order, ReadingOrder::LeftToRight);
    }

    /// With tabs on nothing is replaced: New adds a tab without asking.
    pub fn tabs_on_dirty_file_new_adds_a_tab() {
        let mut tabs = dirty_single_document();
        let actions = FileController::default().file_new(&mut tabs, true);
        assert_eq!(tabs.count(), 2);
        assert!(asks_nothing(&actions));
    }

    pub fn tabs_off_clean_document_is_replaced_at_once() {
        let mut tabs = dirty_single_document();
        tabs.active_doc().expect("doc").mark_clean();
        let actions = FileController::default().file_new(&mut tabs, false);
        let doc = tabs.active_doc().expect("the document");
        assert_eq!(
            buffer_text_no_leak(&doc.buffer),
            "",
            "File → New on a saved text"
        );
        assert!(asks_nothing(&actions));
    }

    /// The reporter's file in issue #420: UTF-8 text with one NUL byte
    /// after `Port: 64839` (T0205).
    pub const NUL_FILE: &[u8] = b"Port: 64839\0 [after NUL]\r\nThis line should be visible.\r\n";

    /// `NUL_FILE` written to a fresh file in a scratch folder.
    fn nul_file(name: &str) -> (std::path::PathBuf, String) {
        let dir = scratch_dir(name);
        let file = dir.join("test_file.txt");
        std::fs::write(&file, NUL_FILE).expect("fixture");
        let path = file.to_string_lossy().into_owned();
        (dir, path)
    }

    /// `NUL_FILE` as the editor shows it: the NUL as U+FFFD.
    pub const NUL_FILE_SHOWN: &str =
        "Port: 64839\u{FFFD} [after NUL]\r\nThis line should be visible.\r\n";

    /// The text after the NUL is in the active document's buffer, the NUL
    /// shows as U+FFFD, and the document is marked so it is never saved.
    fn assert_whole(tabs: &TabManager, what: &str) {
        assert_whole_as(tabs, what, '\u{FFFD}');
    }

    /// `assert_whole`, with the NUL shown as `placeholder`.
    fn assert_whole_as(tabs: &TabManager, what: &str, placeholder: char) {
        let doc = tabs.active_doc().expect("the document");
        let text = buffer_text_no_leak(&doc.buffer);
        assert!(
            text.contains(" [after NUL]") && text.contains("This line should be visible."),
            "{what}: the buffer stops at the NUL: {text:?}"
        );
        assert_eq!(
            text,
            NUL_FILE_SHOWN.replace('\u{FFFD}', placeholder.encode_utf8(&mut [0; 4])),
            "{what}: the NUL is not shown as {placeholder}"
        );
        assert_eq!(
            doc.nul_bytes(),
            NulBytes::Shown(placeholder),
            "{what}: the document does not know its NUL placeholder"
        );
        assert!(
            !doc.is_dirty(),
            "{what}: a fresh load shows unsaved changes"
        );
    }

    /// `actions` tell the user once that the file holds NUL bytes.
    fn assert_noticed(actions: &[FileAction], what: &str) {
        let notices = actions
            .iter()
            .filter(|a| matches!(a, FileAction::Notice(m) if m.contains("NUL bytes") && m.contains("kept when you save")))
            .count();
        assert_eq!(notices, 1, "{what}: expected one NUL notice");
    }

    /// T0205, red first: opening a file with a NUL byte shows all of it,
    /// with tabs on and with tabs off.
    pub fn a_file_with_a_nul_byte_loads_whole() {
        for tabs_enabled in [true, false] {
            let (dir, path) = nul_file(&format!("nul-open-{tabs_enabled}"));
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let actions = FileController::default().open_file(
                path,
                &mut tabs,
                &settings(),
                (0, 0, 0),
                tabs_enabled,
            );
            let _ = std::fs::remove_dir_all(&dir);
            let what = format!("open, tabs {tabs_enabled}");
            assert_whole(&tabs, &what);
            assert_noticed(&actions, &what);
        }
    }

    /// T0205, review of #422: Save As refuses a file whose NUL bytes have
    /// no safe placeholder before it asks for a path, so the file dialog
    /// never opens and nothing is written. A file without NUL bytes, even
    /// one that holds a real U+FFFD, goes on to the dialog and is saved as
    /// before.
    pub fn save_as_never_asks_for_a_path_without_a_safe_placeholder() {
        let both = "a\0b\u{FFFD}c\u{A4}d\n".as_bytes();
        let (dir, path, mut tabs, mut files, _) = open_bytes("nul-save-as", both);
        let target = dir.join("saved-as.txt");
        let target_str = target.to_string_lossy().into_owned();
        let plugins = PluginManager::new(false);
        type_x(&tabs);

        let asked = Cell::new(false);
        let actions = files.save_as_with(&mut tabs, &plugins, (0, 0, 0), never_asked, |_, _, _| {
            asked.set(true);
            Some(target_str.clone())
        });
        let on_disk = std::fs::read(&path).expect("the file is still there");
        let written = target.exists();

        // The control: a plain document goes to the picker and is written.
        tabs.add_from_file(
            "plain.txt".into(),
            &FileText::from_file("a\u{FFFD}b".into()),
        );
        let plain_asked = Cell::new(false);
        files.save_as_with(&mut tabs, &plugins, (0, 0, 0), never_asked, |_, _, _| {
            plain_asked.set(true);
            Some(target_str.clone())
        });
        let plain_written = std::fs::read_to_string(&target).ok();
        let _ = std::fs::remove_dir_all(&dir);

        assert!(
            !asked.get(),
            "Save As asked for a path for a file with no safe NUL placeholder"
        );
        assert!(
            !written,
            "Save As wrote a file with no safe NUL placeholder"
        );
        assert_eq!(on_disk, both, "Save As changed the file on disk");
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, FileAction::ShowError(m) if m.contains("NUL bytes"))),
            "Save As wrote nothing but did not say why"
        );
        assert!(plain_asked.get(), "Save As did not ask for a plain file");
        assert_eq!(
            plain_written.as_deref(),
            Some("a\u{FFFD}b"),
            "a plain file was not saved"
        );
    }

    /// T0205, red first: reloading the file from disk shows all of it too.
    pub fn reloading_a_nul_file_loads_whole() {
        let (dir, path) = nul_file("nul-reload");
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        let files = FileController::default();
        let id = tabs.add_from_file(path.clone(), &FileText::from_file("stale text".into()));
        let actions = files.reload_file(id, &mut tabs, u64::MAX);
        assert_whole(&tabs, "reload");
        assert_noticed(&actions, "reload");

        // Reloaded again once the NUL is gone, it is an ordinary file.
        std::fs::write(&path, "no NUL now\n").expect("fixture");
        let actions = files.reload_file(id, &mut tabs, u64::MAX);
        let _ = std::fs::remove_dir_all(&dir);
        let doc = tabs.active_doc().expect("the document");
        assert_eq!(buffer_text_no_leak(&doc.buffer), "no NUL now\n");
        assert_eq!(doc.nul_bytes(), NulBytes::None, "the mark outlived the NUL");
        assert!(!actions.iter().any(|a| matches!(a, FileAction::Notice(_))));
    }

    /// T0205, review of #422: the streaming load of a large file shows each
    /// NUL as U+00A4, and the document it gives, with tabs on and off, knows
    /// it, is noticed once, and saves its NUL bytes back.
    pub fn a_large_nul_file_streams_whole_and_saves_its_nul_bytes() {
        let (dir, path) = nul_file("nul-stream");
        let loaded = load_to_buffer_with_progress(
            std::path::Path::new(&path),
            NUL_FILE.len() as u64,
            u64::MAX,
            (0, 0, 0),
        );
        let StreamLoadResult::Success { buffer, format } = loaded else {
            panic!("the streaming load failed");
        };
        let shown = NUL_FILE_SHOWN.replace('\u{FFFD}', "\u{A4}");
        assert_eq!(
            buffer_text_no_leak(&buffer),
            shown,
            "the streaming load did not show the NUL as U+00A4"
        );
        assert_eq!(
            format.nul,
            NulBytes::Shown('\u{A4}'),
            "the streaming load lost the mark"
        );
        let mut expected = b"x".to_vec();
        expected.extend_from_slice(NUL_FILE);

        for tabs_enabled in [true, false] {
            let what = format!("large file, tabs {tabs_enabled}");
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let mut files = FileController::default();
            std::fs::write(&path, NUL_FILE).expect("fixture");
            let streamed = fltk::text::TextBuffer::default();
            streamed.clone().set_text(&shown);
            let actions = files.open_large_file_buffer(
                path.clone(),
                streamed,
                (
                    DiskFormat {
                        bom: false,
                        nul: NulBytes::Shown('\u{A4}'),
                        ..DiskFormat::default()
                    },
                    DiskState::stat(std::path::Path::new(&path)),
                ),
                &mut tabs,
                tabs_enabled,
                &Cleared(()),
            );
            assert_whole_as(&tabs, &what, '\u{A4}');
            assert_noticed(&actions, &what);
            type_x(&tabs);
            save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
            let on_disk = std::fs::read(&path).expect("the file is still there");
            assert_eq!(
                on_disk, expected,
                "{what}: Save did not write the NUL byte back"
            );
        }

        // A large file without NUL bytes streams as an ordinary file, even
        // with a real U+00A4 in it: that character is saved as itself, never
        // as a NUL byte (review of 5b39d11).
        let plain = "Price: 5\u{A4}, a real \u{FFFD}\r\nno NUL here\r\n";
        std::fs::write(&path, plain).expect("fixture");
        let loaded = load_to_buffer_with_progress(
            std::path::Path::new(&path),
            plain.len() as u64,
            u64::MAX,
            (0, 0, 0),
        );
        let StreamLoadResult::Success { buffer, format } = loaded else {
            panic!("the streaming load failed");
        };
        assert_eq!(buffer_text_no_leak(&buffer), plain);
        assert_eq!(
            format.nul,
            NulBytes::None,
            "a large file without NUL bytes streamed as one with NUL bytes"
        );
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let mut files = FileController::default();
        let actions = files.open_large_file_buffer(
            path.clone(),
            buffer,
            (format, DiskState::stat(std::path::Path::new(&path))),
            &mut tabs,
            true,
            &Cleared(()),
        );
        assert!(
            !actions.iter().any(|a| matches!(a, FileAction::Notice(_))),
            "a large file without NUL bytes was noticed"
        );
        type_x(&tabs);
        save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        let on_disk = std::fs::read(&path).expect("the file is still there");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            String::from_utf8_lossy(&on_disk),
            format!("x{plain}"),
            "a large file without NUL bytes was not saved as it was"
        );
    }

    /// `bytes` written to a fresh file and opened in a new tab, with the
    /// open's actions.
    fn open_bytes(
        name: &str,
        bytes: &[u8],
    ) -> (
        std::path::PathBuf,
        String,
        TabManager,
        FileController,
        Vec<FileAction>,
    ) {
        let dir = scratch_dir(name);
        let file = dir.join("test_file.txt");
        std::fs::write(&file, bytes).expect("fixture");
        let path = file.to_string_lossy().into_owned();
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        let mut files = FileController::default();
        let actions = files.open_file(path.clone(), &mut tabs, &settings(), (0, 0, 0), true);
        (dir, path, tabs, files, actions)
    }

    /// Opens `kind`'s part of the file at `path` as the File Too Large
    /// dialog does (T0209); the part's range.
    fn open_kind(
        files: &mut FileController,
        tabs: &mut TabManager,
        path: &str,
        kind: PartKind,
        tabs_enabled: bool,
    ) -> FilePart {
        let (content, part) =
            read_part(std::path::Path::new(path), kind, u64::MAX).expect("read the part");
        let actions = files.open_part_content(
            path.to_string(),
            content,
            part.clone(),
            tabs,
            tabs_enabled,
            &Cleared(()),
        );
        switch(tabs, &actions);
        part
    }

    /// Types `x` at the start of the active document.
    fn type_x(tabs: &TabManager) {
        tabs.active_doc()
            .expect("the document")
            .buffer
            .clone()
            .insert(0, "x");
    }

    /// T0205, the user's design of 2026-12-15, red first: a file with NUL
    /// bytes is edited and saved like any other, and its NUL bytes are
    /// written back where they were.
    pub fn editing_a_nul_file_saves_its_nul_bytes() {
        let (dir, path, mut tabs, mut files, _) = open_bytes("nul-roundtrip", NUL_FILE);
        type_x(&tabs);
        let actions = save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        let on_disk = std::fs::read(&path).expect("the file is still there");
        let _ = std::fs::remove_dir_all(&dir);
        let mut expected = b"x".to_vec();
        expected.extend_from_slice(NUL_FILE);
        assert_eq!(
            String::from_utf8_lossy(&on_disk),
            String::from_utf8_lossy(&expected),
            "Save did not write the edit with the NUL byte in place"
        );
        assert_eq!(on_disk, expected);
        assert!(
            !actions
                .iter()
                .any(|a| matches!(a, FileAction::ShowError(_))),
            "Save showed an error"
        );
        assert!(
            !tabs.active_doc().expect("the document").is_dirty(),
            "the saved document still shows unsaved changes"
        );
    }

    /// T0205, red first: a file that already holds a real U+FFFD shows its
    /// NUL bytes as U+00A4 instead, and both come back as they were.
    pub fn a_nul_file_with_a_real_replacement_character_round_trips() {
        let bytes = "a\0b\u{FFFD}c\n".as_bytes();
        let (dir, path, mut tabs, mut files, _) = open_bytes("nul-fffd", bytes);
        let shown = buffer_text_no_leak(&tabs.active_doc().expect("the document").buffer);
        type_x(&tabs);
        save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        let on_disk = std::fs::read(&path).expect("the file is still there");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            shown, "a\u{A4}b\u{FFFD}c\n",
            "the NUL is not shown as U+00A4 next to a real U+FFFD"
        );
        assert_eq!(
            String::from_utf8_lossy(&on_disk),
            "xa\0b\u{FFFD}c\n",
            "Save did not write the NUL back and keep the real U+FFFD"
        );
    }

    /// T0205, red first: a file that holds NUL bytes, U+FFFD and U+00A4 has
    /// no safe placeholder: Save says so and writes nothing.
    pub fn a_nul_file_with_both_placeholders_is_never_saved() {
        let bytes = "a\0b\u{FFFD}c\u{A4}d\n".as_bytes();
        let (dir, path, mut tabs, mut files, opened) = open_bytes("nul-both", bytes);
        type_x(&tabs);
        let actions = save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        let on_disk = std::fs::read(&path).expect("the file is still there");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(on_disk, bytes, "Save changed the file on disk");
        assert!(
            actions.iter().any(|a| matches!(
                a,
                FileAction::ShowError(m) if m.contains('\u{FFFD}') && m.contains('\u{A4}')
            )),
            "Save wrote nothing but did not say that both characters are in the file"
        );
        // The open said so too, and never that the NUL bytes are kept
        // (review of 5b39d11).
        let notices: Vec<&String> = opened
            .iter()
            .filter_map(|a| match a {
                FileAction::Notice(m) => Some(m),
                _ => None,
            })
            .collect();
        assert_eq!(
            notices.len(),
            1,
            "the open gave {notices:?}, not one notice"
        );
        assert!(
            notices[0].contains("will not save it") && !notices[0].contains("kept"),
            "the open's notice does not say the file will not be saved: {:?}",
            notices[0]
        );
    }

    /// T0205, red first: Save As writes a file's NUL bytes back too, to
    /// the new path.
    pub fn save_as_writes_the_nul_bytes_back() {
        let (dir, _path, mut tabs, mut files, _) = open_bytes("nul-save-as-new", NUL_FILE);
        let target = dir.join("saved-as.txt");
        let target_str = target.to_string_lossy().into_owned();
        files.save_as_with(
            &mut tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            never_asked,
            |_, _, _| Some(target_str.clone()),
        );
        let written = std::fs::read(&target).ok();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            written.as_deref().map(String::from_utf8_lossy),
            Some(String::from_utf8_lossy(NUL_FILE)),
            "Save As did not write the file with its NUL byte"
        );
    }

    /// T0205, review of #422, red first: with tabs off, File → New after a
    /// file with NUL bytes reuses the same document. The new Untitled holds
    /// none of the file, so nothing of the file's mark may stay on it: it
    /// can be saved.
    pub fn tabs_off_new_after_a_nul_file_can_be_saved() {
        let (dir, path) = nul_file("nul-new");
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let mut files = FileController::default();
        files.open_file(path, &mut tabs, &settings(), (0, 0, 0), false);
        let _ = std::fs::remove_dir_all(&dir);
        assert_whole(&tabs, "open, tabs off");
        let actions = files.file_new(&mut tabs, false);
        assert!(asks_nothing(&actions), "a clean document was asked about");
        let doc = tabs.active_doc().expect("the new document");
        assert_eq!(buffer_text_no_leak(&doc.buffer), "");
        assert!(
            doc.nul_bytes() == NulBytes::None,
            "the new Untitled kept the NUL file's mark"
        );
    }

    /// T0205: a tail or a chunk of a large file goes through the same load,
    /// and its save, which writes that range back into the file, writes its
    /// NUL bytes back too.
    pub fn a_nul_tail_or_chunk_saves_its_nul_bytes() {
        let raw = String::from_utf8(NUL_FILE.to_vec()).expect("UTF-8 fixture");
        for (tabs_enabled, chunk) in [(true, false), (false, false), (true, true), (false, true)] {
            let what = format!("tabs {tabs_enabled}, chunk {chunk}");
            let (dir, path) = nul_file(&format!("nul-part-{tabs_enabled}-{chunk}"));
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let mut files = FileController::default();
            let cleared = Cleared(());
            let kind = if chunk {
                PartKind::Lines { first: 1, last: 2 }
            } else {
                PartKind::Tail { lines: 2 }
            };
            let actions = files.open_part_content(
                path.clone(),
                raw.clone(),
                FilePart::new(0, NUL_FILE, kind),
                &mut tabs,
                tabs_enabled,
                &cleared,
            );
            assert_whole(&tabs, &what);
            assert_noticed(&actions, &what);
            tabs.active_doc()
                .expect("the document")
                .buffer
                .clone()
                .insert(0, "x");
            save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
            let on_disk = std::fs::read(&path).expect("the file is still there");
            let _ = std::fs::remove_dir_all(&dir);
            let mut expected = b"x".to_vec();
            expected.extend_from_slice(NUL_FILE);
            assert_eq!(
                String::from_utf8_lossy(&on_disk),
                String::from_utf8_lossy(&expected),
                "{what}: Save did not write the range back with its NUL byte"
            );
        }
    }

    // ===== T0206: a UTF-8 byte order mark stays at the start =====

    /// The UTF-8 byte order mark.
    pub const BOM: &[u8] = b"\xEF\xBB\xBF";

    /// A file's text after its BOM, CRLF as Windows tools write it.
    pub const BOM_REST: &[u8] = b"Port: 64839\r\nsecond line\r\n";

    /// `rest` with a BOM in front.
    pub fn with_bom(rest: &[u8]) -> Vec<u8> {
        let mut bytes = BOM.to_vec();
        bytes.extend_from_slice(rest);
        bytes
    }

    /// `rest` with an `x` in front.
    pub fn with_x(rest: &[u8]) -> Vec<u8> {
        let mut bytes = b"x".to_vec();
        bytes.extend_from_slice(rest);
        bytes
    }

    /// The active document's text.
    fn active_text(tabs: &TabManager) -> String {
        buffer_text_no_leak(&tabs.active_doc().expect("the document").buffer)
    }

    /// Types `x` at the start of the active document and saves it; the
    /// file's bytes after the save.
    fn type_x_and_save(tabs: &mut TabManager, files: &mut FileController, path: &str) -> Vec<u8> {
        type_x(tabs);
        save_unasked(files, tabs, &PluginManager::new(false));
        std::fs::read(path).expect("the file is still there")
    }

    /// `assert_eq!` on bytes, shown as text when it fails.
    fn assert_bytes(on_disk: &[u8], expected: &[u8], what: &str) {
        assert_eq!(
            String::from_utf8_lossy(on_disk),
            String::from_utf8_lossy(expected),
            "{what}"
        );
        assert_eq!(on_disk, expected, "{what}");
    }

    /// T0206, red first: a file that starts with a BOM opens without it in
    /// the buffer, with tabs on and off, and on reload.
    pub fn a_bom_file_opens_without_the_bom_in_the_buffer() {
        let rest = String::from_utf8(BOM_REST.to_vec()).expect("UTF-8 fixture");
        for tabs_enabled in [true, false] {
            let dir = scratch_dir(&format!("bom-open-{tabs_enabled}"));
            let file = dir.join("bom.txt");
            std::fs::write(&file, with_bom(BOM_REST)).expect("fixture");
            let path = file.to_string_lossy().into_owned();
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let mut files = FileController::default();
            files.open_file(path, &mut tabs, &settings(), (0, 0, 0), tabs_enabled);
            let opened = active_text(&tabs);
            let id = tabs.active_doc().expect("the document").id;
            files.reload_file(id, &mut tabs, u64::MAX);
            let reloaded = active_text(&tabs);
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(
                opened, rest,
                "open, tabs {tabs_enabled}: the BOM is in the buffer"
            );
            assert_eq!(
                reloaded, rest,
                "reload, tabs {tabs_enabled}: the BOM is in the buffer"
            );
        }
    }

    /// T0206, red first: a character typed at the start of a file with a
    /// BOM is saved after the BOM, and a file without one never gets one.
    pub fn typing_at_the_start_of_a_bom_file_saves_after_the_bom() {
        let (dir, path, mut tabs, mut files, _) = open_bytes("bom-type", &with_bom(BOM_REST));
        let on_disk = type_x_and_save(&mut tabs, &mut files, &path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_bytes(
            &on_disk,
            &with_bom(&with_x(BOM_REST)),
            "the typed x is not saved after the BOM",
        );

        let (dir, path, mut tabs, mut files, _) = open_bytes("bom-none", BOM_REST);
        let on_disk = type_x_and_save(&mut tabs, &mut files, &path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_bytes(&on_disk, &with_x(BOM_REST), "a file without a BOM got one");
    }

    /// T0206, red first: Save As keeps the document's BOM in the new file.
    pub fn save_as_keeps_the_bom() {
        let (dir, _path, mut tabs, mut files, _) = open_bytes("bom-save-as", &with_bom(BOM_REST));
        let target = dir.join("saved-as.txt");
        let target_str = target.to_string_lossy().into_owned();
        type_x(&tabs);
        let failure = crate::app::plugins::Diagnostic {
            line: 1,
            column: None,
            message: "no luck".to_string(),
            level: crate::app::plugins::DiagnosticLevel::Error,
            source: "demo".to_string(),
            fix_message: None,
            url: None,
        };
        let doc = tabs.active_doc_mut().expect("the document");
        doc.set_save_failures(vec![failure]);
        let actions = files.save_as_with(
            &mut tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            never_asked,
            |_, _, _| Some(target_str.clone()),
        );
        let written = std::fs::read(&target).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert_bytes(
            &written,
            &with_bom(&with_x(BOM_REST)),
            "Save As did not keep the BOM at the start",
        );
        // Nor does why a plugin failed at the save before it stay (T0271).
        let doc = tabs.active_doc().expect("the document");
        let refreshed = |a: &FileAction| matches!(a, FileAction::RefreshDiagnostics);
        assert!(doc.save_failures.is_empty() && actions.iter().any(refreshed));
    }

    /// A plugin manager with one plugin whose lint hook reports how the
    /// text it was given starts: "bom" for a U+FEFF, "text" otherwise.
    fn bom_reporting_lint_plugin(dir: &std::path::Path) -> PluginManager {
        let plugin_dir = dir.join("plugins").join("bom-report");
        std::fs::create_dir_all(&plugin_dir).expect("plugin dir");
        std::fs::write(
            plugin_dir.join("init.lua"),
            r#"
            return {
                name = "bom-report",
                version = "1.0.0",
                on_document_lint = function(api, path, content)
                    local first = string.byte(content, 1)
                    return { diagnostics = {
                        { line = 1, message = (first == 239) and "bom" or "text" },
                    } }
                end,
            }
            "#,
        )
        .expect("plugin source");
        let mut plugins = PluginManager::new(true);
        plugins.load_plugins(&dir.join("plugins"));
        plugins
    }

    /// The preview text and the lint plugin's report in a save's actions.
    fn preview_and_lint(actions: &[FileAction]) -> (Option<String>, Option<String>) {
        let preview = actions.iter().find_map(|a| match a {
            FileAction::UpdatePreviewFile { text, .. } => Some(text.clone()),
            _ => None,
        });
        let lint = actions.iter().find_map(|a| match a {
            FileAction::ProcessLintResult(result) => {
                result.diagnostics.first().map(|d| d.message.clone())
            }
            _ => None,
        });
        (preview, lint)
    }

    /// T0206, red first (ferrispad-a0's review): after Save and Save As of
    /// a Markdown file with a BOM, the preview and the lint hook get the
    /// text as the editor holds it, without the BOM. With it, the refreshed
    /// preview turned the first heading into a paragraph, and line 1's lint
    /// columns were one off against the buffer.
    pub fn the_preview_and_lint_after_a_save_get_no_bom() {
        const MD: &[u8] = b"# Title\n\ntext\n";
        for save_as in [false, true] {
            let (dir, _path, mut tabs, mut files, _) =
                open_bytes(&format!("bom-preview-{save_as}"), &with_bom(MD));
            let plugins = bom_reporting_lint_plugin(&dir);
            let actions = if save_as {
                let target = dir.join("saved-as.md").to_string_lossy().into_owned();
                files.save_as_with(&mut tabs, &plugins, (0, 0, 0), never_asked, |_, _, _| {
                    Some(target)
                })
            } else {
                save_unasked(&mut files, &mut tabs, &plugins)
            };
            let (preview, lint) = preview_and_lint(&actions);
            let _ = std::fs::remove_dir_all(&dir);
            let what = if save_as { "Save As" } else { "Save" };
            let preview = preview.unwrap_or_else(|| panic!("{what}: no preview update"));
            assert_eq!(
                (preview.as_str(), lint.as_deref()),
                ("# Title\n\ntext\n", Some("text")),
                "{what}: the preview's text, and what the lint hook saw (\"bom\": a U+FEFF)"
            );
            assert!(
                PreviewController::render_markdown(&preview).contains("<h1>Title</h1>"),
                "{what}: the preview does not render the heading"
            );
        }
    }

    /// T0206, a guard (it holds today): a new document has no BOM, also
    /// File → New with tabs off after a file with one.
    pub fn a_new_document_has_no_bom() {
        let dir = scratch_dir("bom-new");
        let file = dir.join("bom.txt");
        std::fs::write(&file, with_bom(BOM_REST)).expect("fixture");
        for tabs_enabled in [true, false] {
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let mut files = FileController::default();
            files.open_file(
                file.to_string_lossy().into_owned(),
                &mut tabs,
                &settings(),
                (0, 0, 0),
                tabs_enabled,
            );
            files.file_new(&mut tabs, tabs_enabled);
            tabs.active_doc()
                .expect("the new document")
                .buffer
                .clone()
                .set_text("new");
            let target = dir.join(format!("new-{tabs_enabled}.txt"));
            let target_str = target.to_string_lossy().into_owned();
            files.save_as_with(
                &mut tabs,
                &PluginManager::new(false),
                (0, 0, 0),
                never_asked,
                |_, _, _| Some(target_str.clone()),
            );
            let written = std::fs::read(&target).unwrap_or_default();
            assert_bytes(
                &written,
                b"new",
                &format!("tabs {tabs_enabled}: a new document was saved with a BOM"),
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T0206: only the first three bytes count. A file that is only a BOM
    /// is an empty text; an empty file stays without one; a second BOM
    /// right after the first, and a U+FEFF inside a line, are text.
    /// Red first for the cases with a BOM; the others are guards.
    pub fn bom_edge_files_round_trip() {
        let cases: [(&str, Vec<u8>, &str, Vec<u8>); 4] = [
            ("only a BOM", BOM.to_vec(), "", with_bom(b"x")),
            ("an empty file", Vec::new(), "", b"x".to_vec()),
            (
                "two BOMs",
                with_bom(&with_bom(b"text\n")),
                "\u{FEFF}text\n",
                with_bom(&with_x(&with_bom(b"text\n"))),
            ),
            (
                "U+FEFF inside a line",
                "a\u{FEFF}b\n".as_bytes().to_vec(),
                "a\u{FEFF}b\n",
                with_x("a\u{FEFF}b\n".as_bytes()),
            ),
        ];
        for (i, (what, bytes, shown, saved)) in cases.into_iter().enumerate() {
            let (dir, path, mut tabs, mut files, _) = open_bytes(&format!("bom-edge-{i}"), &bytes);
            let text = active_text(&tabs);
            let on_disk = type_x_and_save(&mut tabs, &mut files, &path);
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(text, shown, "{what}: the buffer");
            assert_bytes(&on_disk, &saved, &format!("{what}: the saved bytes"));
        }
    }

    /// T0206, red first: a reload follows the file on disk when another
    /// program added or removed its BOM.
    pub fn reloading_a_bom_file_follows_the_disk() {
        let (dir, path, mut tabs, mut files, _) = open_bytes("bom-reload", BOM_REST);
        let id = tabs.active_doc().expect("the document").id;

        std::fs::write(&path, with_bom(b"added\n")).expect("fixture");
        files.reload_file(id, &mut tabs, u64::MAX);
        let added = active_text(&tabs);
        let after_added = type_x_and_save(&mut tabs, &mut files, &path);

        std::fs::write(&path, b"removed\n").expect("fixture");
        files.reload_file(id, &mut tabs, u64::MAX);
        let removed = active_text(&tabs);
        let after_removed = type_x_and_save(&mut tabs, &mut files, &path);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(
            added, "added\n",
            "BOM added on disk: the reload put it in the buffer"
        );
        assert_bytes(
            &after_added,
            &with_bom(b"xadded\n"),
            "BOM added on disk: the save after the reload",
        );
        assert_eq!(removed, "removed\n", "BOM removed on disk: the buffer");
        assert_bytes(
            &after_removed,
            b"xremoved\n",
            "BOM removed on disk: the save after the reload kept the old BOM",
        );
    }

    /// T0206, red first: the reporter's file of #420 has a BOM, a NUL byte
    /// and CRLF: all three come back where they were.
    pub fn the_reporters_bom_nul_file_round_trips() {
        let (dir, path, mut tabs, mut files, _) = open_bytes("bom-nul", &with_bom(NUL_FILE));
        let text = active_text(&tabs);
        let on_disk = type_x_and_save(&mut tabs, &mut files, &path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            text, NUL_FILE_SHOWN,
            "the buffer of a file with a BOM and a NUL"
        );
        assert_bytes(
            &on_disk,
            &with_bom(&with_x(NUL_FILE)),
            "the BOM, the edit and the NUL byte are not where they were",
        );
    }

    /// T0206: a chunk or a tail of a large file holds the BOM only when it
    /// starts at byte 0, and its save writes the range back with the right
    /// offsets. Red first for the ranges that start at byte 0; the tail
    /// that starts later is a guard.
    pub fn a_bom_tail_or_chunk_saves_with_the_bom_in_place() {
        for (tabs_enabled, mode) in [
            (true, "chunk"),
            (false, "chunk"),
            (true, "tail"),
            (false, "tail"),
            (true, "late tail"),
            (false, "late chunk"),
        ] {
            let what = format!("{mode}, tabs {tabs_enabled}");
            let dir = scratch_dir(&format!(
                "bom-part-{tabs_enabled}-{}",
                mode.replace(' ', "-")
            ));
            let file = dir.join("bom.txt");
            std::fs::write(&file, with_bom(BOM_REST)).expect("fixture");
            let path = file.to_string_lossy().into_owned();
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let mut files = FileController::default();
            let (shown, expected) = match mode {
                "chunk" => {
                    open_kind(
                        &mut files,
                        &mut tabs,
                        &path,
                        PartKind::Lines { first: 1, last: 2 },
                        tabs_enabled,
                    );
                    // A chunk or a tail keeps its line endings and its last
                    // newline (T0208).
                    (
                        "Port: 64839\r\nsecond line\r\n",
                        with_bom(b"xPort: 64839\r\nsecond line\r\n"),
                    )
                }
                "tail" => {
                    open_kind(
                        &mut files,
                        &mut tabs,
                        &path,
                        PartKind::Tail { lines: 2 },
                        tabs_enabled,
                    );
                    (
                        "Port: 64839\r\nsecond line\r\n",
                        with_bom(b"xPort: 64839\r\nsecond line\r\n"),
                    )
                }
                "late chunk" => {
                    // The chunk's first line starts with a U+FEFF: text,
                    // since the range does not start at byte 0.
                    std::fs::write(
                        &file,
                        with_bom("Port: 64839\r\n\u{FEFF}second line\r\n".as_bytes()),
                    )
                    .expect("fixture");
                    open_kind(
                        &mut files,
                        &mut tabs,
                        &path,
                        PartKind::Lines { first: 2, last: 2 },
                        tabs_enabled,
                    );
                    (
                        "\u{FEFF}second line\r\n",
                        with_bom("Port: 64839\r\nx\u{FEFF}second line\r\n".as_bytes()),
                    )
                }
                _ => {
                    // The tail's first line starts with a U+FEFF: text,
                    // since the range does not start at byte 0.
                    std::fs::write(
                        &file,
                        with_bom("Port: 64839\r\n\u{FEFF}second line\r\n".as_bytes()),
                    )
                    .expect("fixture");
                    open_kind(
                        &mut files,
                        &mut tabs,
                        &path,
                        PartKind::Tail { lines: 1 },
                        tabs_enabled,
                    );
                    (
                        "\u{FEFF}second line\r\n",
                        with_bom("Port: 64839\r\nx\u{FEFF}second line\r\n".as_bytes()),
                    )
                }
            };
            let text = active_text(&tabs);
            let on_disk = type_x_and_save(&mut tabs, &mut files, &path);
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(text, shown, "{what}: the buffer");
            assert_bytes(&on_disk, &expected, &format!("{what}: the saved bytes"));
        }
    }

    /// T0206, red first: the streaming load of a large file leaves the BOM
    /// out of the buffer, and the document it gives saves it back.
    pub fn a_large_bom_file_streams_without_the_bom() {
        let dir = scratch_dir("bom-stream");
        let file = dir.join("bom.txt");
        let bytes = with_bom(BOM_REST);
        std::fs::write(&file, &bytes).expect("fixture");
        let path = file.to_string_lossy().into_owned();
        let loaded = load_to_buffer_with_progress(
            std::path::Path::new(&path),
            bytes.len() as u64,
            u64::MAX,
            (0, 0, 0),
        );
        let StreamLoadResult::Success { buffer, format } = loaded else {
            panic!("the streaming load failed");
        };
        let text = buffer_text_no_leak(&buffer);
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let mut files = FileController::default();
        files.open_large_file_buffer(
            path.clone(),
            buffer,
            (format, DiskState::stat(std::path::Path::new(&path))),
            &mut tabs,
            true,
            &Cleared(()),
        );
        let on_disk = type_x_and_save(&mut tabs, &mut files, &path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            text.as_bytes(),
            BOM_REST,
            "the streaming load put the BOM in the buffer"
        );
        assert_bytes(
            &on_disk,
            &with_bom(&with_x(BOM_REST)),
            "a streamed file did not save its BOM at the start",
        );
    }

    /// T0206, a guard: a UTF-16 file (`FF FE`, `FE FF`) is not taken for
    /// UTF-8 with a BOM. Until T0221 its open failed with a message; since
    /// T0221 it opens as UTF-16, its byte order mark telling which.
    pub fn a_utf16_bom_file_is_not_taken_for_utf8() {
        for (i, bytes, label) in [
            (0, b"\xFF\xFEa\x00".as_slice(), "UTF-16 LE"),
            (1, b"\xFE\xFF\x00a".as_slice(), "UTF-16 BE"),
        ] {
            let (dir, _path, tabs, _files, actions) = open_bytes(&format!("bom-utf16-{i}"), bytes);
            let _ = std::fs::remove_dir_all(&dir);
            assert!(
                errors(&actions).is_empty(),
                "UTF-16 file {i}: {:?}",
                errors(&actions)
            );
            assert_eq!(active_text(&tabs), "a", "UTF-16 file {i}");
            assert_eq!(encoding_label(&tabs), label, "UTF-16 file {i}");
        }
    }

    // ===== T0207: a character split by a block boundary =====

    /// The streaming load's block: the reader thread reads 1 MiB at a time.
    const BLOCK: usize = 1024 * 1024;

    /// What the editor must hold for a streamed file: the whole file decoded
    /// at once, as `from_utf8_lossy` does, without its BOM, NUL bytes shown
    /// as U+00A4 (T0205, T0206).
    fn streamed_as_whole(bytes: &[u8]) -> String {
        let text = String::from_utf8_lossy(bytes);
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
        text.replace('\0', "\u{A4}")
    }

    /// `bytes` written to a fresh file and loaded by the streaming load: the
    /// buffer's text and the format.
    fn stream_bytes(name: &str, bytes: &[u8]) -> (std::path::PathBuf, String, String, DiskFormat) {
        let dir = scratch_dir(name);
        let file = dir.join("big.txt");
        std::fs::write(&file, bytes).expect("fixture");
        let path = file.to_string_lossy().into_owned();
        let loaded = load_to_buffer_with_progress(
            std::path::Path::new(&path),
            bytes.len() as u64,
            u64::MAX,
            (0, 0, 0),
        );
        let StreamLoadResult::Success { buffer, format } = loaded else {
            panic!("{name}: the streaming load failed");
        };
        let text = buffer_text_no_leak(&buffer);
        (dir, path, text, format)
    }

    /// A file whose byte `boundary` falls `cut` bytes into `ch`: ASCII up to
    /// there (after `head`), then `ch`, then a few short lines.
    fn split_at(head: &[u8], boundary: usize, ch: char, cut: usize) -> Vec<u8> {
        let mut bytes = head.to_vec();
        bytes.resize(boundary - cut, b'a');
        let mut tmp = [0; 4];
        bytes.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
        bytes.extend_from_slice(b"\nnext line\n");
        bytes
    }

    /// The first character that differs, for a readable failure.
    fn first_difference(got: &str, want: &str) -> String {
        let at = got
            .chars()
            .zip(want.chars())
            .position(|(a, b)| a != b)
            .unwrap_or(got.chars().count().min(want.chars().count()));
        let around = |s: &str| {
            s.chars()
                .skip(at.saturating_sub(2))
                .take(5)
                .collect::<String>()
        };
        format!(
            "at character {at}: got {:?}, want {:?} (lengths {} and {})",
            around(got),
            around(want),
            got.chars().count(),
            want.chars().count()
        )
    }

    /// T0207, red first: a 2-, 3- or 4-byte character cut in two by the
    /// streaming load's 1 MiB block boundary loads whole, at every cut,
    /// after a BOM in the first block, and at the second boundary.
    pub fn a_character_split_by_a_block_boundary_loads_whole() {
        let mut failures = Vec::new();
        for ch in ['è', '€', '😀'] {
            for cut in 1..ch.len_utf8() {
                for (what, head, boundary) in [
                    ("first block", b"".as_slice(), BLOCK),
                    (
                        "first block, after a BOM",
                        b"\xEF\xBB\xBF".as_slice(),
                        BLOCK,
                    ),
                    ("second block", b"".as_slice(), 2 * BLOCK),
                ] {
                    let bytes = split_at(head, boundary, ch, cut);
                    let (dir, _path, text, _format) = stream_bytes("split-char", &bytes);
                    let _ = std::fs::remove_dir_all(&dir);
                    let want = streamed_as_whole(&bytes);
                    if text != want {
                        failures.push(format!(
                            "{ch:?} cut after {cut} of its {} bytes, {what}: {}",
                            ch.len_utf8(),
                            first_difference(&text, &want)
                        ));
                    }
                }
            }
        }
        // A file cut off inside a character that crosses the boundary: one
        // U+FFFD at the end, as for the whole file, not one per block.
        let mut cut = vec![b'a'; BLOCK - 1];
        cut.extend_from_slice(b"\xE2\x82");
        let (dir, _path, text, _format) = stream_bytes("split-cut", &cut);
        let _ = std::fs::remove_dir_all(&dir);
        let want = streamed_as_whole(&cut);
        if text != want {
            failures.push(format!(
                "a file cut off inside a character across the boundary: {}",
                first_difference(&text, &want)
            ));
        }
        assert!(
            failures.is_empty(),
            "split characters:\n{}",
            failures.join("\n")
        );
    }

    /// T0207, red first: a streamed file with split characters, a BOM and a
    /// NUL byte, saved with no edit, is byte for byte the file it was.
    pub fn an_unedited_streamed_file_saves_byte_identical() {
        let mut bytes = split_at(b"\xEF\xBB\xBFa\0b", BLOCK, '€', 1);
        let rest = split_at(&bytes, 2 * BLOCK, '😀', 3);
        bytes = rest;
        let (dir, path, text, format) = stream_bytes("split-char-save", &bytes);
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let mut files = FileController::default();
        let streamed = fltk::text::TextBuffer::default();
        streamed.clone().set_text(&text);
        files.open_large_file_buffer(
            path.clone(),
            streamed,
            (format, DiskState::stat(std::path::Path::new(&path))),
            &mut tabs,
            true,
            &Cleared(()),
        );
        save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        let on_disk = std::fs::read(&path).expect("the file is still there");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            on_disk == bytes,
            "the unedited file changed on disk: {}",
            first_difference(
                &String::from_utf8_lossy(&on_disk),
                &String::from_utf8_lossy(&bytes)
            )
        );
    }

    /// T0207, a guard (it holds today): bytes that are not UTF-8 still load
    /// as U+FFFD, as the whole file decoded at once would show them, also
    /// at a boundary, and in a file cut off inside a character. Save, once
    /// the user says so (T0210 asks first), writes each U+FFFD as
    /// `EF BF BD`, as before.
    pub fn invalid_bytes_at_a_block_boundary_load_as_today() {
        let mut cases: Vec<(&str, Vec<u8>)> = Vec::new();
        // A lead byte that ends the first block, then no continuation.
        let mut lead = vec![b'a'; BLOCK - 1];
        lead.extend_from_slice(b"\xE2b\n");
        cases.push(("a lead byte without its continuation", lead));
        // A stray continuation byte that starts the second block.
        let mut stray = vec![b'a'; BLOCK];
        stray.extend_from_slice(b"\x80b\n");
        cases.push(("a stray continuation byte", stray));
        // An incomplete 4-byte lead at the end of the first block, then
        // ASCII: one U+FFFD, not merged with the next block's bytes.
        let mut short = vec![b'a'; BLOCK - 2];
        short.extend_from_slice(b"\xF0\x9Fb\n");
        cases.push(("an incomplete character before a boundary", short));
        // A file cut off inside a character, within the last block.
        let mut cut = vec![b'a'; BLOCK + 10];
        cut.extend_from_slice(b"\xF0\x9F\x98");
        cases.push(("a file cut off inside a character", cut));
        for (what, bytes) in cases {
            let (dir, path, text, format) = stream_bytes("split-invalid", &bytes);
            let want = streamed_as_whole(&bytes);
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let mut files = FileController::default();
            let streamed = fltk::text::TextBuffer::default();
            streamed.clone().set_text(&text);
            files.open_large_file_buffer(
                path.clone(),
                streamed,
                (format, DiskState::stat(std::path::Path::new(&path))),
                &mut tabs,
                true,
                &Cleared(()),
            );
            let (asked, _) = save_answering(&mut files, &mut tabs, true);
            let on_disk = std::fs::read(&path).expect("the file is still there");
            let _ = std::fs::remove_dir_all(&dir);
            assert!(text == want, "{what}: {}", first_difference(&text, &want));
            assert_eq!(asked.len(), 1, "{what}: the save did not ask");
            assert!(
                on_disk == want.as_bytes(),
                "{what}: Save did not write each U+FFFD as EF BF BD"
            );
        }
    }

    // ===== T0210: bytes that are not UTF-8 are never saved silently =====

    /// `bytes` loaded by the streaming load and opened in a new tab as the
    /// large-file open does: the file, the tabs, the controller, the open's
    /// actions.
    fn open_streamed(
        name: &str,
        bytes: &[u8],
        tabs_enabled: bool,
    ) -> (
        std::path::PathBuf,
        String,
        TabManager,
        FileController,
        Vec<FileAction>,
    ) {
        let (dir, path, text, format) = stream_bytes(name, bytes);
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let files = FileController::default();
        let buffer = fltk::text::TextBuffer::default();
        buffer.clone().set_text(&text);
        let actions = files.open_large_file_buffer(
            path.clone(),
            buffer,
            (format, DiskState::stat(std::path::Path::new(&path))),
            &mut tabs,
            tabs_enabled,
            &Cleared(()),
        );
        (dir, path, tabs, files, actions)
    }

    /// Save, answering `answer` to every question: the questions put, and
    /// the save's actions. A Save As dialog fails the check.
    fn save_answering(
        files: &mut FileController,
        tabs: &mut TabManager,
        answer: bool,
    ) -> (Vec<String>, Vec<FileAction>) {
        let asked = std::cell::RefCell::new(Vec::new());
        let actions = files.save_with(
            tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            |_, message| {
                asked.borrow_mut().push(message.to_string());
                answer
            },
            |_, _, _| panic!("Save asked for a path"),
        );
        (asked.into_inner(), actions)
    }

    /// The notices among `actions`.
    fn notices(actions: &[FileAction]) -> Vec<&str> {
        actions
            .iter()
            .filter_map(|a| match a {
                FileAction::Notice(m) => Some(m.as_str()),
                _ => None,
            })
            .collect()
    }

    /// `bytes` streamed and opened, `x` typed at the start, then Save:
    /// cancelled, then confirmed. Checks that the open says so, that the
    /// cancelled save writes nothing, that the confirmed one writes
    /// `saved`, and that the next save asks nothing.
    fn check_not_utf8_save(what: &str, bytes: &[u8], saved: &[u8], notice_has: &[&str]) {
        for tabs_enabled in [true, false] {
            let what = format!("{what}, tabs {tabs_enabled}");
            let (dir, path, mut tabs, mut files, actions) =
                open_streamed("not-utf8-save", bytes, tabs_enabled);
            let format = tabs.active_doc().expect("the document").disk_format();
            let notices = notices(&actions);
            type_x(&tabs);
            let (asked_cancel, _) = save_answering(&mut files, &mut tabs, false);
            let after_cancel = std::fs::read(&path).expect("the file");
            let dirty = tabs.active_doc().expect("the document").is_dirty();
            let (asked_save, _) = save_answering(&mut files, &mut tabs, true);
            let after_save = std::fs::read(&path).expect("the file");
            let cleared = !tabs
                .active_doc()
                .expect("the document")
                .disk_format()
                .invalid_bytes;
            type_x(&tabs);
            let (asked_again, _) = save_answering(&mut files, &mut tabs, false);
            let after_again = std::fs::read(&path).expect("the file");
            let _ = std::fs::remove_dir_all(&dir);

            assert_eq!(
                after_cancel.escape_ascii().to_string(),
                bytes.escape_ascii().to_string(),
                "{what}: the cancelled save wrote"
            );
            assert_eq!(asked_cancel.len(), 1, "{what}: the save did not ask");
            assert!(
                format.invalid_bytes,
                "{what}: the open did not mark the file"
            );
            assert!(
                notices.len() == 1 && notice_has.iter().all(|w| notices[0].contains(w)),
                "{what}: the open's notice: {notices:?}"
            );
            assert_eq!(
                asked_cancel[0],
                "'big.txt' contained bytes that are not UTF-8, shown as \u{FFFD}. Saving writes each of them as the character \u{FFFD}, on every line, edited or not: the original bytes are lost.\n\nSave anyway?",
                "{what}: the question"
            );
            assert_eq!(after_cancel, bytes, "{what}: the cancelled save wrote");
            assert!(dirty, "{what}: the cancelled save marked the text saved");
            assert_eq!(asked_save.len(), 1, "{what}: the second save did not ask");
            assert_eq!(after_save, saved, "{what}: the confirmed save");
            assert!(cleared, "{what}: the saved file is still marked");
            assert!(
                asked_again.is_empty(),
                "{what}: the save after it asked again"
            );
            // One more `x` at the start of the text, after a BOM.
            let bom = if saved.starts_with(b"\xEF\xBB\xBF") {
                3
            } else {
                0
            };
            let mut twice = saved.to_vec();
            twice.insert(bom, b'x');
            assert_eq!(after_again, twice, "{what}: the save after it");
        }
    }

    /// T0210, red first: a streamed file with a byte that is not UTF-8 says
    /// so at the open, and no save writes `EF BF BD` over it without the
    /// user's decision; with it, exactly what the decision says.
    pub fn not_utf8_a_streamed_file_is_not_saved_silently() {
        check_not_utf8_save(
            "a Latin-1 byte",
            b"caf\xE9\nplain line\n",
            b"xcaf\xEF\xBF\xBD\nplain line\n",
            &["big.txt", "not UTF-8"],
        );
    }

    /// T0210, red first: with NUL bytes too, one notice says both, and the
    /// NUL bytes are still written back as `00` (T0205).
    pub fn not_utf8_a_streamed_file_with_nul_bytes_keeps_them() {
        check_not_utf8_save(
            "a Latin-1 byte and a NUL",
            b"caf\xE9\0z\n",
            b"xcaf\xEF\xBF\xBD\0z\n",
            &["big.txt", "not UTF-8", "NUL bytes"],
        );
    }

    /// T0210, red first: with a byte order mark, it stays at the start
    /// (T0206).
    pub fn not_utf8_a_streamed_file_with_a_bom_keeps_it() {
        check_not_utf8_save(
            "a BOM and a Latin-1 byte",
            b"\xEF\xBB\xBFcaf\xE9\n",
            b"\xEF\xBB\xBFxcaf\xEF\xBF\xBD\n",
            &["big.txt", "not UTF-8"],
        );
    }

    /// T0210, red first: a sequence that is not UTF-8, cut by the streaming
    /// load's 1 MiB block (T0207), is one U+FFFD, and it counts.
    pub fn not_utf8_a_sequence_cut_by_a_block_counts() {
        let mut bytes = vec![b'a'; BLOCK - 1];
        bytes.extend_from_slice(b"\xE2\x82z\n");
        let mut saved = b"x".to_vec();
        saved.extend_from_slice(&bytes[..BLOCK - 1]);
        saved.extend_from_slice("\u{FFFD}z\n".as_bytes());
        check_not_utf8_save("a cut sequence", &bytes, &saved, &["not UTF-8"]);
    }

    /// T0210, a guard: a streamed file that is all UTF-8 and holds a real
    /// U+FFFD is not marked, not noticed, and saved without a question.
    pub fn not_utf8_a_real_replacement_character_is_not_asked_about() {
        let bytes = "a real \u{FFFD}\nplain line\n".as_bytes();
        let (dir, path, mut tabs, mut files, actions) = open_streamed("not-utf8-real", bytes, true);
        let format = tabs.active_doc().expect("the document").disk_format();
        type_x(&tabs);
        let (asked, _) = save_answering(&mut files, &mut tabs, false);
        let on_disk = std::fs::read(&path).expect("the file");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!format.invalid_bytes, "a real U+FFFD marked the file");
        assert!(notices(&actions).is_empty(), "a real U+FFFD was noticed");
        assert!(asked.is_empty(), "a real U+FFFD was asked about");
        let mut saved = b"x".to_vec();
        saved.extend_from_slice(bytes);
        assert_eq!(on_disk, saved, "a real U+FFFD was not saved as before");
    }

    /// T0210, red first: Save As of a streamed file with a byte that is not
    /// UTF-8 asks first: cancelled, no dialog and no file; confirmed, the
    /// new file holds U+FFFD and the original keeps its byte.
    pub fn not_utf8_save_as_asks_first() {
        let bytes = b"caf\xE9\n";
        let (dir, path, mut tabs, mut files, _) = open_streamed("not-utf8-save-as", bytes, true);
        let target = dir.join("copy.txt").to_string_lossy().into_owned();
        let asked = std::cell::RefCell::new(Vec::new());
        let picked = Cell::new(0);
        let ask = |answer: bool| {
            let asked = &asked;
            move |_: SaveQuestion, m: &str| {
                asked.borrow_mut().push(m.to_string());
                answer
            }
        };
        let pick = |_: Option<&str>, _: &str, _| {
            picked.set(picked.get() + 1);
            Some(target.clone())
        };
        files.save_as_with(
            &mut tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            ask(false),
            pick,
        );
        let cancelled = (
            asked.borrow().len(),
            picked.get(),
            std::path::Path::new(&target).exists(),
        );
        files.save_as_with(
            &mut tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            ask(true),
            pick,
        );
        let copy = std::fs::read(&target).ok();
        let original = std::fs::read(&path).expect("the file");
        let marked = tabs
            .active_doc()
            .expect("the document")
            .disk_format()
            .invalid_bytes;
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            cancelled,
            (1, 0, false),
            "cancelled: (questions, dialogs, a file)"
        );
        assert_eq!(asked.borrow().len(), 2, "the confirmed Save As did not ask");
        // Save As says the original keeps its bytes (ferrispad-a0's review:
        // Save's wording here survived a mutant).
        assert_eq!(
            asked.borrow()[0],
            "'big.txt' contained bytes that are not UTF-8, shown as \u{FFFD}. The new file gets the character \u{FFFD} in their place; 'big.txt' keeps its bytes.\n\nSave anyway?",
            "the Save As question"
        );
        assert_eq!(
            copy.as_deref(),
            Some(b"caf\xEF\xBF\xBD\n".as_slice()),
            "the copy"
        );
        assert_eq!(original, bytes, "Save As changed the original");
        assert!(!marked, "the copy is all UTF-8, still marked");
    }

    /// T0210, the orchestrator's refinement: a save the user confirms but
    /// that then fails (the file's folder is gone; Save As into a missing
    /// folder) keeps the mark, so the next save asks again.
    pub fn not_utf8_a_failed_save_keeps_the_mark() {
        let (dir, _path, mut tabs, mut files, _) =
            open_streamed("not-utf8-failed", b"caf\xE9\n", true);
        type_x(&tabs);
        let target = dir
            .join("missing")
            .join("copy.txt")
            .to_string_lossy()
            .into_owned();
        let _ = std::fs::remove_dir_all(&dir);
        let (asked, actions) = save_answering(&mut files, &mut tabs, true);
        let failed = actions
            .iter()
            .any(|a| matches!(a, FileAction::ShowError(_)));
        let marked = tabs
            .active_doc()
            .expect("the document")
            .disk_format()
            .invalid_bytes;
        let save_as = files.save_as_with(
            &mut tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            |_, _| true,
            |_, _, _| Some(target.clone()),
        );
        let failed_as = save_as
            .iter()
            .any(|a| matches!(a, FileAction::ShowError(_)));
        let marked_as = tabs
            .active_doc()
            .expect("the document")
            .disk_format()
            .invalid_bytes;
        let (asked_again, _) = save_answering(&mut files, &mut tabs, false);
        assert_eq!(asked.len(), 1, "the save did not ask");
        assert!(failed, "the save did not fail");
        assert!(marked, "a failed save cleared the mark");
        assert!(failed_as, "Save As did not fail");
        assert!(marked_as, "a failed Save As cleared the mark");
        assert_eq!(
            asked_again.len(),
            1,
            "the save after the failures did not ask"
        );
    }

    /// T0210, the orchestrator's refinement: with every U+FFFD deleted,
    /// nothing is written as a replacement, so the save asks nothing; the
    /// file is all UTF-8 after it.
    pub fn not_utf8_nothing_left_to_replace_is_not_asked_about() {
        let (dir, path, mut tabs, mut files, _) =
            open_streamed("not-utf8-deleted", b"caf\xE9\nplain\n", true);
        tabs.active_doc()
            .expect("the document")
            .buffer
            .clone()
            .set_text("plain\n");
        files.save_with(
            &mut tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            never_asked,
            |_, _, _| panic!("Save asked for a path"),
        );
        let on_disk = std::fs::read(&path).expect("the file");
        let marked = tabs
            .active_doc()
            .expect("the document")
            .disk_format()
            .invalid_bytes;
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(on_disk, b"plain\n", "the save");
        assert!(!marked, "the saved file is still marked");
    }

    // ===== T0220: Format → Line Endings =====

    /// T0220: a CRLF file converted to LF and saved has no CR on disk;
    /// converted back to CRLF and saved, it is the original file byte for
    /// byte. A file with a BOM keeps it.
    pub fn line_ending_conversion_round_trips_on_disk() {
        use crate::app::domain::document::LineEndingConversion;
        use crate::app::services::line_endings::LineEnding;
        const CRLF: &[u8] = "one\r\ntwo é\r\n\r\nthree\r\n".as_bytes();
        for (name, original) in [("crlf", CRLF.to_vec()), ("crlf-bom", with_bom(CRLF))] {
            let (dir, path, mut tabs, mut files, _) = open_bytes(name, &original);
            let mut convert_and_save = |to: LineEnding| {
                let doc = tabs.active_doc_mut().expect("the document");
                assert!(
                    matches!(
                        doc.convert_line_endings(to, 0, u64::MAX),
                        LineEndingConversion::Converted { .. }
                    ),
                    "{name}: converted to {to:?}"
                );
                let actions = save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
                assert!(
                    !actions
                        .iter()
                        .any(|a| matches!(a, FileAction::ShowError(_))),
                    "{name}: the save showed an error"
                );
                std::fs::read(&path).expect("the file is still there")
            };
            let as_lf = convert_and_save(LineEnding::Lf);
            let as_crlf = convert_and_save(LineEnding::Crlf);
            let _ = std::fs::remove_dir_all(&dir);
            assert!(!as_lf.contains(&b'\r'), "{name}: a CR left after LF");
            let mut expected_lf = original.clone();
            expected_lf.retain(|&b| b != b'\r');
            assert_bytes(&as_lf, &expected_lf, &format!("{name}: as LF"));
            assert_bytes(&as_crlf, &original, &format!("{name}: back to CRLF"));
        }
    }

    // ===== T0221: encodings =====

    /// T0221, red first: a file of normal size that is not UTF-8 (a
    /// Windows-1252 "café") opens, as the streamed open of a large one does
    /// (T0210): each invalid byte shown as U+FFFD, the document marked, the
    /// notice pointing at File > Reopen with Encoding, and Save asks first.
    /// Before T0221 its open was refused ("stream did not contain valid
    /// UTF-8"), so no tab existed to reopen with another encoding.
    pub fn encoding_a_small_file_not_utf8_opens_marked() {
        const LATIN: &[u8] = b"caf\xE9\r\nplain line\r\n";
        let (dir, path, mut tabs, mut files, actions) = open_bytes("enc-not-utf8", LATIN);
        let errors: Vec<&str> = actions
            .iter()
            .filter_map(|a| match a {
                FileAction::ShowError(m) => Some(m.as_str()),
                _ => None,
            })
            .collect();
        if !errors.is_empty() {
            let _ = std::fs::remove_dir_all(&dir);
            panic!("the open was refused: {errors:?}");
        }
        let text = tabs.active_doc().map(|d| buffer_text_no_leak(&d.buffer));
        let marked = tabs
            .active_doc()
            .is_some_and(|d| d.disk_format().invalid_bytes);
        let notice = notices(&actions).join("|");
        type_x(&tabs);
        let (asked, _) = save_answering(&mut files, &mut tabs, false);
        let after = std::fs::read(&path).expect("the file");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(text.as_deref(), Some("caf\u{FFFD}\r\nplain line\r\n"));
        assert!(marked, "the document is not marked");
        assert!(
            notice.contains("not UTF-8") && notice.contains("Reopen with Encoding"),
            "the notice: {notice:?}"
        );
        assert_eq!(asked.len(), 1, "the save did not ask");
        assert_bytes(&after, LATIN, "the cancelled save");
    }

    /// File > Reopen with Encoding on the active document, answering
    /// `answer` to its question: the questions put, and its actions.
    fn reopen_answering(
        files: &FileController,
        tabs: &mut TabManager,
        encoding: TextEncoding,
        answer: bool,
    ) -> (Vec<String>, Vec<FileAction>) {
        let asked = std::cell::RefCell::new(Vec::new());
        let actions = files.reopen_with_encoding(encoding, tabs, u64::MAX, |message| {
            asked.borrow_mut().push(message.to_string());
            answer
        });
        (asked.into_inner(), actions)
    }

    /// File > Save with Encoding on the active document, which must ask
    /// nothing and open no dialog.
    fn save_in(
        files: &mut FileController,
        tabs: &mut TabManager,
        target: SaveEncoding,
    ) -> Vec<FileAction> {
        files.save_with_encoding_with(
            target,
            tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            never_asked,
            never_picked,
        )
    }

    /// The errors among `actions`.
    fn errors(actions: &[FileAction]) -> Vec<&str> {
        actions
            .iter()
            .filter_map(|a| match a {
                FileAction::ShowError(m) => Some(m.as_str()),
                _ => None,
            })
            .collect()
    }

    /// The active document's status bar name for its encoding.
    fn encoding_label(tabs: &TabManager) -> &'static str {
        tabs.active_doc()
            .expect("the document")
            .disk_format()
            .label()
    }

    /// `text` as UTF-16 with its byte order mark, little- or big-endian.
    fn utf16_with_bom(text: &str, little: bool) -> Vec<u8> {
        format!("\u{FEFF}{text}")
            .encode_utf16()
            .flat_map(|u| {
                if little {
                    u.to_le_bytes()
                } else {
                    u.to_be_bytes()
                }
            })
            .collect()
    }

    /// T0221: a Windows-1252 file, reopened as Windows-1252, shows "café",
    /// is no longer marked, and saves back byte for byte; an edit saves in
    /// Windows-1252 too.
    pub fn encoding_a_windows_1252_file_reopened_saves_back_byte_for_byte() {
        const LATIN: &[u8] = b"caf\xE9\r\nna\xEFve \x80 \x93ok\x94\r\n";
        let (dir, path, mut tabs, mut files, _) = open_bytes("enc-1252", LATIN);
        let (asked, actions) =
            reopen_answering(&files, &mut tabs, TextEncoding::Windows1252, false);
        let text = active_text(&tabs);
        let label = encoding_label(&tabs);
        let saved = errors(&save_unasked(
            &mut files,
            &mut tabs,
            &PluginManager::new(false),
        ))
        .is_empty();
        let as_is = std::fs::read(&path).expect("the file");
        let edited = type_x_and_save(&mut tabs, &mut files, &path);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(asked.is_empty(), "a clean tab asked: {asked:?}");
        assert!(errors(&actions).is_empty(), "{:?}", errors(&actions));
        assert!(notices(&actions).is_empty(), "{:?}", notices(&actions));
        assert_eq!(text, "café\r\nnaïve € \u{201C}ok\u{201D}\r\n");
        assert_eq!(label, "Windows-1252");
        assert!(saved, "the save showed an error");
        assert_bytes(&as_is, LATIN, "saved as it was read");
        assert_bytes(&edited, &with_x(LATIN), "an edit saved in Windows-1252");
    }

    /// T0221: a UTF-16 file with its byte order mark, little- and
    /// big-endian, opens as text, named so in the status bar, and saves
    /// back byte for byte; an edit is written in UTF-16 too, BOM first.
    pub fn encoding_a_utf16_file_opens_as_text_and_saves_back() {
        const TEXT: &str = "café\r\n日本語 😀\r\n";
        for (little, label) in [(true, "UTF-16 LE"), (false, "UTF-16 BE")] {
            let bytes = utf16_with_bom(TEXT, little);
            let (dir, path, mut tabs, mut files, actions) = open_bytes("enc-utf16", &bytes);
            let text = active_text(&tabs);
            let shown = encoding_label(&tabs);
            save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
            let as_is = std::fs::read(&path).expect("the file");
            let edited = type_x_and_save(&mut tabs, &mut files, &path);
            let _ = std::fs::remove_dir_all(&dir);
            assert!(
                notices(&actions).is_empty(),
                "{label}: {:?}",
                notices(&actions)
            );
            assert_eq!(text, TEXT, "{label}: the text");
            assert_eq!(shown, label);
            assert_eq!(as_is, bytes, "{label}: saved as it was read");
            assert_eq!(
                edited,
                utf16_with_bom(&format!("x{TEXT}"), little),
                "{label}: the edit"
            );
        }
    }

    /// T0221: a UTF-16 file in the large-file band opens through the
    /// streaming load as text too, a character cut by its block boundary
    /// included, and saves back byte for byte.
    pub fn encoding_a_streamed_utf16_file_opens_as_text() {
        let mut text = "a".repeat(BLOCK / 2 - 2);
        // The surrogate pair of 😀 is cut by the first block's end.
        text.push_str("😀é\r\nend\r\n");
        let bytes = utf16_with_bom(&text, true);
        let (dir, path, mut tabs, mut files, actions) =
            open_streamed("enc-utf16-big", &bytes, true);
        let shown = active_text(&tabs);
        let label = encoding_label(&tabs);
        save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        let as_is = std::fs::read(&path).expect("the file");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(notices(&actions).is_empty(), "{:?}", notices(&actions));
        assert!(shown == text, "the streamed text differs");
        assert_eq!(label, "UTF-16 LE");
        assert!(as_is == bytes, "the save changed the file");
    }

    /// T0221: a UTF-8 file saved as UTF-8 with BOM gains only the three
    /// bytes of the BOM, and saved as UTF-8 again loses them.
    pub fn encoding_utf8_saved_with_a_bom_gains_three_bytes() {
        const PLAIN: &[u8] = "café\nline\n".as_bytes();
        let (dir, path, mut tabs, mut files, _) = open_bytes("enc-utf8-bom", PLAIN);
        let with = SaveEncoding {
            encoding: TextEncoding::Utf8,
            bom: true,
        };
        let actions = save_in(&mut files, &mut tabs, with);
        let added = std::fs::read(&path).expect("the file");
        let label = encoding_label(&tabs);
        let without = SaveEncoding {
            encoding: TextEncoding::Utf8,
            bom: false,
        };
        save_in(&mut files, &mut tabs, without);
        let removed = std::fs::read(&path).expect("the file");
        let label_after = encoding_label(&tabs);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(errors(&actions).is_empty(), "{:?}", errors(&actions));
        assert_bytes(&added, &with_bom(PLAIN), "with a BOM");
        assert_eq!(label, "UTF-8 with BOM");
        assert_bytes(&removed, PLAIN, "without it again");
        assert_eq!(label_after, "UTF-8");
    }

    /// T0221: each item of File > Save with Encoding writes the text in its
    /// encoding (a sample of its script); reopened in it, the text comes
    /// back, and saved again, the file is the same byte for byte.
    pub fn encoding_each_save_encoding_round_trips_on_disk() {
        for target in SaveEncoding::all() {
            let sample = match target.encoding {
                TextEncoding::Utf8 | TextEncoding::Utf16Le | TextEncoding::Utf16Be => {
                    "café\r\nПривет 日本語 😀\r\n"
                }
                TextEncoding::Windows1252 => "café € \u{201C}ok\u{201D}\r\n",
                TextEncoding::Iso8859_1 => "café ÿ ß\r\n",
                TextEncoding::Iso8859_15 => "café € Œ\r\n",
                TextEncoding::Windows1250 => "Łódź Příliš\r\n",
                TextEncoding::Windows1251 => "Привет мир\r\n",
                TextEncoding::ShiftJis => "日本語 カナ\r\n",
                TextEncoding::Gbk => "中文 €\r\n",
            };
            let what = target.label();
            let (dir, path, mut tabs, mut files, _) = open_bytes("enc-each", sample.as_bytes());
            let actions = save_in(&mut files, &mut tabs, target);
            let written = std::fs::read(&path).expect("the file");
            let (_, reopened) = reopen_answering(&files, &mut tabs, target.encoding, false);
            let text = active_text(&tabs);
            save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
            let again = std::fs::read(&path).expect("the file");
            let _ = std::fs::remove_dir_all(&dir);
            let bom = if target.bom { "\u{FEFF}" } else { "" };
            let expected = target
                .encoding
                .encode(&format!("{bom}{sample}"))
                .expect("the sample fits")
                .into_owned();
            assert!(
                errors(&actions).is_empty(),
                "{what}: {:?}",
                errors(&actions)
            );
            assert!(
                errors(&reopened).is_empty(),
                "{what}: {:?}",
                errors(&reopened)
            );
            assert_eq!(written, expected, "{what}: written");
            assert_eq!(text, sample, "{what}: reopened");
            assert_eq!(again, expected, "{what}: saved again");
            if target.encoding != TextEncoding::Utf8 {
                assert_ne!(written, sample.as_bytes(), "{what}: written as UTF-8");
            }
        }
    }

    /// T0221: a character the encoding cannot hold refuses the save, with
    /// a message that names it and where it is; nothing is written, the
    /// text stays unsaved, and a Save with Encoding that is refused keeps
    /// the encoding the document had.
    pub fn encoding_a_character_the_target_cannot_hold_refuses_the_save() {
        const LATIN: &[u8] = b"caf\xE9\r\n";
        let (dir, path, mut tabs, mut files, _) = open_bytes("enc-refuse", LATIN);
        reopen_answering(&files, &mut tabs, TextEncoding::Windows1252, false);
        tabs.active_doc()
            .expect("the document")
            .buffer
            .clone()
            .insert(6, "a → b");
        let refused = save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        let after = std::fs::read(&path).expect("the file");
        let dirty = tabs.active_doc().expect("the document").is_dirty();
        let in_latin1 = save_in(
            &mut files,
            &mut tabs,
            SaveEncoding {
                encoding: TextEncoding::Iso8859_1,
                bom: false,
            },
        );
        let after_latin1 = std::fs::read(&path).expect("the file");
        let label = encoding_label(&tabs);
        let _ = std::fs::remove_dir_all(&dir);
        let refusal = errors(&refused).join("|");
        assert!(
            refusal.contains("\u{201C}→\u{201D} (U+2192) on line 2, column 3")
                && refusal.contains("Windows-1252")
                && refusal.contains("Save with Encoding"),
            "the refusal: {refusal:?}"
        );
        assert_bytes(&after, LATIN, "the refused save wrote");
        assert!(dirty, "the refused save marked the text saved");
        assert!(
            errors(&in_latin1).join("|").contains("ISO-8859-1"),
            "Save with Encoding: {:?}",
            errors(&in_latin1)
        );
        assert_bytes(&after_latin1, LATIN, "the refused Save with Encoding wrote");
        assert_eq!(
            label, "Windows-1252",
            "the refused save changed the encoding"
        );
    }

    /// Review of #455: read in another encoding, a file can be more text
    /// than on disk (1000 bytes of 0xE9 are 2000 bytes of text in
    /// ISO-8859-1, 3000 as UTF-8 with each shown as U+FFFD). Over the
    /// editable limit, Reopen with Encoding and Reload refuse it before it
    /// reaches the buffer, and the tab keeps its text; so does an open, and
    /// the streamed open of a UTF-16 file (2 bytes a character on disk, 3
    /// in the editor) stops.
    pub fn encoding_more_text_than_the_editable_limit_is_refused() {
        let starts = |m: &str, name: &str, enc: &str| {
            m.starts_with(&format!("'{name}', read as {enc}, is more than the "))
        };
        let bytes = vec![0xE9u8; 1000];
        let (dir, _path, mut tabs, files, _) = open_bytes("enc-over-limit", &bytes);
        let opened = active_text(&tabs);
        let reopen = files.reopen_with_encoding(TextEncoding::Iso8859_1, &mut tabs, 1999, |_| true);
        let after_reopen = (active_text(&tabs), encoding_label(&tabs));
        let fits = files.reopen_with_encoding(TextEncoding::Iso8859_1, &mut tabs, 2000, |_| true);
        let reopened = (active_text(&tabs), encoding_label(&tabs));
        let id = tabs.active_id().expect("the tab");
        let reload = files.reload_file(id, &mut tabs, 1999);
        let after_reload = active_text(&tabs);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(opened, "\u{FFFD}".repeat(1000));
        let [refused] = errors(&reopen)[..] else {
            panic!("the reopen was not refused: {:?}", errors(&reopen));
        };
        assert!(starts(refused, "test_file.txt", "ISO-8859-1"), "{refused}");
        assert!(
            refused.ends_with("so it was not reopened: the tab keeps the text it had."),
            "{refused}"
        );
        assert_eq!(after_reopen, (opened, "UTF-8 (invalid bytes)"));
        assert!(errors(&fits).is_empty(), "{:?}", errors(&fits));
        assert_eq!(reopened, ("é".repeat(1000), "ISO-8859-1"));
        let [refused] = errors(&reload)[..] else {
            panic!("the reload was not refused: {:?}", errors(&reload));
        };
        assert!(
            refused.ends_with("so it was not reloaded: the tab keeps the text it had."),
            "{refused}"
        );
        assert_eq!(after_reload, "é".repeat(1000));

        // An open: 400 KB on disk, 1.2 MB of text, over a 1 MB limit.
        let dir = scratch_dir("enc-over-limit-open");
        let file = dir.join("latin.txt");
        std::fs::write(&file, vec![0xE9u8; 400 * 1024]).expect("fixture");
        let small = Rc::new(RefCell::new(AppSettings {
            large_file_warning_mb: 10,
            max_editable_size_mb: 1,
            ..AppSettings::default()
        }));
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        let mut files = FileController::default();
        let path = file.to_string_lossy().into_owned();
        let open = files.open_file(path, &mut tabs, &small, (0, 0, 0), true);
        let tabs_after = tabs.count();

        // The streamed open of a UTF-16 file.
        let utf16 = dir.join("wide.txt");
        let bytes = utf16_with_bom(&"日本".repeat(500), true);
        std::fs::write(&utf16, &bytes).expect("fixture");
        let size = bytes.len() as u64;
        let over = load_to_buffer_with_progress(&utf16, size, 2999, (0, 0, 0));
        let under = load_to_buffer_with_progress(&utf16, size, 3000, (0, 0, 0));
        let _ = std::fs::remove_dir_all(&dir);

        let [refused] = errors(&open)[..] else {
            panic!("the open was not refused: {:?}", errors(&open));
        };
        assert!(starts(refused, "latin.txt", "UTF-8"), "{refused}");
        assert!(refused.ends_with("so it was not opened."), "{refused}");
        assert_eq!(tabs_after, 0, "a tab was opened");
        assert!(
            matches!(over, StreamLoadResult::TooLarge(TextEncoding::Utf16Le)),
            "the streamed open was not stopped"
        );
        let StreamLoadResult::Success { buffer, format } = under else {
            panic!("the streamed open at the limit failed");
        };
        assert_eq!(buffer_text_no_leak(&buffer), "日本".repeat(500));
        assert_eq!(format.encoding, TextEncoding::Utf16Le);
    }

    /// Review round 2 of #455, red first: a clean tab whose file grows
    /// past the editable limit is reloaded at the next focus, refused, and
    /// keeps its text. The refusal takes the file's mtime, as a part's does
    /// (T0209): the next focus does not report the same change again (its
    /// modal error came back at every focus); a new change on disk does.
    pub fn encoding_a_reload_over_the_limit_is_told_once_per_change() {
        let (dir, path, mut tabs, files, _) = open_bytes("enc-reload-once", b"small\n");
        let id = tabs.active_id().expect("the tab");
        std::fs::write(&path, vec![b'y'; 2000]).expect("grow the file");
        set_mtime(&path, 1_000);
        let first = reported(&mut tabs);
        let refused = files.reload_file(id, &mut tabs, 1999);
        let again = reported(&mut tabs);
        set_mtime(&path, 2_000);
        let changed = reported(&mut tabs);
        let text = active_text(&tabs);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(first, vec![id], "the grown file was not noticed");
        let [message] = errors(&refused)[..] else {
            panic!("the reload was not refused: {:?}", errors(&refused));
        };
        assert!(
            message.ends_with("so it was not reloaded: the tab keeps the text it had."),
            "{message}"
        );
        assert_eq!(text, "small\n", "the tab lost its text");
        assert!(
            again.is_empty(),
            "the same change was reported again at the next focus"
        );
        assert_eq!(changed, vec![id], "a new change on disk was not noticed");
    }

    // ===== T0213: Reload reads what fits, and a failed one is safe =====

    /// Bytes this process has read from files so far.
    #[cfg(target_os = "linux")]
    fn bytes_read() -> u64 {
        let io = std::fs::read_to_string("/proc/self/io").expect("/proc/self/io");
        io.lines()
            .find_map(|l| l.strip_prefix("rchar: "))
            .and_then(|n| n.parse().ok())
            .expect("rchar")
    }

    /// T0213, red first: a whole file that grew past the editable limit is
    /// not reloaded, the tab keeps its text and says why, and (measured on
    /// Linux) the file is not read. (T0221 refused its text, but only
    /// after it had read all of it.)
    pub fn reload_of_a_whole_file_over_the_limit_keeps_the_tab() {
        const GROWN: usize = 4 * 1024 * 1024;
        let (dir, path, mut tabs, files, _) = open_bytes("t0213-over", b"small\n");
        let id = tabs.active_id().expect("the tab");
        std::fs::write(&path, vec![b'y'; GROWN]).expect("grow the file");
        #[cfg(target_os = "linux")]
        let before = bytes_read();
        let refused = files.reload_file(id, &mut tabs, 1024 * 1024);
        #[cfg(target_os = "linux")]
        let read = bytes_read() - before;
        let text = active_text(&tabs);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(text, "small\n", "the tab lost its text");
        #[cfg(target_os = "linux")]
        assert!(
            read < GROWN as u64 / 2,
            "the refused reload read {read} bytes of a {GROWN}-byte file"
        );
        assert_eq!(
            errors(&refused),
            [
                "'test_file.txt' is now larger than the 1.0 MB FerrisPad edits at once, so it was not reloaded: the tab keeps the text it had."
            ]
        );
    }

    /// T0213 guard (T0221 made it so): a large file, over the warning
    /// size, reloads as it opens: a byte that is not UTF-8 is shown as
    /// U+FFFD and marked; and a tab read in Windows-1252 stays in it.
    pub fn reload_of_a_whole_large_file_reads_it_as_open_does() {
        const LATIN: &[u8] = b"caf\xE9 1\n";
        let (dir, path, mut tabs, files, _) = open_streamed("t0213-large", b"ok\n", true);
        let id = tabs.active_id().expect("the tab");
        std::fs::write(&path, LATIN).expect("change the file");
        let reload = files.reload_file(id, &mut tabs, 1024);
        let marked = (active_text(&tabs), encoding_label(&tabs));
        reopen_answering(&files, &mut tabs, TextEncoding::Windows1252, false);
        std::fs::write(&path, b"caf\xE9 2\n").expect("change the file");
        files.reload_file(id, &mut tabs, 1024);
        let latin = (active_text(&tabs), encoding_label(&tabs));
        let _ = std::fs::remove_dir_all(&dir);

        assert!(errors(&reload).is_empty(), "{:?}", errors(&reload));
        assert_eq!(
            marked,
            ("caf\u{FFFD} 1\n".to_string(), "UTF-8 (invalid bytes)")
        );
        assert_eq!(latin, ("café 2\n".to_string(), "Windows-1252"));
    }

    /// T0213, red first: a whole file that cannot be read again (a folder
    /// is in its place, which fails for root too) is reported once per
    /// change on disk, not at every focus.
    pub fn a_failed_reload_of_a_whole_file_is_reported_once() {
        let (dir, path, mut tabs, files, _) = open_bytes("t0213-once", b"text\n");
        let id = tabs.active_id().expect("the tab");
        // An mtime no folder made now has.
        tabs.active_doc_mut().expect("the tab").disk_mtime = Some(std::time::UNIX_EPOCH);
        std::fs::remove_file(&path).expect("remove the file");
        std::fs::create_dir(&path).expect("a folder in its place");
        let first = reported(&mut tabs);
        let failed = files.reload_file(id, &mut tabs, u64::MAX);
        let again = reported(&mut tabs);
        let text = active_text(&tabs);
        // Gone: the failed Reload leaves it to the focus check, which marks
        // the text unsaved.
        std::fs::remove_dir(&path).expect("remove the folder");
        files.reload_file(id, &mut tabs, u64::MAX);
        let gone = FileController::check_external_modifications(&mut tabs);
        let _ = std::fs::remove_dir_all(&dir);

        assert!(
            matches!(gone[..], [(_, _, _, ExternalChange::Deleted)]),
            "a Reload of a deleted file hid that it is gone"
        );
        assert_eq!(first, vec![id], "the change was not noticed");
        assert_eq!(errors(&failed).len(), 1, "{:?}", errors(&failed));
        assert_eq!(text, "text\n", "the tab lost its text");
        assert_eq!(again, [], "the next focus reloads and fails again");
    }

    /// T0213, red first: after a Reload that failed, the tab holds the
    /// text from before the change. Save, and Save with Encoding, ask
    /// before they replace the changed file; Cancel writes nothing. Once
    /// saved, or once a Reload works, nothing is left to ask. A Reload
    /// refused for a file that did not change asks nothing.
    pub fn a_save_after_a_failed_reload_asks() {
        const CHANGED: &[u8] = b"longer than the limit\n";
        let failed_reload = |name: &str| {
            let (dir, path, mut tabs, files, _) = open_bytes(name, b"old\n");
            let id = tabs.active_id().expect("the tab");
            std::fs::write(&path, CHANGED).expect("change the file");
            set_mtime(&path, 1_000);
            let refused = files.reload_file(id, &mut tabs, 10);
            assert_eq!(errors(&refused).len(), 1, "{:?}", errors(&refused));
            type_x(&tabs);
            (dir, path, tabs, files, id)
        };
        let on_disk = |path: &str| std::fs::read(path).expect("the file");

        let (dir, path, mut tabs, mut files, _) = failed_reload("t0213-save");
        let (asked, _) = save_answering(&mut files, &mut tabs, false);
        assert_bytes(&on_disk(&path), CHANGED, "Save replaced the changed file");
        let [question] = &asked[..] else {
            panic!("Save asked {asked:?}");
        };
        assert!(
            question.starts_with("'test_file.txt' was changed on disk: this tab holds"),
            "{question}"
        );
        assert!(tabs.active_doc().expect("the tab").is_dirty());
        let (asked, _) = save_answering(&mut files, &mut tabs, true);
        assert_eq!(asked.len(), 1, "the second Save: {asked:?}");
        assert_bytes(&on_disk(&path), b"xold\n", "Save Anyway");
        type_x(&tabs);
        let (asked, _) = save_answering(&mut files, &mut tabs, false);
        assert_eq!(asked, Vec::<String>::new(), "asked after it was saved");
        let _ = std::fs::remove_dir_all(&dir);

        // Save with Encoding.
        let (dir, path, mut tabs, mut files, _) = failed_reload("t0213-save-enc");
        let asked = Cell::new(0);
        files.save_with_encoding_with(
            SaveEncoding {
                encoding: TextEncoding::Utf16Le,
                bom: true,
            },
            &mut tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            |_, _| {
                asked.set(asked.get() + 1);
                false
            },
            never_picked,
        );
        assert_bytes(&on_disk(&path), CHANGED, "Save with Encoding replaced it");
        assert_eq!((asked.get(), encoding_label(&tabs)), (1, "UTF-8"));
        let _ = std::fs::remove_dir_all(&dir);

        // A Reload that works.
        let (dir, _path, mut tabs, mut files, id) = failed_reload("t0213-save-ok");
        files.reload_file(id, &mut tabs, u64::MAX);
        type_x(&tabs);
        save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        let _ = std::fs::remove_dir_all(&dir);

        // The file did not change: only the limit is lower.
        let (dir, _path, mut tabs, mut files, _) = open_bytes("t0213-save-same", CHANGED);
        let id = tabs.active_id().expect("the tab");
        let refused = files.reload_file(id, &mut tabs, 10);
        assert_eq!(errors(&refused).len(), 1);
        type_x(&tabs);
        save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ===== T0236: a save asks before it replaces an unseen change =====

    /// T0236, red first: another program changes the file, and no focus
    /// check runs before the save. Save and Save with Encoding ask, Cancel
    /// leaves the file and the edit alone, and the next Save asks again;
    /// once saved over, the tab knows the file and nothing is asked. A file
    /// deleted and created again is a changed one, at the same size too.
    pub fn a_save_asks_before_it_replaces_an_unseen_change() {
        for (what, theirs, recreate) in [
            ("another text", &b"other text\n"[..], false),
            ("another text of the same length", b"new\n", false),
            ("deleted and created again", b"new\n", true),
        ] {
            let (dir, path, mut tabs, mut files, _) = open_bytes("t0236-save", b"old\n");
            type_x(&tabs);
            if recreate {
                std::fs::remove_file(&path).expect("delete the file");
            }
            std::fs::write(&path, theirs).expect("the other program");
            let on_disk = || std::fs::read(&path).expect("the file");

            let (asked, _) = save_answering(&mut files, &mut tabs, false);
            assert_bytes(&on_disk(), theirs, &format!("{what}: Save replaced it"));
            assert_eq!(asked.len(), 1, "{what}: {asked:?}");
            assert_eq!(active_text(&tabs), "xold\n", "{what}");
            assert!(tabs.active_doc().expect("the tab").is_dirty(), "{what}");

            let cancelled = files.save_with_encoding_with(
                SaveEncoding {
                    encoding: TextEncoding::Utf16Le,
                    bom: true,
                },
                &mut tabs,
                &PluginManager::new(false),
                (0, 0, 0),
                |_, _| false,
                never_picked,
            );
            assert_bytes(&on_disk(), theirs, &format!("{what}: Save with Encoding"));
            assert!(cancelled.is_empty(), "{what}: Save with Encoding");
            assert_eq!(encoding_label(&tabs), "UTF-8", "{what}");

            let (asked, _) = save_answering(&mut files, &mut tabs, true);
            assert_eq!(asked.len(), 1, "{what}: the next Save: {asked:?}");
            assert_bytes(&on_disk(), b"xold\n", &format!("{what}: Save Anyway"));
            for _ in 0..2 {
                type_x_and_save(&mut tabs, &mut files, &path);
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// T0236, red first (seen in the app): the window gets the focus back
    /// when the question closes, and after Cancel the focus check asked
    /// about the same change again. The next Save still does, and a later
    /// change is a new one. A tab without edits is left to the focus check,
    /// which loads the change.
    pub fn a_cancelled_save_is_not_asked_about_again_at_the_focus() {
        for edited in [true, false] {
            let (dir, path, mut tabs, mut files, _) = open_bytes("t0236-focus", b"old\n");
            let id = tabs.active_id().expect("the tab");
            if edited {
                type_x(&tabs);
            }
            std::fs::write(&path, b"other text\n").expect("the other program");
            set_mtime(&path, 1_000);
            let (first, _) = save_answering(&mut files, &mut tabs, false);
            let focus = reported(&mut tabs);
            let (again, _) = save_answering(&mut files, &mut tabs, false);
            std::fs::write(&path, b"later text\n").expect("the other program");
            set_mtime(&path, 2_000);
            let later = reported(&mut tabs);
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!((first.len(), again.len()), (1, 1), "edited: {edited}");
            let expected = if edited { vec![] } else { vec![id] };
            assert_eq!(focus, expected, "at the focus, edited: {edited}");
            assert_eq!(later, [id], "a later change, edited: {edited}");
        }
    }

    /// T0236, red first: Save As onto the tab's own file that changed: the
    /// question says so, in place of T0251's.
    pub fn a_save_as_onto_its_own_changed_file_asks() {
        let (dir, path, mut tabs, mut files, _) = open_bytes("t0236-save-as", b"old\n");
        type_x(&tabs);
        std::fs::write(&path, b"other text\n").expect("the other program");
        let (asked, _) = save_as_answering(&mut files, &mut tabs, &path, false);
        let kept = std::fs::read(&path).expect("the file");
        // Another file: that it is there is asked about (T0251).
        let copy = dir.join("copy.txt").to_string_lossy().into_owned();
        std::fs::write(&copy, b"copy\n").expect("fixture");
        let (other, _) = save_as_answering(&mut files, &mut tabs, &copy, true);
        let written = type_x_and_save(&mut tabs, &mut files, &copy);
        let _ = std::fs::remove_dir_all(&dir);
        assert_bytes(&kept, b"other text\n", "Save As replaced the changed file");
        assert_eq!((asked, other), (1, 1), "questions: (its own file, another)");
        assert_bytes(&written, b"xxold\n", "the Save after Save As");
    }

    /// T0251, red first: Save As asks once, by whatever way, before it
    /// replaces a file that is there, and No leaves the file and the tab as
    /// they were. The name asked about is the one that is written: a link's
    /// file, a name in other letter case where the folder ignores it. A new
    /// name asks nothing.
    pub fn a_save_as_onto_a_file_that_exists_asks_once() {
        let mut wrong = Vec::new();
        for to in [
            "other",
            "own",
            "own, changed",
            "case",
            "link",
            "new",
            "dangling",
        ] {
            for answer in [false, true] {
                let (dir, path, mut tabs, mut files, _) = open_bytes("t0251-asks", b"mine\n");
                let other = dir.join("other.txt");
                std::fs::write(&other, b"other\n").expect("fixture");
                let (target, expected) = match to {
                    "other" => (other, Some(SaveQuestion::Replace)),
                    "own" => (path.clone().into(), Some(SaveQuestion::Replace)),
                    "own, changed" => {
                        std::fs::write(&path, b"theirs\n").expect("the other program");
                        (path.clone().into(), Some(SaveQuestion::Changed))
                    }
                    "case" => {
                        let upper = dir.join("OTHER.TXT");
                        let same = upper.exists();
                        (upper, same.then_some(SaveQuestion::Replace))
                    }
                    "new" => (dir.join("new.txt"), None),
                    #[cfg(unix)]
                    "link" | "dangling" => {
                        let link = dir.join("link.txt");
                        let there = to == "link";
                        let file = if there { other } else { dir.join("gone.txt") };
                        std::os::unix::fs::symlink(file, &link).expect("the link");
                        (link, there.then_some(SaveQuestion::Replace))
                    }
                    _ => continue,
                };
                let before = std::fs::read(&target).ok();
                let name = target.to_string_lossy().into_owned();
                type_x(&tabs);
                let mut asked = Vec::new();
                files.save_as_with(
                    &mut tabs,
                    &PluginManager::new(false),
                    (0, 0, 0),
                    |question, _| {
                        asked.push(question);
                        answer
                    },
                    |_, _, _| Some(name.clone()),
                );
                let saved = answer || expected.is_none();
                let after = std::fs::read(&target).ok();
                let doc = tabs.active_doc().expect("the tab");
                let own = if saved { &name } else { &path };
                let tab = (doc.is_dirty(), doc.file_path.as_deref());
                let written = if saved {
                    Some(b"xmine\n".to_vec())
                } else {
                    before
                };
                if asked.iter().copied().ne(expected)
                    || after != written
                    || tab != (!saved, Some(own.as_str()))
                {
                    let after = after.map(|b| String::from_utf8_lossy(&b).into_owned());
                    wrong.push(format!("{to}, {answer}: asked {asked:?}, file {after:?}"));
                }
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
        assert_eq!(wrong, [""; 0], "Save As onto an existing file");
    }

    /// T0251, red first: the real question after FerrisPad's own chooser
    /// (the one it shows on Linux without GTK and zenity), driven by its
    /// buttons: Cancel, which Enter presses, keeps the file; Replace
    /// writes it.
    pub fn a_save_as_in_ferrispads_own_chooser_asks() {
        use fltk::prelude::*;
        use std::rc::Rc;

        /// Press the button of `window` labelled `label`.
        fn press(group: &impl GroupExt, label: &str) -> bool {
            (0..group.children())
                .filter_map(|i| group.child(i))
                .any(|mut child| {
                    if child.label() == label {
                        child.do_callback();
                        return true;
                    }
                    fltk::group::Group::from_dyn_widget(&child).is_some_and(|g| press(&g, label))
                })
        }

        let question = SaveQuestion::Replace.title();
        for (answer, expected) in [("Cancel", "old\n"), ("Replace", "xmine\n")] {
            let (dir, _, mut tabs, mut files, _) = open_bytes("t0251-chooser", b"mine\n");
            std::fs::write(dir.join("a.txt"), b"old\n").expect("fixture");
            type_x(&tabs);
            // What was pressed, and the button with the focus (Enter's).
            let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
            let done = Rc::new(Cell::new(false));
            let (log, stop) = (seen.clone(), done.clone());
            fltk::app::add_timeout3(0.05, move |timeout| {
                if stop.get() {
                    return;
                }
                fltk::app::repeat_timeout3(0.05, timeout);
                for window in fltk::app::windows().unwrap_or_default() {
                    let title = window.label();
                    let button = match title.as_str() {
                        "Save As" => "OK",
                        title if title == question => answer,
                        _ => continue,
                    };
                    if window.shown() {
                        let enter = fltk::app::focus().map(|w| w.label());
                        let mut log = log.borrow_mut();
                        // With its preview on (FLTK's default) the chooser
                        // handles events while it is still opening, and
                        // shows itself again if OK comes then: OK is
                        // pressed until it closes.
                        if title != "Save As" || log.is_empty() {
                            log.push((title, enter));
                        }
                        assert!(press(&window, button), "no button {button}");
                        return;
                    }
                }
            });
            let bg = (43, 48, 59);
            files.save_as_with(
                &mut tabs,
                &PluginManager::new(false),
                bg,
                |question, message| ask_to_save(bg, question, message),
                |_, _, bg| {
                    crate::ui::file_dialogs::show_themed(
                        "Save As",
                        fltk::dialog::FileChooserType::Create,
                        dir.to_str(),
                        Some("a.txt"),
                        bg,
                    )
                    .pop()
                },
            );
            done.set(true);
            let on_disk = std::fs::read_to_string(dir.join("a.txt")).expect("the file");
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(on_disk, expected, "{answer}: what a.txt holds");
            let seen = seen.borrow();
            let titles: Vec<&str> = seen.iter().map(|(title, _)| title.as_str()).collect();
            assert_eq!(titles, ["Save As", question], "{answer}: the windows");
            assert_eq!(seen[1].1.as_deref(), Some("Cancel"), "Enter's button");
        }
    }

    /// Save As, with the dialog answering `to`; the questions asked, each
    /// answered `answer`, and the actions.
    fn save_as_answering(
        files: &mut FileController,
        tabs: &mut TabManager,
        to: &str,
        answer: bool,
    ) -> (usize, Vec<FileAction>) {
        let asked = Cell::new(0);
        let actions = files.save_as_with(
            tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            |_, _| {
                asked.set(asked.get() + 1);
                answer
            },
            |_, _, _| Some(to.to_string()),
        );
        (asked.get(), actions)
    }

    /// T0236: Save As through a link to the tab's own file replaces that
    /// file, whatever the link is called.
    #[cfg(unix)]
    pub fn a_save_as_through_a_link_to_its_own_changed_file_asks() {
        let (dir, path, mut tabs, mut files, _) = open_bytes("t0236-link", b"old\n");
        let link = dir.join("link.txt");
        std::os::unix::fs::symlink(&path, &link).expect("the link");
        type_x(&tabs);
        std::fs::write(&path, b"other text\n").expect("the other program");
        let link = link.to_string_lossy().into_owned();
        let (asked, _) = save_as_answering(&mut files, &mut tabs, &link, false);
        let kept = std::fs::read(&path).expect("the file");
        let _ = std::fs::remove_dir_all(&dir);
        assert_bytes(&kept, b"other text\n", "Save As replaced the changed file");
        assert_eq!(asked, 1, "questions");
    }

    /// T0236, red first: the disk fills up during a save, and the file holds
    /// only the start of the text. The tab has the only whole copy: it shows
    /// unsaved changes, edited or not, and the focus check does not load the
    /// cut file over it. Once there is room, the next Save writes the text
    /// and does not ask about FerrisPad's own cut write. The same for Save
    /// As onto the tab's own file; Save As to another file leaves the tab as
    /// it was. Run in a child process: see `limit_file_size`.
    #[cfg(unix)]
    pub fn a_save_cut_short_keeps_the_text_and_asks_nothing() {
        use crate::app::controllers::session::main_thread_checks::{
            in_cut_short_child, limit_file_size,
        };
        if !in_cut_short_child("a_save_cut_short_keeps_the_text_and_asks_nothing") {
            return;
        }
        let mut wrong = Vec::new();
        for way in ["Save", "Save As", "Save As, another file"] {
            for edited in [false, true] {
                let (dir, path, mut tabs, mut files, _) = open_bytes("t0236-cut", b"old text\n");
                let other = way == "Save As, another file";
                let target = if other {
                    dir.join("copy.txt").to_string_lossy().into_owned()
                } else {
                    path.clone()
                };
                let whole = if edited { "xold text\n" } else { "old text\n" };
                if edited {
                    type_x(&tabs);
                }
                limit_file_size(Some(4));
                let failed = if way == "Save" {
                    save_answering(&mut files, &mut tabs, false).1
                } else {
                    save_as_answering(&mut files, &mut tabs, &target, true).1
                };
                limit_file_size(None);
                assert_eq!(errors(&failed).len(), 1, "{way}: not cut short");
                let cut = std::fs::read(&target).expect("the cut file");
                assert_bytes(&cut, &whole.as_bytes()[..4], way);
                if !other {
                    set_mtime(&path, 1_000);
                }
                let dirty = tabs.active_doc().expect("the tab").is_dirty();
                let shown = failed
                    .iter()
                    .any(|a| matches!(a, FileAction::RebuildTabBar));
                let focus = reported(&mut tabs).len();
                let (asked, _) = save_answering(&mut files, &mut tabs, false);
                let after = std::fs::read_to_string(&path).expect("the file");
                let _ = std::fs::remove_dir_all(&dir);
                let got = (dirty, shown, focus, asked.len(), after.as_str());
                if got != (edited || !other, !other, 0, 0, whole) {
                    wrong.push(format!("{way}, edited {edited}: {got:?}"));
                }
            }
        }
        assert_eq!(
            wrong, [""; 0],
            "(unsaved, tab bar drawn again, told at the focus, asked, the file)"
        );
    }

    /// T0236, red first: the same for a part of a file: its text is unsaved,
    /// and the focus check does not load the cut lines over it.
    #[cfg(unix)]
    pub fn a_part_save_cut_short_keeps_the_text() {
        use crate::app::controllers::session::main_thread_checks::{
            in_cut_short_child, limit_file_size,
        };
        if !in_cut_short_child("a_part_save_cut_short_keeps_the_text") {
            return;
        }
        let mut o = open_part("t0236-cut-part", SIX, Part::Tail(2));
        type_x(&o.tabs);
        let text = active_text(&o.tabs);
        // As when a save hook changed the text: nothing is unsaved, and the
        // save writes other bytes than the file's.
        o.tabs.active_doc().expect("the part").mark_clean();
        let start = SIX.len() as u64 - (text.len() as u64 - 1);
        limit_file_size(Some(start + 3));
        let failed = o.save();
        limit_file_size(None);
        set_mtime(&o.path, 1_000);
        assert_eq!(errors(&failed).len(), 1, "not cut short");
        assert_ne!(o.on_disk(), SIX, "nothing was written");
        assert!(o.tabs.active_doc().expect("the part").is_dirty());
        assert_eq!(active_text(&o.tabs), text);
    }

    /// T0236, red first: another program changed the file and it cannot be
    /// written. Save Anyway writes nothing, so the tab still holds the text
    /// from before the change: the next Save asks again. The focus check
    /// does not, the user was just told.
    #[cfg(unix)]
    pub fn a_save_anyway_that_wrote_nothing_asks_again() {
        use std::os::unix::fs::PermissionsExt;
        for save_as in [false, true] {
            let (dir, path, mut tabs, mut files, _) = open_bytes("t0236-ro", b"old\n");
            type_x(&tabs);
            std::fs::write(&path, b"other text\n").expect("the other program");
            set_mtime(&path, 1_000);
            let mode = |mode| {
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))
                    .expect("chmod")
            };
            mode(0o444);
            if std::fs::OpenOptions::new().write(true).open(&path).is_ok() {
                // Root writes it anyway.
                let _ = std::fs::remove_dir_all(&dir);
                return;
            }
            let (first, failed) = if save_as {
                save_as_answering(&mut files, &mut tabs, &path, true)
            } else {
                let (asked, failed) = save_answering(&mut files, &mut tabs, true);
                (asked.len(), failed)
            };
            let focus = reported(&mut tabs);
            mode(0o644);
            let (again, _) = save_answering(&mut files, &mut tabs, false);
            let kept = std::fs::read(&path).expect("the file");
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!((first, errors(&failed).len()), (1, 1), "Save As: {save_as}");
            assert_bytes(&kept, b"other text\n", "the next Save replaced it");
            assert_eq!(again.len(), 1, "Save As: {save_as}: {again:?}");
            assert_eq!(focus, [], "at the focus, Save As: {save_as}");
        }
    }

    /// T0236: File > New in the only tab (tabs off) forgets the old file.
    pub fn a_new_document_knows_no_file() {
        let (dir, _path, mut tabs, files, _) = open_bytes("t0236-new", b"old\n");
        assert_ne!(
            tabs.active_doc().expect("the tab").disk,
            DiskState::NoFile,
            "the open file"
        );
        files.file_new(&mut tabs, false);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(tabs.active_doc().expect("the tab").disk, DiskState::NoFile);
    }

    /// T0236: what asks nothing. Saves one after the other, a file only
    /// touched (whose focus check reloads nothing over the edit either), a
    /// Reload, a new file's first save, a file that is gone, and "Keep
    /// Mine"; but a change after "Keep Mine" is a new one.
    pub fn an_ordinary_save_asks_nothing() {
        let (dir, path, mut tabs, mut files, _) = open_bytes("t0236-ordinary", b"old\n");
        let id = tabs.active_id().expect("the tab");
        for _ in 0..2 {
            type_x_and_save(&mut tabs, &mut files, &path);
        }
        type_x(&tabs);
        set_mtime(&path, 1_000);
        assert_eq!(reported(&mut tabs), [], "an edited tab, the file touched");
        save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        std::fs::write(&path, b"theirs\n").expect("the other program");
        files.reload_file(id, &mut tabs, u64::MAX);
        let after_reload = type_x_and_save(&mut tabs, &mut files, &path);
        std::fs::remove_file(&path).expect("delete the file");
        let gone = type_x_and_save(&mut tabs, &mut files, &path);

        type_x(&tabs);
        std::fs::write(&path, b"theirs again\n").expect("the other program");
        let now = DiskState::now(std::path::Path::new(&path));
        tabs.active_doc_mut().expect("the tab").keep_mine(now);
        let kept = type_x_and_save(&mut tabs, &mut files, &path);
        type_x(&tabs);
        std::fs::write(&path, b"and again\n").expect("the other program");
        let (asked, _) = save_answering(&mut files, &mut tabs, false);

        // A path that names no file yet, from the command line.
        let new = dir.join("new.txt").to_string_lossy().into_owned();
        files.open_cli_path(new.clone(), &mut tabs, &settings(), (0, 0, 0), true);
        let created = type_x_and_save(&mut tabs, &mut files, &new);
        let _ = std::fs::remove_dir_all(&dir);

        assert_bytes(&after_reload, b"xtheirs\n", "after a Reload");
        assert_bytes(&gone, b"xxtheirs\n", "a file that is gone");
        assert_bytes(&kept, b"xxxxtheirs\n", "after Keep Mine");
        assert_eq!(asked.len(), 1, "a change after Keep Mine: {asked:?}");
        assert_bytes(&created, b"x", "a new file");
    }

    /// T0213, review of #469 (B1), red first: a folder that cannot be read
    /// for a moment is told once, and the tab goes on following its file:
    /// a later change and the deletion are noticed. A Save that finds the
    /// file changed meanwhile asks; one that finds it as it was does not.
    #[cfg(unix)]
    pub fn a_folder_unreadable_for_a_moment_does_not_lose_the_file() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, path, mut tabs, mut files, _) = open_bytes("t0213-folder", b"text\n");
        let id = tabs.active_id().expect("the tab");
        let mode = |mode| {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).expect("chmod")
        };
        let close_folder = |tabs: &mut TabManager| {
            mode(0o000);
            let first = reported(tabs);
            let failed = files.reload_file(id, tabs, u64::MAX);
            let again = reported(tabs);
            mode(0o755);
            (first, errors(&failed).len(), again)
        };
        mode(0o000);
        let root = std::fs::metadata(&path).is_ok();
        mode(0o755);
        if root {
            // Root reads it anyway: the failure never arises.
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let told = close_folder(&mut tabs);
        let back = reported(&mut tabs);
        set_mtime(&path, 1_000);
        let changed = reported(&mut tabs);
        assert_eq!(told, (vec![id], 1, vec![]), "told once");
        assert_eq!(back, [], "the file did not change");
        assert_eq!(changed, [id], "a later change was not noticed");
        files.reload_file(id, &mut tabs, u64::MAX);
        let told_again = close_folder(&mut tabs);
        // Changed before any focus: Save finds out.
        std::fs::write(&path, b"other\n").expect("change the file");
        type_x(&tabs);
        let (asked, _) = save_answering(&mut files, &mut tabs, false);
        std::fs::write(&path, b"text\n").expect("change it back");
        save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        std::fs::remove_file(&path).expect("delete the file");
        let gone = FileController::check_external_modifications(&mut tabs);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(told_again, (vec![id], 1, vec![]), "told once each time");
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert!(
            matches!(gone[..], [(_, _, _, ExternalChange::Deleted)]),
            "the deletion was not noticed"
        );
    }

    /// T0213, review of #469 (N1), red first: Save and Save As refuse a
    /// path that is not a regular file. A FIFO blocked the window until
    /// somebody read it (here a thread does, so that the check fails
    /// instead of hanging).
    #[cfg(unix)]
    pub fn a_save_never_opens_a_fifo() {
        let (dir, path, mut tabs, mut files, _) = open_bytes("t0213-fifo", b"text\n");
        std::fs::remove_file(&path).expect("remove the file");
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(made.is_ok_and(|s| s.success()), "mkfifo");
        let (tx, rx) = std::sync::mpsc::channel();
        let fifo = path.clone();
        std::thread::spawn(move || {
            while let Ok(bytes) = std::fs::read(&fifo) {
                let _ = tx.send(bytes);
            }
        });
        type_x(&tabs);
        let save = save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        let target = path.clone();
        let save_as = files.save_as_with(
            &mut tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            never_asked,
            |_, _, _| Some(target),
        );
        let written = rx.recv_timeout(std::time::Duration::from_millis(300)).ok();
        let dirty = tabs.active_doc().expect("the tab").is_dirty();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(written, None, "the FIFO was written");
        for (what, actions) in [("Save", save), ("Save As", save_as)] {
            let [message] = errors(&actions)[..] else {
                panic!("{what} was not refused: {:?}", errors(&actions));
            };
            assert!(message.contains("not a regular file"), "{what}: {message}");
        }
        assert!(dirty, "the text shows as saved");
    }

    /// T0213, second review of #469 (N5), red first: a file opened next to
    /// the empty tab that stands for unreadable edits does not replace it:
    /// closing it is how they are discarded. An ordinary one is replaced.
    pub fn an_opened_file_does_not_replace_the_tab_of_unread_edits() {
        let dir = scratch_dir("t0213-replace");
        let file = dir.join("a.txt");
        std::fs::write(&file, "one\ntwo\n").expect("fixture");
        let path = file.to_string_lossy().into_owned();
        let mut wrong = Vec::new();
        for unread in [false, true] {
            for way in ["whole", "large", "part"] {
                let (sender, _receiver) = fltk::app::channel::<Message>();
                let mut tabs = TabManager::new(sender);
                let id = tabs.add_untitled();
                if unread {
                    let doc = tabs.doc_by_id_mut(id).expect("the empty tab");
                    doc.unread_edits
                        .push(crate::app::domain::document::UnreadEdits {
                            temp_file: "0.tmp".to_string(),
                            tab: "Untitled".to_string(),
                        });
                }
                let mut files = FileController::default();
                match way {
                    "whole" => {
                        files.open_file(path.clone(), &mut tabs, &settings(), (0, 0, 0), true);
                    }
                    "large" => {
                        let mut buffer = fltk::text::TextBuffer::default();
                        buffer.set_text("one\ntwo\n");
                        files.open_large_file_buffer(
                            path.clone(),
                            buffer,
                            (DiskFormat::default(), DiskState::stat(&file)),
                            &mut tabs,
                            true,
                            &Cleared(()),
                        );
                    }
                    _ => {
                        let tail = PartKind::Tail { lines: 1 };
                        open_kind(&mut files, &mut tabs, &path, tail, true);
                    }
                }
                if tabs.doc_by_id(id).is_some() != unread || tabs.count() != 1 + usize::from(unread)
                {
                    wrong.push((way, unread));
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(wrong, [], "(way, unread edits): the empty tab");
    }

    /// T0213, review of #469 (N4): after a failed Reload, a Save does not
    /// ask about a file that is gone (there is nothing to replace), nor
    /// about a part, whose save checks its own bytes and refuses.
    pub fn a_save_after_a_failed_reload_asks_only_when_it_would_replace() {
        let (dir, path, mut tabs, mut files, _) = open_bytes("t0213-ask-gone", b"old\n");
        let id = tabs.active_id().expect("the tab");
        std::fs::write(&path, b"longer than the limit\n").expect("change the file");
        set_mtime(&path, 1_000);
        files.reload_file(id, &mut tabs, 10);
        std::fs::remove_file(&path).expect("delete the file");
        save_unasked(&mut files, &mut tabs, &PluginManager::new(false));
        let written = std::fs::read(&path).expect("the file");
        let _ = std::fs::remove_dir_all(&dir);
        assert_bytes(&written, b"old\n", "the save of a deleted file");

        let mut o = open_part("t0213-ask-part", SIX, Part::Tail(2));
        o.append(b"caf\xe9 7\n");
        set_mtime(&o.path, 1_000);
        let id = o.tabs.active_id().expect("the part");
        o.files.reload_file(id, &mut o.tabs, u64::MAX);
        type_x(&o.tabs);
        let saved = save_unasked(&mut o.files, &mut o.tabs, &PluginManager::new(false));
        assert!(!shows_error(&saved), "{:?}", errors(&saved));
    }

    /// T0221: Reopen with Encoding asks before it discards unsaved
    /// changes, and Cancel keeps them; a part of a file and an untitled tab
    /// are refused, and so is a part's Save with Encoding.
    pub fn encoding_reopen_asks_first_and_refuses_a_part() {
        const LATIN: &[u8] = b"caf\xE9\n";
        let (dir, _path, mut tabs, files, _) = open_bytes("enc-reopen-dirty", LATIN);
        type_x(&tabs);
        let (asked_cancel, _) =
            reopen_answering(&files, &mut tabs, TextEncoding::Windows1252, false);
        let kept = active_text(&tabs);
        let label_kept = encoding_label(&tabs);
        let (asked_yes, _) = reopen_answering(&files, &mut tabs, TextEncoding::Windows1252, true);
        let reopened = active_text(&tabs);
        let clean = !tabs.active_doc().expect("the document").is_dirty();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(asked_cancel.len(), 1, "a dirty tab did not ask");
        assert!(
            asked_cancel[0].contains("unsaved changes") && asked_cancel[0].contains("Windows-1252"),
            "{asked_cancel:?}"
        );
        assert_eq!(kept, "xcaf\u{FFFD}\n", "Cancel lost the edit");
        assert_eq!(label_kept, "UTF-8 (invalid bytes)");
        assert_eq!(asked_yes.len(), 1);
        assert_eq!(reopened, "café\n");
        assert!(clean, "the reopened text shows unsaved changes");

        let mut o = open_part("enc-part", SIX, Part::Tail(2));
        let (asked, reopen) =
            reopen_answering(&o.files, &mut o.tabs, TextEncoding::Windows1252, true);
        let save = save_in(
            &mut o.files,
            &mut o.tabs,
            SaveEncoding {
                encoding: TextEncoding::Utf16Le,
                bom: true,
            },
        );
        assert!(asked.is_empty());
        assert_eq!(errors(&reopen), [PART_ENCODING_REFUSAL]);
        assert_eq!(errors(&save), [PART_ENCODING_REFUSAL]);
        assert_eq!(encoding_label(&o.tabs), "UTF-8");

        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut untitled = TabManager::new(sender);
        untitled.add_untitled();
        let (asked, actions) =
            reopen_answering(&files, &mut untitled, TextEncoding::Windows1252, true);
        assert!(asked.is_empty());
        assert_eq!(
            errors(&actions).len(),
            1,
            "an untitled tab: {actions:?}",
            actions = errors(&actions)
        );
    }

    // ===== T0208: a tail or a chunk keeps its line endings =====

    /// T0208, red first: a tail or a chunk of a CRLF file shows its lines
    /// as a whole open shows them, and typing one character and saving
    /// changes only that character: every CRLF stays, and so does the
    /// range's last line ending. The chunk's label keeps its line numbers.
    pub fn a_crlf_tail_or_chunk_keeps_its_line_endings() {
        const CRLF: &[u8] = b"one\r\ntwo\r\nthree\r\nfour\r\n";
        let (dir, _path, tabs, _files, _) = open_bytes("crlf-whole", CRLF);
        let whole = active_text(&tabs);
        let _ = std::fs::remove_dir_all(&dir);
        for (tabs_enabled, chunk) in [(true, false), (false, false), (true, true), (false, true)] {
            let what = format!("tabs {tabs_enabled}, chunk {chunk}");
            let dir = scratch_dir(&format!("crlf-part-{tabs_enabled}-{chunk}"));
            let file = dir.join("crlf.txt");
            std::fs::write(&file, CRLF).expect("fixture");
            let path = file.to_string_lossy().into_owned();
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let mut files = FileController::default();
            let kind = if chunk {
                PartKind::Lines { first: 2, last: 3 }
            } else {
                PartKind::Tail { lines: 2 }
            };
            let part = open_kind(&mut files, &mut tabs, &path, kind, tabs_enabled);
            let (start, end) = (part.start as usize, part.end as usize);
            let label = tabs
                .active_doc()
                .expect("the document")
                .display_name
                .clone();
            let text = active_text(&tabs);
            let on_disk = type_x_and_save(&mut tabs, &mut files, &path);
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(
                text,
                whole[start..end],
                "{what}: the range does not show what a whole open shows"
            );
            if chunk {
                assert_eq!(label, "crlf.txt (lines 2-3)", "{what}: the label");
            }
            let mut expected = CRLF[..start].to_vec();
            expected.extend_from_slice(&with_x(&CRLF[start..]));
            assert_bytes(
                &on_disk,
                &expected,
                &format!("{what}: the save changed more than the typed x"),
            );
        }
    }

    /// Opens lines `first..=last` of `bytes` (written to a fresh file) as a
    /// chunk, types `x` at its start and saves; the chunk's text, its
    /// `(start_byte, end_byte)` and the file's bytes after the save.
    fn chunk_typed_and_saved(
        name: &str,
        bytes: &[u8],
        first: usize,
        last: usize,
    ) -> (String, (usize, usize), Vec<u8>) {
        let dir = scratch_dir(name);
        let file = dir.join("chunk.txt");
        std::fs::write(&file, bytes).expect("fixture");
        let path = file.to_string_lossy().into_owned();
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let mut files = FileController::default();
        let part = open_kind(
            &mut files,
            &mut tabs,
            &path,
            PartKind::Lines { first, last },
            true,
        );
        let (start, end) = (part.start, part.end);
        let text = active_text(&tabs);
        let on_disk = type_x_and_save(&mut tabs, &mut files, &path);
        let _ = std::fs::remove_dir_all(&dir);
        (text, (start as usize, end as usize), on_disk)
    }

    /// Open Lines `first`-`last` of `app.log`, holding `bytes`, as the File
    /// Too Large dialog asks for them: the errors shown, the tab's name and
    /// its text.
    fn open_lines(
        name: &str,
        bytes: &[u8],
        first: usize,
        last: usize,
    ) -> (Vec<String>, String, String) {
        let dir = scratch_dir(name);
        let file = dir.join("app.log");
        std::fs::write(&file, bytes).expect("fixture");
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let actions = FileController::default().open_part(
            file.to_string_lossy().into_owned(),
            PartKind::Lines { first, last },
            u64::MAX,
            &mut tabs,
            true,
            &Cleared(()),
        );
        let _ = std::fs::remove_dir_all(&dir);
        let told = errors(&actions).into_iter().map(str::to_string).collect();
        let label = tabs.active_doc().expect("a tab").display_name.clone();
        (told, label, active_text(&tabs))
    }

    /// `n` numbered lines.
    fn numbered(n: usize) -> Vec<u8> {
        (1..=n)
            .flat_map(|i| format!("line {i}\n").into_bytes())
            .collect()
    }

    /// T0215, red first: Open Lines wholly past the file's last line opens
    /// no tab and says how many lines the file has. (It opened an empty tab
    /// named after lines that do not exist.)
    pub fn open_lines_past_the_end_is_refused_with_the_line_count() {
        for (bytes, first, last, told) in [
            (
                numbered(1000),
                900_000,
                900_010,
                "'app.log' has 1,000 lines, so lines 900000-900010 were not opened.",
            ),
            (
                numbered(1000),
                1001,
                1001,
                "'app.log' has 1,000 lines, so line 1001 was not opened.",
            ),
            (
                // No line end at the end: the last line counts too.
                b"one\ntwo".to_vec(),
                3,
                4,
                "'app.log' has 2 lines, so lines 3-4 were not opened.",
            ),
            (
                b"one\n".to_vec(),
                2,
                4,
                "'app.log' has 1 line, so lines 2-4 were not opened.",
            ),
        ] {
            assert_eq!(
                open_lines("t0215-past", &bytes, first, last),
                (
                    vec![told.to_string()],
                    "Untitled".to_string(),
                    String::new()
                ),
                "lines {first}-{last}"
            );
        }
    }

    /// T0215, red first: Open Lines from line 0, or from a line after the
    /// last one asked for, opens no tab and says why. (It opened an empty
    /// tab with that name, whose save wrote at the start of the file.)
    pub fn open_lines_of_no_range_is_refused() {
        for (first, last, told) in [
            (
                10,
                5,
                "Line 10 comes after line 5, so lines 10-5 of 'app.log' were not opened.",
            ),
            (
                0,
                5,
                "Line numbers start at 1, so lines 0-5 of 'app.log' were not opened.",
            ),
            (
                0,
                0,
                "Line numbers start at 1, so line 0 of 'app.log' was not opened.",
            ),
        ] {
            assert_eq!(
                open_lines("t0215-no-range", &numbered(20), first, last),
                (
                    vec![told.to_string()],
                    "Untitled".to_string(),
                    String::new()
                ),
                "lines {first}-{last}"
            );
        }
    }

    /// T0215, red first: Open Lines partly past the file's last line names
    /// the tab up to that line, with or without a line end at the end. (It
    /// named the last line asked for.)
    pub fn open_lines_partly_past_the_end_names_the_last_line() {
        let ends = numbered(10_000);
        let cut = ends[..ends.len() - 1].to_vec();
        for (what, bytes) in [("a line end at the end", ends), ("no line end", cut)] {
            for (first, last, named) in [
                (9_990, 10_010, "app.log (lines 9990-10000)"),
                (9_990, 10_000, "app.log (lines 9990-10000)"),
                (10_000, 10_001, "app.log (lines 10000-10000)"),
                (3, 4, "app.log (lines 3-4)"),
            ] {
                let (told, label, text) = open_lines("t0215-partly", &bytes, first, last);
                assert_eq!(
                    (told, label.as_str()),
                    (vec![], named),
                    "{what}, lines {first}-{last}"
                );
                assert!(
                    text.starts_with(&format!("line {first}\n")) || text == format!("line {first}"),
                    "{what}, lines {first}-{last}: the text {:?}",
                    text.lines().next()
                );
            }
        }
    }

    /// T0215, red first: the Reload of lines the file no longer has. Wholly
    /// past the end, the tab keeps the lines it had and the user is told,
    /// once; partly past it, the tab names the lines it holds now. (The
    /// first emptied the tab without a word; both kept the old name.)
    pub fn reload_of_lines_past_the_end_names_only_lines_that_exist() {
        let mut o = open_part("t0215-reload-past", SIX, Part::Lines(3, 6));
        let opened = o.shown();
        let id = o.tabs.active_id().expect("the part's tab");
        o.rewrite(&SIX[..14]);
        set_mtime(&o.path, 1000);
        let actions = o.files.reload_file(id, &mut o.tabs, u64::MAX);
        assert_eq!(
            errors(&actions),
            [
                "'app.log' now has 2 lines, so lines 3-6 were not reloaded: the tab keeps the lines it had."
            ]
        );
        assert_eq!(o.shown(), opened, "the tab changed");
        assert!(reported(&mut o.tabs).is_empty(), "told again at the focus");

        o.rewrite(&SIX[..28]);
        let actions = o.files.reload_file(id, &mut o.tabs, u64::MAX);
        assert!(!shows_error(&actions), "the reload failed");
        let (label, text, ..) = o.shown();
        assert_eq!(
            (label.as_str(), text.as_str()),
            ("app.log (lines 3-4)", "line 3\nline 4\n")
        );
    }

    /// T0215, red first: Save As of a part to a file that FerrisPad may
    /// write but not read, so it cannot tell whether that is the part's own
    /// file. Nothing is written, and the message says just that. (It said
    /// the target was the part's own file.)
    #[cfg(unix)]
    pub fn save_as_of_a_part_over_a_file_it_cannot_compare_says_so() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &std::path::Path, mode| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("chmod")
        };
        let mut o = open_part("t0215-save-as-unknown", SIX, Part::Tail(2));
        let target = o.dir.join("locked.log");
        std::fs::write(&target, b"other\n").expect("fixture");
        mode(&target, 0o200);
        if std::fs::File::open(&target).is_ok() {
            // Root reads it anyway: there is nothing FerrisPad cannot tell.
            return;
        }
        type_x(&o.tabs);
        let to = target.to_string_lossy().into_owned();
        let actions = o.files.save_as_with(
            &mut o.tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            never_asked,
            move |_, _, _| Some(to),
        );
        mode(&target, 0o600);
        assert_eq!(
            errors(&actions),
            [
                "FerrisPad could not check whether 'locked.log' is the file these lines were read from, so nothing was saved.\n\nChoose another name to keep your edit in another file."
            ]
        );
        assert_refused(&o, &actions, SIX, "Save As over a file it cannot read");
        assert_bytes(
            &std::fs::read(&target).expect("the target"),
            b"other\n",
            "the target changed",
        );
    }

    /// T0208, red first: a byte that is not UTF-8 before a chunk does not
    /// stop the chunk from opening (it was refused), and the save changes
    /// only what was typed: the byte before the range stays as it was.
    pub fn a_chunk_after_a_byte_that_is_not_utf8_opens() {
        const FILE: &[u8] = b"caf\xe9 1\r\nline 2\r\nline 3\r\n";
        let (text, (start, end), on_disk) = chunk_typed_and_saved("chunk-after-latin1", FILE, 2, 2);
        assert_eq!(text, "line 2\r\n", "the chunk's text");
        assert_eq!((start, end), (8, 16), "the chunk's byte range");
        let mut expected = FILE[..start].to_vec();
        expected.extend_from_slice(&with_x(&FILE[start..]));
        assert_bytes(
            &on_disk,
            &expected,
            "the save changed more than the typed x",
        );
    }

    /// T0208, red first: a tail or a chunk whose own bytes are not UTF-8 is
    /// refused, as a whole open refuses such a file (orchestrator, on
    /// ferrispad-a0's review): showing U+FFFD would make its save rewrite
    /// bytes nobody edited. Nothing is written to the file.
    pub fn a_chunk_with_a_byte_that_is_not_utf8_is_refused() {
        const FILE: &[u8] = b"line 1\r\ncaf\xe9 2\r\nline 3\r\n";
        let dir = scratch_dir("chunk-with-latin1");
        let file = dir.join("latin1.txt");
        std::fs::write(&file, FILE).expect("fixture");
        let chunk = read_chunk(&file, 2, 2, u64::MAX).map(|(text, ..)| text);
        let tail = read_tail(&file, 2, u64::MAX).map(|(text, _)| text);
        let on_disk = std::fs::read(&file).expect("the file is still there");
        let _ = std::fs::remove_dir_all(&dir);
        for (what, read) in [("the chunk", chunk), ("the tail", tail)] {
            let err = read.expect_err(&format!("{what} opened with a byte that is not UTF-8"));
            assert_eq!(
                (err.kind(), err.to_string()),
                (
                    std::io::ErrorKind::InvalidData,
                    "the lines asked for are not valid UTF-8".to_string()
                ),
                "{what}"
            );
        }
        assert_bytes(&on_disk, FILE, "the file changed");
    }

    // ===== T0209: a partial save keeps what changed on disk =====

    /// Six numbered lines, 7 bytes each: line `n` is bytes `7(n-1)..7n`.
    const SIX: &[u8] = b"line 1\nline 2\nline 3\nline 4\nline 5\nline 6\n";

    /// A part of a file, opened as FerrisPad opens it.
    #[derive(Clone, Copy, Debug)]
    enum Part {
        /// The last `n` lines: Open Tail.
        Tail(usize),
        /// Lines `first..=last`: Open Lines.
        Lines(usize, usize),
        /// The bytes `start..end`, cut anywhere: the read-only viewer's
        /// Open, which cuts its page by bytes.
        Page(usize, usize),
    }

    /// A part of `app.log`, open in a tab. The file's folder goes with it.
    struct OpenPart {
        dir: std::path::PathBuf,
        path: String,
        tabs: TabManager,
        files: FileController,
    }

    impl OpenPart {
        /// The file's bytes now; empty when it is gone.
        fn on_disk(&self) -> Vec<u8> {
            std::fs::read(&self.path).unwrap_or_default()
        }

        /// Another program writes `bytes` as the whole file.
        fn rewrite(&self, bytes: &[u8]) {
            std::fs::write(&self.path, bytes).expect("rewrite the file");
        }

        /// Another program appends `bytes` to the file, as a logger does.
        fn append(&self, bytes: &[u8]) {
            use std::io::Write;
            std::fs::OpenOptions::new()
                .append(true)
                .open(&self.path)
                .and_then(|mut f| f.write_all(bytes))
                .expect("append to the file");
        }

        /// "Keep Mine" in the File Changed on Disk prompt: the tab takes
        /// the file's mtime now and keeps its text.
        fn keep_mine(&mut self) {
            let mtime = std::fs::metadata(&self.path)
                .ok()
                .and_then(|m| m.modified().ok());
            if let Some(doc) = self.tabs.active_doc_mut() {
                doc.disk_mtime = mtime;
            }
        }

        /// Ctrl+S; the save's actions.
        fn save(&mut self) -> Vec<FileAction> {
            save_unasked(&mut self.files, &mut self.tabs, &PluginManager::new(false))
        }

        /// Types `x` at the start of the part and saves it.
        fn type_x_and_save(&mut self) -> Vec<FileAction> {
            type_x(&self.tabs);
            self.save()
        }

        /// Opens `part` of the file, as the File Too Large dialog (a tail,
        /// lines) and the read-only viewer (a page) open it.
        fn open(&mut self, part: Part) {
            let path = self.path.clone();
            let file = std::path::Path::new(&path);
            match part {
                Part::Tail(lines) => {
                    open_kind(
                        &mut self.files,
                        &mut self.tabs,
                        &path,
                        PartKind::Tail { lines },
                        true,
                    );
                }
                Part::Lines(first, last) => {
                    open_kind(
                        &mut self.files,
                        &mut self.tabs,
                        &path,
                        PartKind::Lines { first, last },
                        true,
                    );
                }
                Part::Page(start, end) => {
                    // As the viewer's Open builds its request.
                    let bytes = std::fs::read(file).expect("read the page");
                    let page = &bytes[start..end];
                    let first = 1 + bytes[..start].iter().filter(|&&b| b == b'\n').count();
                    let last = first + page.iter().filter(|&&b| b == b'\n').count();
                    self.files.open_part_content(
                        path.clone(),
                        String::from_utf8_lossy(page).into_owned(),
                        FilePart::new(start as u64, page, PartKind::Lines { first, last }),
                        &mut self.tabs,
                        true,
                        &Cleared(()),
                    );
                }
            }
        }
    }

    impl Drop for OpenPart {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Writes `bytes` to a fresh `app.log` and opens `part` of it in a tab.
    fn open_part(name: &str, bytes: &[u8], part: Part) -> OpenPart {
        let dir = scratch_dir(name);
        let file = dir.join("app.log");
        std::fs::write(&file, bytes).expect("fixture");
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let mut opened = OpenPart {
            dir,
            path: file.to_string_lossy().into_owned(),
            tabs,
            files: FileController::default(),
        };
        opened.open(part);
        opened
    }

    /// `bytes` with an `x` typed at byte `at`.
    fn x_at(bytes: &[u8], at: usize) -> Vec<u8> {
        let mut out = bytes[..at].to_vec();
        out.extend_from_slice(&with_x(&bytes[at..]));
        out
    }

    fn shows_error(actions: &[FileAction]) -> bool {
        actions
            .iter()
            .any(|a| matches!(a, FileAction::ShowError(_)))
    }

    /// The save wrote nothing (the file still holds `on_disk`, what the
    /// other program left there), told the user, and kept the edit unsaved.
    fn assert_refused(o: &OpenPart, actions: &[FileAction], on_disk: &[u8], what: &str) {
        assert_bytes(
            &o.on_disk(),
            on_disk,
            &format!("{what}: the save wrote over the file"),
        );
        assert!(shows_error(actions), "{what}: the user was not told");
        assert!(
            o.tabs.active_doc().expect("the document").is_dirty(),
            "{what}: the edit is marked as saved"
        );
    }

    /// T0209, red first: another program appends lines after a tail was
    /// opened, the user answers "Keep Mine" and saves. The edit is saved,
    /// and the appended lines are still in the file, byte for byte (the
    /// save truncated the file at the end of the tail).
    pub fn partial_save_a_tail_keeps_lines_appended_after_the_open() {
        let mut o = open_part("t0209-tail-append", SIX, Part::Tail(2));
        o.append(b"appended 1\nappended 2\n");
        let grown = o.on_disk();
        o.keep_mine();
        let actions = o.type_x_and_save();
        assert_bytes(
            &o.on_disk(),
            &x_at(&grown, 28),
            "the appended lines are not kept",
        );
        assert!(!shows_error(&actions), "the save failed");
    }

    /// T0209, red first: the file was replaced by a shorter one (a log
    /// rotation) after its tail was opened, still longer than the tail's
    /// start. The save writes nothing over the new file and says so (it
    /// wrote the old tail over the new file's end).
    pub fn partial_save_a_tail_of_a_rotated_file_writes_nothing() {
        const ROTATED: &[u8] = b"rotated 1\nrotated 2\nrotated 3\n";
        let mut o = open_part("t0209-tail-rotated", SIX, Part::Tail(2));
        o.rewrite(ROTATED);
        let actions = o.type_x_and_save();
        assert_refused(&o, &actions, ROTATED, "a rotated file");
    }

    /// T0209, red first: the file was truncated to nothing after its tail
    /// was opened. The save writes nothing (the tail's start lay past the
    /// file's end) and says so.
    pub fn partial_save_a_tail_of_a_truncated_file_writes_nothing() {
        let mut o = open_part("t0209-tail-truncated", SIX, Part::Tail(2));
        o.rewrite(b"");
        let actions = o.type_x_and_save();
        assert_refused(&o, &actions, b"", "a truncated file");
    }

    /// T0209, red first: a line was inserted before a chunk after it was
    /// opened. The save writes nothing at the old offsets, which now hold
    /// other lines, and says so.
    pub fn partial_save_a_chunk_after_a_line_inserted_before_it_writes_nothing() {
        let mut o = open_part("t0209-chunk-insert", SIX, Part::Lines(3, 4));
        let mut now = b"line 0\n".to_vec();
        now.extend_from_slice(SIX);
        o.rewrite(&now);
        let actions = o.type_x_and_save();
        assert_refused(&o, &actions, &now, "a line inserted before the lines");
    }

    /// T0209, red first: the chunk's own bytes changed on disk after it was
    /// opened. The save writes nothing over them and says so.
    pub fn partial_save_a_chunk_whose_own_bytes_changed_writes_nothing() {
        let mut o = open_part("t0209-chunk-own", SIX, Part::Lines(3, 4));
        let now = b"line 1\nline 2\nLINE 3\nline 4\nline 5\nline 6\n";
        o.rewrite(now);
        let actions = o.type_x_and_save();
        assert_refused(&o, &actions, now, "the lines changed on disk");
    }

    /// T0209 guard (passes before the fix): bytes after a chunk changed on
    /// disk, the chunk's own bytes and every byte before them did not.
    /// Decision: that save is safe, it replaces exactly the bytes the user
    /// saw. The edit is saved and the new bytes after it are kept.
    pub fn partial_save_a_chunk_with_bytes_changed_after_it_saves_the_edit() {
        let mut o = open_part("t0209-chunk-after", SIX, Part::Lines(2, 3));
        let mut now = SIX[..35].to_vec();
        now.extend_from_slice(b"LINE 6 changed\nline 7\n");
        o.rewrite(&now);
        let actions = o.type_x_and_save();
        assert_bytes(
            &o.on_disk(),
            &x_at(&now, 7),
            "the edit is not saved, or the new lines after it are lost",
        );
        assert!(!shows_error(&actions), "the save failed");
    }

    /// T0209, red first: a page opened from the read-only viewer (cut inside
    /// a line) follows the same rule as Open Lines: after a line is inserted
    /// before the page, its save writes nothing at the old offsets and says
    /// so.
    pub fn partial_save_a_viewer_page_after_a_line_inserted_before_it_writes_nothing() {
        let mut o = open_part("t0209-page-insert", SIX, Part::Page(10, 31));
        let mut now = b"line 0\n".to_vec();
        now.extend_from_slice(SIX);
        o.rewrite(&now);
        let actions = o.type_x_and_save();
        assert_refused(&o, &actions, &now, "a line inserted before the page");
    }

    /// T0209, red first: a part saved twice, its length changed by the
    /// first save. The second save replaces what the first one wrote (the
    /// chunk's end stayed where it was before the first save).
    pub fn partial_save_a_part_saved_twice_keeps_its_range() {
        for (part, start) in [(Part::Tail(2), 28), (Part::Lines(2, 3), 7)] {
            let what = format!("{part:?}");
            let mut o = open_part(&format!("t0209-twice-{start}"), SIX, part);
            o.type_x_and_save();
            let actions = o.type_x_and_save();
            assert_bytes(
                &o.on_disk(),
                &x_at(&x_at(SIX, start), start),
                &format!("{what}: the second save did not replace the first one"),
            );
            assert!(!shows_error(&actions), "{what}: the second save failed");
        }
    }

    /// T0209, red first: a tail saved as another file is that file, whole:
    /// the next save writes the whole copy and leaves the first file alone
    /// (it wrote at the tail's offset in the copy).
    pub fn partial_save_a_part_saved_as_another_file_is_that_whole_file() {
        let mut o = open_part("t0209-save-as", SIX, Part::Tail(2));
        let copy = o.dir.join("copy.log").to_string_lossy().into_owned();
        let to = copy.clone();
        o.files.save_as_with(
            &mut o.tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            never_asked,
            move |_, _, _| Some(to),
        );
        o.type_x_and_save();
        assert_bytes(
            &std::fs::read(&copy).unwrap_or_default(),
            b"xline 5\nline 6\n",
            "the copy is not the tail with the typed x",
        );
        assert_bytes(&o.on_disk(), SIX, "the first file changed");
    }

    /// T0209 guard (passes before the fix): the file was deleted after a
    /// part was opened. The save writes nothing (no file holding only the
    /// part at its old offset), says so, and keeps the edit for Save As.
    pub fn partial_save_after_the_file_was_deleted_writes_nothing() {
        for (part, n) in [(Part::Tail(2), 1), (Part::Lines(2, 3), 2)] {
            let what = format!("{part:?}");
            let mut o = open_part(&format!("t0209-deleted-{n}"), SIX, part);
            std::fs::remove_file(&o.path).expect("delete the file");
            let actions = o.type_x_and_save();
            assert!(
                !std::path::Path::new(&o.path).exists(),
                "{what}: the save created the file"
            );
            let told = actions.iter().find_map(|a| match a {
                FileAction::ShowError(message) => Some(message.as_str()),
                _ => None,
            });
            assert_eq!(
                told,
                Some(
                    "'app.log' no longer exists, so nothing was saved.\n\n\
                     Use Save As to keep your edit in another file."
                ),
                "{what}: the user was not told the file is gone"
            );
            assert!(
                o.tabs.active_doc().expect("the document").is_dirty(),
                "{what}: the edit is marked as saved"
            );
        }
    }

    /// T0209 review (ferrispad-a0): a part read again by Reload takes off a
    /// byte order mark only when it starts at byte 0, as its open does: a
    /// tail of the whole file shows no BOM and saves it back, a later tail
    /// whose first line starts with U+FEFF keeps it as text.
    pub fn partial_save_a_reloaded_part_keeps_a_bom_only_at_byte_0() {
        let late = with_bom("Port: 64839\r\n\u{FEFF}second line\r\n".as_bytes());
        for (what, bytes, lines, shown, saved) in [
            (
                "a tail from byte 0",
                with_bom(BOM_REST),
                2,
                "Port: 64839\r\nsecond line\r\n",
                with_bom(&with_x(BOM_REST)),
            ),
            (
                "a later tail",
                late.clone(),
                1,
                "\u{FEFF}second line\r\n",
                x_at(&late, BOM.len() + 13),
            ),
        ] {
            let mut o = open_part(
                &format!("t0209-reload-bom-{lines}"),
                &bytes,
                Part::Tail(lines),
            );
            let id = o.tabs.active_id().expect("the part");
            o.files.reload_file(id, &mut o.tabs, u64::MAX);
            assert_eq!(active_text(&o.tabs), shown, "{what}: the reloaded text");
            o.type_x_and_save();
            assert_bytes(
                &o.on_disk(),
                &saved,
                &format!("{what}: the save after the reload"),
            );
        }
    }

    /// T0209: a part changed on disk is noticed when the window gets the
    /// focus, with tabs on and off, like a whole file (a part had no mtime,
    /// so the check skipped it: no prompt, no reload).
    pub fn partial_save_a_changed_part_is_noticed_on_focus() {
        for tabs_enabled in [true, false] {
            let dir = scratch_dir(&format!("t0209-focus-{tabs_enabled}"));
            let file = dir.join("app.log");
            std::fs::write(&file, SIX).expect("fixture");
            let path = file.to_string_lossy().into_owned();
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let mut files = FileController::default();
            open_kind(
                &mut files,
                &mut tabs,
                &path,
                PartKind::Tail { lines: 2 },
                tabs_enabled,
            );
            let unchanged = FileController::check_external_modifications(&mut tabs).len();
            std::fs::write(&file, b"rotated\n").expect("rewrite");
            // Another mtime than the open's, whatever the clock's grain.
            std::fs::File::options()
                .write(true)
                .open(&file)
                .and_then(|f| f.set_modified(std::time::UNIX_EPOCH))
                .expect("set the mtime");
            let changed: Vec<_> = FileController::check_external_modifications(&mut tabs)
                .into_iter()
                .map(|(id, ..)| id)
                .collect();
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(
                unchanged, 0,
                "tabs {tabs_enabled}: an unchanged part was reported"
            );
            assert_eq!(
                changed,
                vec![tabs.active_id().expect("the part")],
                "tabs {tabs_enabled}: the changed part was not noticed"
            );
        }
    }

    /// Gives the file another mtime than any it had, whatever the clock's
    /// grain: what the focus check compares.
    fn set_mtime(path: &str, secs: u64) {
        std::fs::File::options()
            .write(true)
            .open(path)
            .and_then(|f| {
                f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))
            })
            .expect("set the mtime");
    }

    /// The tabs the focus check reports as changed on disk.
    fn reported(tabs: &mut TabManager) -> Vec<DocumentId> {
        FileController::check_external_modifications(tabs)
            .into_iter()
            .map(|(id, ..)| id)
            .collect()
    }

    /// The open tabs' names, in order, and the active one's.
    fn names(tabs: &TabManager) -> (Vec<&str>, &str) {
        let open = tabs.documents().iter().map(|d| d.display_name.as_str());
        let active = tabs.active_doc().expect("a document");
        (open.collect(), &active.display_name)
    }

    /// Runs the tab switch `actions` asks for, as AppState does.
    fn switch(tabs: &mut TabManager, actions: &[FileAction]) {
        for action in actions {
            if let FileAction::SwitchToDocument(id) = action {
                tabs.set_active(*id);
            }
        }
    }

    /// T0241, red first: with the tail of a file open, opening the file
    /// opens all of it in a tab of its own, read at once, streamed or named
    /// on the command line (it went to the tail's tab). Opened again, it is
    /// that tab. A change saved from one is noticed by the other.
    pub fn whole_file_opens_next_to_its_part() {
        for way in ["open", "streamed", "command line"] {
            let mut o = open_part("t0241-whole", SIX, Part::Tail(2));
            assert_eq!(
                o.tabs.find_by_path(&o.path),
                o.tabs.active_id(),
                "{way}: a reload by path misses a part open alone"
            );
            for time in ["first", "second"] {
                let path = o.path.clone();
                let actions = match way {
                    "open" => o
                        .files
                        .open_file(path, &mut o.tabs, &settings(), (0, 0, 0), true),
                    "streamed" => {
                        let mut buffer = fltk::text::TextBuffer::default();
                        buffer.set_text(std::str::from_utf8(SIX).expect("text"));
                        let disk = DiskState::stat(std::path::Path::new(&path));
                        o.files.open_large_file_buffer(
                            path,
                            buffer,
                            (DiskFormat::default(), disk),
                            &mut o.tabs,
                            true,
                            &Cleared(()),
                        )
                    }
                    _ => o
                        .files
                        .open_cli_path(path, &mut o.tabs, &settings(), (0, 0, 0), true),
                };
                switch(&mut o.tabs, &actions);
                assert_eq!(
                    names(&o.tabs),
                    (vec!["app.log (tail)", "app.log"], "app.log"),
                    "{way}, the {time} time"
                );
            }
            let [tail, whole] = [0, 1].map(|i| o.tabs.documents()[i].id);
            assert_eq!(
                o.tabs.find_by_path(&o.path),
                Some(whole),
                "{way}: a reload by path takes the part for the file"
            );
            o.type_x_and_save();
            assert_bytes(&o.on_disk(), &with_x(SIX), "the whole file's save");
            set_mtime(&o.path, 1);
            assert_eq!(reported(&mut o.tabs), vec![tail, whole], "{way}");
        }
    }

    /// T0241 with T0236: the tail's save changes the file under the tab that
    /// holds all of it. That tab's Save asks, also when no focus check came
    /// in between, and Cancel keeps the tail's edit.
    pub fn whole_file_save_asks_after_its_part_was_saved() {
        let mut o = open_part("t0241-asks", SIX, Part::Tail(2));
        let tail = o.tabs.active_id().expect("the tail");
        let path = o.path.clone();
        let actions = o
            .files
            .open_file(path, &mut o.tabs, &settings(), (0, 0, 0), true);
        switch(&mut o.tabs, &actions);
        let whole = o.tabs.active_id().expect("the whole file");
        assert_ne!(whole, tail, "the file opened in the tail's tab");

        o.tabs.set_active(tail);
        o.type_x_and_save();
        let saved = o.on_disk();
        assert_ne!(saved, SIX, "the tail was not saved");

        o.tabs.set_active(whole);
        type_x(&o.tabs);
        let (asked, _) = save_answering(&mut o.files, &mut o.tabs, false);
        assert_eq!(asked.len(), 1, "the whole file's save: {asked:?}");
        assert_bytes(&o.on_disk(), &saved, "Cancel replaced the tail's edit");
    }

    /// T0241, red first: a part that is open already, opened again, is its
    /// tab (a second one opened with the same lines). Other lines, or a tail
    /// of another length, are other parts.
    pub fn a_part_opened_twice_is_one_tab() {
        let mut o = open_part("t0241-twice", SIX, Part::Tail(2));
        o.open(Part::Lines(3, 9));
        // The same lines, named past the end or up to it (T0215).
        for (part, tabs, active) in [
            (Part::Lines(3, 6), 2, 1),
            (Part::Tail(2), 2, 0),
            (Part::Tail(3), 3, 2),
            (Part::Lines(3, 4), 4, 3),
        ] {
            o.open(part);
            assert_eq!(o.tabs.count(), tabs, "{part:?}: the tabs");
            assert_eq!(
                o.tabs.active_id(),
                Some(o.tabs.documents()[active].id),
                "{part:?}: the active tab"
            );
        }
    }

    /// T0209 review (ferrispad-a0), red first: Save As of a part suggests a
    /// name of its own that keeps the extension, never the file's own name
    /// (T0202 suggested `app.log`, and confirming it replaced the whole
    /// file with the part's lines).
    pub fn partial_save_save_as_of_a_part_suggests_a_name_of_its_own() {
        for (part, name) in [
            (Part::Tail(2), "app (tail).log"),
            (Part::Lines(2, 3), "app (lines 2-3).log"),
        ] {
            let mut o = open_part(&format!("t0209-save-as-name-{name}"), SIX, part);
            let mut suggested = String::new();
            o.files.save_as_with(
                &mut o.tabs,
                &PluginManager::new(false),
                (0, 0, 0),
                never_asked,
                |_, name, _| {
                    suggested = name.to_string();
                    None
                },
            );
            assert_eq!(suggested, name, "{part:?}: the suggested name");
        }
    }

    /// T0209 review (ferrispad-a0), red first: Save As of a part to the
    /// file it was read from, by any spelling of its path or a hard link,
    /// writes nothing and says so: it would replace the whole file with the
    /// part's lines. The part stays a part, with its edit unsaved.
    pub fn partial_save_save_as_of_a_part_over_its_own_file_writes_nothing() {
        let mut targets = vec!["same", "dot"];
        if cfg!(unix) {
            targets.push("link");
        }
        for target in targets {
            let mut o = open_part(&format!("t0209-save-as-own-{target}"), SIX, Part::Tail(2));
            let to = match target {
                "same" => o.path.clone(),
                "dot" => o
                    .dir
                    .join(".")
                    .join("app.log")
                    .to_string_lossy()
                    .into_owned(),
                _ => {
                    let link = o.dir.join("link.log");
                    std::fs::hard_link(&o.path, &link).expect("hard link");
                    link.to_string_lossy().into_owned()
                }
            };
            type_x(&o.tabs);
            let actions = o.files.save_as_with(
                &mut o.tabs,
                &PluginManager::new(false),
                (0, 0, 0),
                never_asked,
                move |_, _, _| Some(to),
            );
            assert_refused(
                &o,
                &actions,
                SIX,
                &format!("Save As over the file ({target})"),
            );
            let doc = o.tabs.active_doc().expect("the document");
            assert_eq!(
                (doc.display_name.as_str(), doc.file_path.as_deref()),
                ("app.log (tail)", Some(o.path.as_str())),
                "{target}: the part is no longer the part of its file"
            );
        }
    }

    /// T0209 review (ferrispad-a0), red first: a reload of a part that fails
    /// (the tail's newest line now holds a byte that is not UTF-8, which
    /// T0208 refuses) is reported once per change: the focus that follows
    /// its error popup does not reload and fail again.
    pub fn partial_save_a_failed_reload_is_reported_once() {
        let mut o = open_part("t0209-reload-fails", SIX, Part::Tail(2));
        o.append(b"caf\xe9 7\n");
        set_mtime(&o.path, 1000);
        let id = o.tabs.active_id().expect("the part");
        assert_eq!(reported(&mut o.tabs), vec![id], "the change was not seen");
        let actions = o.files.reload_file(id, &mut o.tabs, u64::MAX);
        assert!(shows_error(&actions), "the failed reload was not reported");
        assert_eq!(
            reported(&mut o.tabs),
            Vec::<DocumentId>::new(),
            "the next focus reloads and fails again"
        );
    }

    /// T0209 review: an unedited part of a log that grew is still reported,
    /// so the focus reloads it and shows the new lines.
    pub fn partial_save_an_unedited_part_of_a_grown_file_is_reported() {
        let mut o = open_part("t0209-focus-unedited", SIX, Part::Tail(2));
        let id = o.tabs.active_id().expect("the part");
        o.append(b"appended\n");
        set_mtime(&o.path, 1000);
        assert_eq!(reported(&mut o.tabs), vec![id], "not reported");
    }

    /// T0209 review (ferrispad-a0), red first: an edited part of a log that
    /// keeps growing is not asked about on every focus. When only bytes
    /// after it changed, its save is safe: the tab takes the new mtime
    /// without a prompt. When its own bytes changed, or the file got
    /// shorter than its end, it is still reported.
    pub fn partial_save_an_edited_part_is_asked_about_only_when_its_bytes_changed() {
        let mut o = open_part("t0209-focus-edited", SIX, Part::Lines(2, 3));
        type_x(&o.tabs);
        let id = o.tabs.active_id().expect("the part");
        o.append(b"appended\n");
        set_mtime(&o.path, 1000);
        assert_eq!(
            reported(&mut o.tabs),
            Vec::<DocumentId>::new(),
            "lines appended after the part: asked about"
        );
        let mtime = std::fs::metadata(&o.path).and_then(|m| m.modified()).ok();
        assert_eq!(
            o.tabs.active_doc().expect("the part").disk_mtime,
            mtime,
            "the tab did not take the new mtime: every focus hashes the part again"
        );
        for (secs, now) in [
            (2000, &b"line 1\nLINE 2\nline 3\n"[..]),
            (3000, &b"line 1\nline 2\n"[..]),
        ] {
            o.rewrite(now);
            set_mtime(&o.path, secs);
            assert_eq!(
                reported(&mut o.tabs),
                vec![id],
                "{}: not reported",
                String::from_utf8_lossy(now)
            );
            o.keep_mine();
        }
    }

    /// T0209, red first: Reload (the File Changed on Disk prompt's, and the
    /// silent reload of an unedited tab) reopens the same part of the file
    /// as it is now: the last lines of a tail, the same line numbers of a
    /// chunk. A save after it writes where the part now is. (It did
    /// nothing: the tab kept the old text.)
    pub fn partial_save_reload_reopens_the_same_part() {
        let mut now = b"line 0\n".to_vec();
        now.extend_from_slice(SIX);
        now.extend_from_slice(b"line 7\nline 8\n");
        let tail_start = now.len() - 14;
        for (part, shown, label, start) in [
            (
                Part::Tail(2),
                "line 7\nline 8\n",
                "app.log (tail)",
                tail_start,
            ),
            (
                Part::Lines(3, 4),
                "line 2\nline 3\n",
                "app.log (lines 3-4)",
                14,
            ),
        ] {
            let what = format!("{part:?}");
            let mut o = open_part(&format!("t0209-reload-{start}"), SIX, part);
            o.rewrite(&now);
            let id = o.tabs.active_id().expect("the part's tab");
            o.files.reload_file(id, &mut o.tabs, u64::MAX);
            let doc = o.tabs.active_doc().expect("the document");
            assert_eq!(
                (buffer_text_no_leak(&doc.buffer), doc.display_name.as_str()),
                (shown.to_string(), label),
                "{what}: the reload did not reopen the part"
            );
            assert!(!doc.is_dirty(), "{what}: the reloaded part is dirty");
            o.type_x_and_save();
            assert_bytes(
                &o.on_disk(),
                &x_at(&now, start),
                &format!("{what}: the save after the reload"),
            );
        }
    }

    // ===== T0211: a part restored from the session stays a part =====

    impl OpenPart {
        /// The session as FerrisPad writes it in `mode` (the auto-save and
        /// the save at quit both build their entries with
        /// `session_documents`), read back from its JSON as a restart reads
        /// it. The unsaved text goes to `<dir>/session/`.
        fn session(&self, mode: crate::app::services::session::SessionRestore) -> String {
            use crate::app::services::session::{SessionData, session_documents};
            let sessions = self.dir.join("session");
            std::fs::create_dir_all(&sessions).expect("session dir");
            // This process's own id, as the app writes it: a restore may
            // take over the temp files of its own entries (T0101).
            let me = crate::app::services::session::instance_id();
            let (documents, active_index) =
                session_documents(&self.tabs, mode, &sessions, me).expect("save the session");
            serde_json::to_string(&SessionData {
                version: 1,
                active_index,
                documents,
                last_open_directory: None,
                groups: Vec::new(),
                instance_id: Some(me.to_string()),
            })
            .expect("the session as JSON")
        }

        /// A restart: new tabs, restored from the session file `json` in
        /// `mode`, with files over `max_editable_mb` too large to edit
        /// whole. The restore's notice, if it has one.
        fn restart(
            &mut self,
            json: &str,
            mode: crate::app::services::session::SessionRestore,
            max_editable_mb: u32,
        ) -> Option<String> {
            use crate::app::controllers::session::SessionController;
            use crate::app::services::session::SessionData;
            let data: SessionData = serde_json::from_str(json).expect("read the session");
            let sessions = self.dir.join("session");
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let settings = Rc::new(RefCell::new(AppSettings {
                session_restore: mode,
                large_file_warning_mb: 0,
                max_editable_size_mb: max_editable_mb,
                ..AppSettings::default()
            }));
            let result =
                SessionController::restore_data(&mut tabs, &settings, mode, &data, |temp| {
                    std::fs::read_to_string(sessions.join(temp)).map(Some)
                });
            self.tabs = tabs;
            result.notice
        }

        /// The active tab after a restart: its name, its text, whether it
        /// has unsaved edits, and the file it is bound to.
        fn shown(&self) -> (String, String, bool, Option<String>) {
            let doc = self.tabs.active_doc().expect("a tab");
            (
                doc.display_name.clone(),
                buffer_text_no_leak(&doc.buffer),
                doc.is_dirty(),
                doc.file_path.clone(),
            )
        }
    }

    const FULL: crate::app::services::session::SessionRestore =
        crate::app::services::session::SessionRestore::Full;

    /// No limit a six-line file reaches: it could open whole.
    const UNDER: u32 = 100;
    /// A limit the file is over when [`fixture`] pads it: too large to
    /// edit whole, its parts not.
    const OVER: u32 = 1;

    /// The line [`fixture`] puts first over the limit: 1 MiB, then `\n`.
    const PAD: usize = 1024 * 1024 + 1;

    /// `bytes` as the file of a check with `limit`: as they are under it;
    /// over it, after a line that makes the file larger than 1 MB.
    fn fixture(bytes: &[u8], limit: u32) -> Vec<u8> {
        let mut file = Vec::new();
        if limit == OVER {
            file.resize(PAD - 1, b'p');
            file.push(b'\n');
        }
        file.extend_from_slice(bytes);
        file
    }

    /// Where `part` of `bytes` is in `fixture(bytes, limit)`, and how far
    /// its bytes moved: one line and [`PAD`] bytes further over the limit.
    fn shifted(part: Part, limit: u32) -> (Part, usize) {
        if limit != OVER {
            return (part, 0);
        }
        let part = match part {
            Part::Tail(n) => Part::Tail(n),
            Part::Lines(first, last) => Part::Lines(first + 1, last + 1),
            Part::Page(start, end) => Part::Page(start + PAD, end + PAD),
        };
        (part, PAD)
    }

    /// A session file from before T0211: the same entries, without the
    /// part each one was.
    fn without_parts(json: &str) -> String {
        let mut value: serde_json::Value = serde_json::from_str(json).expect("the session");
        for doc in value["documents"].as_array_mut().expect("documents") {
            doc.as_object_mut().expect("an entry").remove("part");
        }
        value.to_string()
    }

    /// T0211, red first (T0209's red 10): a part with unsaved edits, the
    /// session saved, a restart, the file unchanged. The tab comes back as
    /// the part with its edits, whether the file could now open whole or
    /// not, and Ctrl+S writes the edit in place. (Under the limit it came
    /// back as the whole file holding only the part's lines, and its save
    /// wrote them over the whole file; over the limit it was skipped and
    /// the edits were lost.)
    pub fn restored_part_with_edits_saves_in_place() {
        for (n, (part, start)) in [
            (Part::Tail(2), 28),
            (Part::Lines(3, 4), 14),
            (Part::Page(14, 28), 14),
        ]
        .into_iter()
        .enumerate()
        {
            for limit in [UNDER, OVER] {
                let what = format!("{part:?}, limit {limit} MB");
                let bytes = fixture(SIX, limit);
                let (part, moved) = shifted(part, limit);
                let start = start + moved;
                let mut o = open_part(&format!("t0211-edits-{n}-{limit}"), &bytes, part);
                type_x(&o.tabs);
                let before = o.shown();
                assert_ne!(before.0, "app.log", "{what}: not opened as a part");
                let json = o.session(FULL);
                o.restart(&json, FULL, limit);
                let restored = o.shown();
                let actions = o.save();
                assert_bytes(
                    &o.on_disk(),
                    &x_at(&bytes, start),
                    &format!("{what}: the edit was not saved in place"),
                );
                assert_eq!(
                    restored, before,
                    "{what}: the part did not come back with its edits"
                );
                assert!(!shows_error(&actions), "{what}: the save failed");
                // The restored part writes its record too: after another
                // edit and another restart it is still the part.
                type_x(&o.tabs);
                let edited = o.shown();
                let json = o.session(FULL);
                o.restart(&json, FULL, limit);
                assert_eq!(
                    o.shown(),
                    edited,
                    "{what}: the part did not come back from the second session"
                );
                o.save();
                assert_bytes(
                    &o.on_disk(),
                    &x_at(&x_at(&bytes, start), start),
                    &format!("{what}: the second edit was not saved in place"),
                );
            }
        }
    }

    /// T0211: an edit undone before the session was saved left the part's
    /// own text. The part comes back as it was opened, with nothing
    /// unsaved, as a whole file does (T0210).
    pub fn restored_part_with_its_edit_undone_is_unedited() {
        for (n, part) in [Part::Tail(2), Part::Lines(3, 4)].into_iter().enumerate() {
            let what = format!("{part:?}");
            let mut o = open_part(&format!("t0211-undone-{n}"), SIX, part);
            let opened = o.shown();
            let mut buffer = o.tabs.active_doc().expect("the document").buffer.clone();
            buffer.insert(0, "x");
            buffer.remove(0, 1);
            assert!(o.shown().2, "{what}: the undone edit is not unsaved");
            let json = o.session(FULL);
            o.restart(&json, FULL, UNDER);
            assert_eq!(
                o.shown(),
                opened,
                "{what}: the part did not come back as it was opened"
            );
        }
    }

    /// T0211, red first: lines appended after a tail between two sessions
    /// (T0209 allows it). The restored tail keeps the session's edits, and
    /// its save keeps the appended lines. (It came back as the whole file,
    /// and its save left only the tail's two lines.)
    pub fn restored_part_after_lines_appended_keeps_them() {
        let mut o = open_part("t0211-appended", SIX, Part::Tail(2));
        type_x(&o.tabs);
        let json = o.session(FULL);
        o.append(b"line 7\n");
        let grown = o.on_disk();
        o.restart(&json, FULL, UNDER);
        let restored = o.shown();
        let actions = o.save();
        assert_bytes(
            &o.on_disk(),
            &x_at(&grown, 28),
            "the appended line is not kept",
        );
        assert_eq!(
            restored,
            (
                "app.log (tail)".to_string(),
                "xline 5\nline 6\n".to_string(),
                true,
                Some(o.path.clone())
            ),
            "the tail did not come back with its edits"
        );
        assert!(!shows_error(&actions), "the save failed");
    }

    /// T0211, red first: a line inserted before a chunk between two
    /// sessions. The restored chunk keeps its edits, and its save writes
    /// nothing and says why (T0209). (It came back as the whole file, and
    /// its save wrote the chunk's two lines over it.)
    pub fn restored_part_after_a_line_inserted_before_it_writes_nothing() {
        let mut o = open_part("t0211-inserted", SIX, Part::Lines(3, 4));
        type_x(&o.tabs);
        let json = o.session(FULL);
        let mut now = b"line 0\n".to_vec();
        now.extend_from_slice(SIX);
        o.rewrite(&now);
        o.restart(&json, FULL, UNDER);
        assert_eq!(
            o.shown(),
            (
                "app.log (lines 3-4)".to_string(),
                "xline 3\nline 4\n".to_string(),
                true,
                Some(o.path.clone())
            ),
            "the chunk did not come back with its edits"
        );
        let actions = o.save();
        assert_refused(&o, &actions, &now, "a line inserted before the chunk");
    }

    /// T0211, red first: the file was deleted between two sessions. The
    /// part comes back with its edits, and its save creates nothing and
    /// says the file is gone (T0209). (It was skipped: the edits were
    /// lost.)
    pub fn restored_part_of_a_deleted_file_keeps_its_edits() {
        let mut o = open_part("t0211-deleted", SIX, Part::Tail(2));
        type_x(&o.tabs);
        let json = o.session(FULL);
        std::fs::remove_file(&o.path).expect("delete the file");
        o.restart(&json, FULL, UNDER);
        assert_eq!(
            o.shown(),
            (
                "app.log (tail)".to_string(),
                "xline 5\nline 6\n".to_string(),
                true,
                Some(o.path.clone())
            ),
            "the part did not come back with its edits"
        );
        let actions = o.save();
        assert!(
            !std::path::Path::new(&o.path).exists(),
            "the save created the file"
        );
        assert!(shows_error(&actions), "the user was not told");
        assert!(
            o.tabs.active_doc().expect("the document").is_dirty(),
            "the edit is marked as saved"
        );
    }

    /// T0211, red first: a session file from before T0211, whose entry for
    /// a part with unsaved edits does not say it was a part. Its text comes
    /// back in a tab of its own, never bound to the file, whether the file
    /// could open whole or not; the file is untouched. (Under the limit the
    /// whole file's tab held the part's lines, and Ctrl+S wrote them over
    /// it; over the limit the edits were lost.)
    pub fn restored_part_from_an_old_session_is_never_bound_to_the_file() {
        for (part, n) in [(Part::Tail(2), 1), (Part::Lines(3, 4), 2)] {
            for limit in [UNDER, OVER] {
                let what = format!("{part:?}, limit {limit} MB");
                let bytes = fixture(SIX, limit);
                let mut o = open_part(
                    &format!("t0211-old-{n}-{limit}"),
                    &bytes,
                    shifted(part, limit).0,
                );
                type_x(&o.tabs);
                let (label, edited, ..) = o.shown();
                let json = without_parts(&o.session(FULL));
                let notice = o.restart(&json, FULL, limit);
                let (_, text, dirty, path) = o.shown();
                assert_eq!(
                    (text, dirty, path),
                    (edited, true, None),
                    "{what}: the part's text is not in an unbound tab"
                );
                assert_eq!(
                    notice,
                    Some(format!(
                        "The unsaved edits of {label} are in Untitled: the session did not record which lines of the file they were"
                    )),
                    "{what}: the user is not told where the edits went"
                );
                assert_eq!(o.tabs.count(), 1, "{what}: another tab came back");
                assert_bytes(&o.on_disk(), &bytes, &format!("{what}: the file changed"));
            }
        }
    }

    /// T0211, red first (review): a session entry whose part, with unsaved
    /// edits, records a range over the editable limit. The session file is
    /// untrusted: bound to such a range, the save and the focus check would
    /// hash whatever lies there. Its text comes back unbound, as Untitled,
    /// and the notice says why; the file is untouched.
    pub fn restored_part_recorded_over_the_limit_is_never_bound_to_the_file() {
        let mut o = open_part("t0211-recorded-over", SIX, Part::Tail(2));
        type_x(&o.tabs);
        let (label, edited, ..) = o.shown();
        let mut value: serde_json::Value =
            serde_json::from_str(&o.session(FULL)).expect("the session");
        let part = &mut value["documents"][0]["part"];
        let start = part["start"].as_u64().expect("the part's start");
        part["end"] = serde_json::json!(start + 1024 * 1024 + 1);
        let notice = o.restart(&value.to_string(), FULL, OVER);
        let (_, text, dirty, path) = o.shown();
        assert_eq!(
            (text, dirty, path),
            (edited, true, None),
            "the edits are bound to a range over the limit"
        );
        assert_eq!(
            notice,
            Some(format!(
                "The unsaved edits of {label} are in Untitled: the lines they were made on are more than the 1.0 MB FerrisPad edits at once"
            )),
            "the user is not told where the edits went"
        );
        assert_eq!(o.tabs.count(), 1, "another tab came back");
        assert_bytes(&o.on_disk(), SIX, "the file changed");
    }

    /// T0215: the guard above at its edge. A recorded range of exactly the
    /// editable limit comes back as the part, one byte more as Untitled.
    pub fn restored_part_recorded_at_exactly_the_limit_stays_the_part() {
        const MAX: u64 = 1024 * 1024;
        for (len, bound) in [(MAX, true), (MAX + 1, false)] {
            let mut o = open_part(&format!("t0215-recorded-{len}"), SIX, Part::Tail(2));
            type_x(&o.tabs);
            let (label, edited, ..) = o.shown();
            let mut value: serde_json::Value =
                serde_json::from_str(&o.session(FULL)).expect("the session");
            let part = &mut value["documents"][0]["part"];
            let start = part["start"].as_u64().expect("the part's start");
            part["end"] = serde_json::json!(start + len);
            let notice = o.restart(&value.to_string(), FULL, OVER);
            let (name, path) = if bound {
                (label, Some(o.path.clone()))
            } else {
                ("Untitled".to_string(), None)
            };
            assert_eq!(
                o.shown(),
                (name, edited, true, path),
                "a range of {len} bytes, the limit {MAX}"
            );
            assert_eq!(
                notice.is_none(),
                bound,
                "{len} bytes: the notice {notice:?}"
            );
        }
    }

    /// T0211 guard (passes before the fix): a clean part in a session file
    /// from before T0211 opens as the whole file when it can, as it did,
    /// unchanged: nothing of it was lost.
    pub fn restored_part_from_an_old_session_clean_opens_whole() {
        let mut o = open_part("t0211-old-clean", SIX, Part::Tail(2));
        let json = without_parts(&o.session(FULL));
        o.restart(&json, FULL, UNDER);
        assert_eq!(
            o.shown(),
            (
                "app.log".to_string(),
                String::from_utf8(SIX.to_vec()).expect("UTF-8"),
                false,
                Some(o.path.clone())
            ),
            "the clean entry did not open as the whole file"
        );
    }

    /// T0211, red first: a clean part comes back as T0209's Reload opens it
    /// again, its lines as they are now (a tail's last lines, a chunk's
    /// line numbers), in either session mode and over the limit too, and
    /// its save writes where the part now is. (It came back as the whole
    /// file, or was skipped over the limit.)
    pub fn restored_part_clean_reopens_as_reload_does() {
        use crate::app::services::session::SessionRestore;
        let mut grown = b"line 0\n".to_vec();
        grown.extend_from_slice(SIX);
        grown.extend_from_slice(b"line 7\n");
        for (part, shown, start) in [
            (Part::Tail(2), "line 6\nline 7\n", 42),
            (Part::Lines(3, 4), "line 2\nline 3\n", 14),
        ] {
            for mode in [SessionRestore::Full, SessionRestore::SavedFiles] {
                for limit in [UNDER, OVER] {
                    let what = format!("{part:?}, {mode:?}, limit {limit} MB");
                    let (part, moved) = shifted(part, limit);
                    let start = start + moved;
                    let now = fixture(&grown, limit);
                    let mut o = open_part(
                        &format!("t0211-clean-{start}-{mode:?}-{limit}"),
                        &fixture(SIX, limit),
                        part,
                    );
                    let label = o.shown().0;
                    let json = o.session(mode);
                    o.rewrite(&now);
                    o.restart(&json, mode, limit);
                    assert_eq!(
                        o.shown(),
                        (label, shown.to_string(), false, Some(o.path.clone())),
                        "{what}: the part was not opened again"
                    );
                    let actions = o.type_x_and_save();
                    assert!(!shows_error(&actions), "{what}: the save failed");
                    assert_bytes(
                        &o.on_disk(),
                        &x_at(&now, start),
                        &format!("{what}: the save after the restore"),
                    );
                }
            }
        }
    }

    /// T0211 guard (passes before the fix): a part saved with Save As is
    /// the whole new file (T0209), and comes back as that file, its edits
    /// saved to it.
    pub fn restored_part_saved_as_another_file_is_that_file() {
        let mut o = open_part("t0211-save-as", SIX, Part::Tail(2));
        let copy = o.dir.join("copy.log").to_string_lossy().into_owned();
        let to = copy.clone();
        o.files.save_as_with(
            &mut o.tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            never_asked,
            move |_, _, _| Some(to),
        );
        type_x(&o.tabs);
        let json = o.session(FULL);
        o.restart(&json, FULL, UNDER);
        assert_eq!(
            o.shown(),
            (
                "copy.log".to_string(),
                "xline 5\nline 6\n".to_string(),
                true,
                Some(copy.clone())
            ),
            "the copy did not come back as its own file"
        );
        o.save();
        assert_bytes(
            &std::fs::read(&copy).unwrap_or_default(),
            b"xline 5\nline 6\n",
            "the copy was not saved whole",
        );
        assert_bytes(&o.on_disk(), SIX, "the first file changed");
    }

    /// The whole of `bytes` as `app.log`, open in a tab.
    fn open_whole(name: &str, bytes: &[u8]) -> OpenPart {
        let dir = scratch_dir(name);
        let file = dir.join("app.log");
        std::fs::write(&file, bytes).expect("fixture");
        let path = file.to_string_lossy().into_owned();
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        let text = String::from_utf8(bytes.to_vec()).expect("a UTF-8 fixture");
        tabs.add_from_file(path.clone(), &FileText::from_file(text));
        OpenPart {
            dir,
            path,
            tabs,
            files: FileController::default(),
        }
    }

    /// T0211 (the orchestrator, 2026-12-17: one rule for the class), red
    /// first: a whole file with unsaved edits whose file is gone, or now
    /// too large to edit whole. Its text comes back in an untitled tab,
    /// bound to no file. (The entry was skipped: the edits were lost.)
    pub fn restored_file_with_edits_it_cannot_be_bound_to_comes_back_untitled() {
        for (what, limit, reason) in [
            (
                "deleted",
                UNDER,
                "The unsaved edits of app.log are in Untitled: the file no longer exists",
            ),
            (
                "grown past the limit",
                OVER,
                "The unsaved edits of app.log are in Untitled: the file is now too large to edit whole (1.0 MB)",
            ),
        ] {
            let mut o = open_whole(&format!("t0211-unbound-{limit}"), SIX);
            type_x(&o.tabs);
            let edited = o.shown().1;
            let json = o.session(FULL);
            if what == "deleted" {
                std::fs::remove_file(&o.path).expect("delete the file");
            } else {
                o.append(&fixture(b"", OVER));
            }
            let notice = o.restart(&json, FULL, limit);
            assert_eq!(
                o.shown(),
                ("Untitled".to_string(), edited, true, None),
                "{what}: the edits did not come back in an untitled tab"
            );
            assert_eq!(
                notice.as_deref(),
                Some(reason),
                "{what}: the user is not told where the edits went"
            );
        }
    }

    /// T0211 guard (passes before the fix): a whole file with nothing
    /// unsaved, gone or now too large, is skipped as before: nothing of it
    /// is lost, and no empty tab stands for it.
    pub fn restored_file_without_edits_it_cannot_be_bound_to_is_skipped() {
        for (what, limit) in [("deleted", UNDER), ("too large", OVER)] {
            let mut o = open_whole(
                &format!("t0211-unbound-clean-{limit}"),
                &fixture(SIX, limit),
            );
            let json = o.session(FULL);
            if what == "deleted" {
                std::fs::remove_file(&o.path).expect("delete the file");
            }
            let notice = o.restart(&json, FULL, limit);
            assert_eq!(
                (o.tabs.count(), o.shown(), notice),
                (
                    1,
                    ("Untitled".to_string(), String::new(), false, None),
                    None
                ),
                "{what}: not skipped"
            );
        }
    }

    /// T0211 (the orchestrator, 2026-12-17: a part's read is capped): a
    /// part whose lines grew past the editable limit is not reloaded. The
    /// user is told, and the tab keeps the lines it had. (Reload read them
    /// whole: a 2 MB line under a 1 MB limit.)
    pub fn restored_part_reload_over_the_limit_keeps_the_tab() {
        let long = "y".repeat(2 * 1024 * 1024);
        let max = 1024 * 1024;
        for (n, part, told) in [
            (
                0,
                Part::Tail(2),
                "The last 2 lines of 'app.log' now hold more than the 1.0 MB FerrisPad edits at once, so they were not reloaded: the tab keeps the lines it had.",
            ),
            (
                1,
                Part::Lines(3, 3),
                "Line 3 of 'app.log' now holds more than the 1.0 MB FerrisPad edits at once, so it was not reloaded: the tab keeps the lines it had.",
            ),
        ] {
            let what = format!("{part:?}");
            let mut o = open_part(&format!("t0211-reload-cap-{n}"), SIX, part);
            let opened = o.shown();
            o.rewrite(format!("line 1\nline 2\n{long}\nline 4\nline 5\n{long}\n").as_bytes());
            let id = o.tabs.active_id().expect("the part's tab");
            let actions = o.files.reload_file(id, &mut o.tabs, max);
            let message = actions.iter().find_map(|a| match a {
                FileAction::ShowError(m) => Some(m.as_str()),
                _ => None,
            });
            assert_eq!(message, Some(told), "{what}: the user was not told");
            assert_eq!(o.shown(), opened, "{what}: the tab changed");
        }
    }

    /// T0211 (the orchestrator, 2026-12-17: a part's read is capped), red
    /// first: a part with nothing unsaved whose lines grew past the
    /// editable limit between two sessions is skipped at restore: the
    /// session file cannot make FerrisPad read more than it edits. (It was
    /// read whole, a 2 MB line under a 1 MB limit.)
    pub fn restored_part_clean_over_the_limit_is_skipped() {
        let long = "y".repeat(2 * 1024 * 1024);
        for (n, part) in [Part::Tail(2), Part::Lines(3, 4)].into_iter().enumerate() {
            let what = format!("{part:?}");
            let mut o = open_part(&format!("t0211-cap-{n}"), SIX, part);
            let json = o.session(FULL);
            o.rewrite(format!("line 1\nline 2\n{long}\nline 4\nline 5\n{long}\n").as_bytes());
            let notice = o.restart(&json, FULL, 1);
            let (name, text, dirty, path) = o.shown();
            assert_eq!(
                (o.tabs.count(), name, text.len(), dirty, path, notice),
                (1, "Untitled".to_string(), 0, false, None, None),
                "{what}: the part over the limit was read"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T0236: a file that cannot be looked at stops the save, unasked: what
    /// it would replace is not known.
    #[test]
    fn a_file_that_cannot_be_looked_at_is_not_replaced() {
        let path = "a name with a NUL\0.txt";
        let refused = may_replace(path, &DiskState::NoFile, |_, _| panic!("asked"));
        assert!(matches!(
            refused.as_ref().map_err(Vec::as_slice),
            Err([FileAction::ShowError(_)])
        ));
    }

    /// T0251: where it cannot be told whether a file is there, Save As
    /// writes nothing and says why, unasked: a folder that may not be
    /// entered, and a name the system cannot look up.
    #[test]
    fn a_save_as_to_where_a_file_cannot_be_looked_for_is_refused() {
        let refused = |path: &str| {
            let refused = may_replace_existing(path, |_, _| panic!("asked"));
            matches!(
                refused.as_ref().map_err(Vec::as_slice),
                Err([FileAction::ShowError(_)])
            )
        };
        assert!(refused("a name with a NUL\0.txt"), "a NUL in the name");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if nix::unistd::geteuid().is_root() {
                eprintln!("skipped: root may enter a 0000 folder");
                return;
            }
            let dir = tempfile::tempdir().expect("a folder");
            let closed = dir.path().join("closed");
            std::fs::create_dir(&closed).expect("the folder");
            std::fs::write(closed.join("a.txt"), "old").expect("the file");
            let mode = |mode| {
                std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(mode))
                    .expect("the folder's mode");
            };
            mode(0o000);
            let told = refused(closed.join("a.txt").to_str().expect("a UTF-8 path"));
            mode(0o700);
            assert!(told, "a folder that may not be entered");
        }
    }

    /// T0251: only "a file is there" is left out, and only when the Save As
    /// dialog asked it; the questions about bytes that would be lost always
    /// come, and do not even look at which dialog it was.
    #[test]
    fn only_the_dialogs_own_question_is_not_repeated() {
        use SaveQuestion::{Changed, NotUtf8, Replace};
        for (question, dialog_confirms, comes) in [
            (Replace, true, false),
            (Replace, false, true),
            (Changed, true, true),
            (Changed, false, true),
            (NotUtf8, true, true),
            (NotUtf8, false, true),
        ] {
            for user in [false, true] {
                let (mut looked, mut asked) = (false, None);
                let saves = question.answer(
                    || {
                        looked = true;
                        dialog_confirms
                    },
                    |question| {
                        asked = Some(question);
                        user
                    },
                );
                let row = format!("{question:?}, dialog {dialog_confirms}, user {user}");
                assert_eq!(asked, comes.then_some(question), "{row}: asked");
                assert_eq!(saves, user || !comes, "{row}: saves");
                assert_eq!(looked, question == Replace, "{row}: looked");
            }
        }
    }

    /// T0215: a comma between groups of three digits, and nowhere else.
    #[test]
    fn a_line_count_is_grouped_by_three() {
        let shown = [7, 200, 1_000, 200_000, 1_234_567].map(grouped);
        assert_eq!(shown, ["7", "200", "1,000", "200,000", "1,234,567"]);
    }

    /// T0211: Open Tail's and Open Lines' refusal of lines over the
    /// editable limit names them, with a verb that agrees.
    #[test]
    fn a_part_over_the_limit_is_refused_by_name() {
        let max = 10 * 1024 * 1024;
        for (kind, reload, told) in [
            (
                PartKind::Tail { lines: 10000 },
                false,
                "The last 10000 lines of 'app.log' hold more than the 10.0 MB FerrisPad edits at once, so they were not opened.\n\nUse Open Lines with a smaller range.",
            ),
            (
                PartKind::Tail { lines: 1 },
                false,
                "The last line of 'app.log' holds more than the 10.0 MB FerrisPad edits at once, so it was not opened.\n\nUse Open Lines with a smaller range.",
            ),
            (
                PartKind::Lines { first: 2, last: 9 },
                false,
                "Lines 2-9 of 'app.log' hold more than the 10.0 MB FerrisPad edits at once, so they were not opened.\n\nUse Open Lines with a smaller range.",
            ),
            (
                PartKind::Lines { first: 4, last: 4 },
                true,
                "Line 4 of 'app.log' now holds more than the 10.0 MB FerrisPad edits at once, so it was not reloaded: the tab keeps the lines it had.",
            ),
        ] {
            assert_eq!(
                part_too_large_message("/logs/app.log", kind, max, reload),
                told
            );
        }
    }

    /// T0210, the user's review: the not-UTF-8 question loses the original
    /// bytes when it saves, so Enter (the layout's default) answers Cancel,
    /// as Escape and the close button do; only the "Save Anyway" button
    /// saves.
    #[test]
    fn enter_on_the_not_utf8_question_does_not_save() {
        let (b0, b1, b2) = SaveQuestion::NotUtf8.buttons();
        let layout = crate::ui::dialogs::choice_layout(b0, b1, b2);
        let label = |index| {
            layout
                .buttons
                .iter()
                .find(|(i, _)| *i == index)
                .map(|(_, label)| *label)
        };
        assert_eq!(label(layout.default), Some("Cancel"), "Enter's button");
        assert!(!save_anyway(Some(layout.default)), "Enter saved");
        assert!(!save_anyway(None), "Escape or the close button saved");
        let save = layout
            .buttons
            .iter()
            .find(|(_, label)| *label == "Save Anyway")
            .map(|(i, _)| *i);
        assert_eq!(
            save.map(|i| save_anyway(Some(i))),
            Some(true),
            "Save Anyway"
        );
    }

    /// T0210: the open's notice is one line that does not wrap, so a long
    /// file name is shortened in its middle, and the notice that says both
    /// NUL bytes and bytes that are not UTF-8 stays short (montage review:
    /// it was cut at the window's edge).
    #[test]
    fn a_notice_shortens_a_long_file_name() {
        let long = format!("/tmp/{}-not-utf8.txt", "night-shift-export".repeat(5));
        let both = DiskFormat {
            bom: false,
            nul: NulBytes::Shown('\u{A4}'),
            invalid_bytes: true,
            ..DiskFormat::default()
        };
        let Some(FileAction::Notice(message)) = format_notice(both, &long) else {
            panic!("no notice");
        };
        let name = message.split(" contains ").next().expect("the name");
        assert_eq!(name.chars().count(), NOTICE_NAME_CHARS, "{message}");
        assert!(
            name.contains('…') && name.ends_with("-not-utf8.txt"),
            "{message}"
        );
        assert!(
            message.chars().count() <= 170,
            "{} chars: {message}",
            message.chars().count()
        );
        let Some(FileAction::Notice(short)) = format_notice(both, "/tmp/big.txt") else {
            panic!("no notice");
        };
        assert!(short.starts_with("big.txt contains "), "{short}");
    }

    /// Save As starts in the document's own folder, else the last folder
    /// (review of #415): a saved document is not saved next to another one.
    #[test]
    fn save_as_starts_in_the_documents_own_folder() {
        assert_eq!(
            save_as_start_dir(Some("/a/README.md"), Some("/b")),
            Some("/a".to_string())
        );
        assert_eq!(save_as_start_dir(None, Some("/b")), Some("/b".to_string()));
        assert_eq!(save_as_start_dir(None, None), None);
    }

    /// A bare relative path has an empty parent: it must give no folder,
    /// never "" (which the dialogs turned into "/"; review of #415).
    #[test]
    fn an_empty_parent_is_no_dialog_folder() {
        assert_eq!(dialog_parent("notes.txt"), None);
        assert_eq!(dialog_parent("/a/b.txt"), Some("/a".to_string()));
        assert_eq!(dialog_parent("/notes.txt"), Some("/".to_string()));
        assert_eq!(save_as_start_dir(Some("notes.txt"), Some("")), None);
        assert_eq!(save_as_start_dir(None, Some("")), None);
        assert_eq!(
            save_as_start_dir(Some("notes.txt"), Some("/b")),
            Some("/b".to_string())
        );
    }

    fn path_str(p: &std::path::Path) -> String {
        p.to_str().expect("temp path is UTF-8").to_string()
    }

    #[test]
    fn open_missing_path_with_existing_parent_starts_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("new.txt");
        let expected = std::fs::canonicalize(dir.path()).unwrap().join("new.txt");

        assert_eq!(
            resolve_cli_open_target(&path_str(&target)),
            CliOpenTarget::NewFile(path_str(&expected))
        );
        assert!(!target.exists(), "resolving must not create the file");
    }

    #[test]
    fn open_missing_path_with_missing_parent_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing_dir = dir.path().join("nodir");
        let target = missing_dir.join("new.txt");

        assert!(matches!(
            resolve_cli_open_target(&path_str(&target)),
            CliOpenTarget::Invalid(_)
        ));
        assert!(!missing_dir.exists(), "no directory may be created");
    }

    #[test]
    fn open_directory_path_is_an_error() {
        let dir = tempfile::tempdir().unwrap();

        assert!(matches!(
            resolve_cli_open_target(&path_str(dir.path())),
            CliOpenTarget::Invalid(_)
        ));
    }

    #[test]
    fn open_existing_file_keeps_the_given_path() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();

        assert_eq!(
            resolve_cli_open_target(&path_str(&file)),
            CliOpenTarget::Open(path_str(&file))
        );
    }

    #[test]
    fn open_missing_path_resolves_dot_dot_in_the_parent() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let target = dir.path().join("sub").join("..").join("new.txt");
        let expected = std::fs::canonicalize(dir.path()).unwrap().join("new.txt");

        assert_eq!(
            resolve_cli_open_target(&path_str(&target)),
            CliOpenTarget::NewFile(path_str(&expected))
        );
    }

    #[test]
    fn open_missing_path_under_a_missing_dir_with_dot_dot_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("nodir").join("..").join("new.txt");

        assert!(matches!(
            resolve_cli_open_target(&path_str(&target)),
            CliOpenTarget::Invalid(_)
        ));
    }

    /// T0116: an MCP agent's open leaves the recent-files list alone.
    #[test]
    fn recent_files_agent_opens_are_not_remembered() {
        use crate::app::domain::document::DocumentId;
        let actions = vec![
            FileAction::SwitchToDocument(DocumentId(1)),
            FileAction::RememberRecent("/work/a.txt".into()),
            FileAction::RebuildTabBar,
        ];
        let kept = FileController::without_recent(actions);
        assert_eq!(kept.len(), 2);
        assert!(
            !kept
                .iter()
                .any(|a| matches!(a, FileAction::RememberRecent(_)))
        );
    }

    /// T0116: an open is remembered as recent only when it shows a file.
    #[test]
    fn recent_files_open_counts_only_when_a_file_is_shown() {
        use crate::app::domain::document::DocumentId;
        // Cancelled (no action) or failed: not remembered.
        assert!(!opened(&[]));
        assert!(!opened(&[FileAction::ShowError("no".into())]));
        assert!(!opened(&[
            FileAction::SwitchToDocument(DocumentId(1)),
            FileAction::ShowError("no".into()),
        ]));
        // A new tab, or a switch to the tab already open (tabs on).
        assert!(opened(&[
            FileAction::SwitchToDocument(DocumentId(1)),
            FileAction::RebuildTabBar,
        ]));
        // The single document replaced (tabs off).
        assert!(opened(&[
            FileAction::UpdateWindowTitle,
            FileAction::UpdateMenusForFileType,
        ]));
    }

    #[test]
    fn open_path_ending_in_dot_dot_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("nodir").join("..");

        assert!(matches!(
            resolve_cli_open_target(&path_str(&target)),
            CliOpenTarget::Invalid(_)
        ));
    }

    #[test]
    fn open_missing_path_whose_parent_is_a_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();

        assert!(matches!(
            resolve_cli_open_target(&path_str(&file.join("new.txt"))),
            CliOpenTarget::Invalid(_)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn open_dangling_symlink_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("link.txt");
        std::os::unix::fs::symlink(dir.path().join("elsewhere.txt"), &link).unwrap();

        assert!(matches!(
            resolve_cli_open_target(&path_str(&link)),
            CliOpenTarget::Invalid(_)
        ));
        assert!(!dir.path().join("elsewhere.txt").exists());
    }
}
