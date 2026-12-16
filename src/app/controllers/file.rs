use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

use super::preview::{PreviewController, wrap_html_for_preview};
use super::tabs::TabManager;
use crate::app::domain::document::PartialFileInfo;
use crate::app::domain::document::{Document, DocumentId, FileText};
use crate::app::domain::settings::AppSettings;
use crate::app::infrastructure::buffer::buffer_text_no_leak;
use crate::app::plugins::{HookResult, PluginHook, PluginManager};
use crate::app::services::file_size::{
    FileSizeCheck, TAIL_LINE_COUNT, check_file_size, read_chunk, read_tail, save_partial,
};
use crate::app::services::text_ops::{DiskFormat, NulBytes};
use crate::ui::dialogs::large_file::{
    StreamLoadResult, TooLargeAction, load_to_buffer_with_progress, show_file_too_large_dialog,
    show_large_file_warning,
};
use crate::ui::file_dialogs::{native_open_dialog, native_open_multi_dialog, native_save_dialog};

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

/// The active document, for a tabs-off New or open to overwrite.
fn replace_active<'a>(
    tab_manager: &'a mut TabManager,
    _cleared: &Cleared,
) -> Option<&'a mut crate::app::domain::document::Document> {
    tab_manager.active_doc_mut()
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

/// The notice for a file with NUL bytes that was just loaded (T0205).
fn nul_notice(nul_bytes: NulBytes, path: &str) -> Option<FileAction> {
    let name = crate::app::services::text_ops::extract_filename(path);
    match nul_bytes {
        NulBytes::None => None,
        NulBytes::Shown(c) => Some(FileAction::Notice(format!(
            "{name} contains NUL bytes, shown as {c}: they are kept when you save"
        ))),
        NulBytes::Unsafe(c) => Some(FileAction::Notice(format!(
            "{name} contains NUL bytes, shown as {c}, and also \u{FFFD} and \u{A4}: FerrisPad will not save it"
        ))),
    }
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
                        let filename = path_ref
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                            .to_string();
                        let (code_font, code_size) = {
                            let s = settings.borrow();
                            (s.current_font(), s.font_size as i32)
                        };
                        if let Some(req) = crate::ui::dialogs::readonly_viewer::show_readonly_viewer(
                            path_ref, theme_bg, code_font, code_size,
                        ) {
                            // User clicked "Open" — content already extracted from mmap
                            return self.open_chunk_content(
                                path,
                                req.content,
                                &filename,
                                req.start_line,
                                req.end_line,
                                req.start_byte,
                                req.end_byte,
                                tab_manager,
                                tabs_enabled,
                                cleared,
                            );
                        }
                        return vec![];
                    }
                    TooLargeAction::OpenTail => match read_tail(path_ref, TAIL_LINE_COUNT) {
                        Ok((content, start_byte)) => {
                            return self.open_tail_content(
                                path,
                                content,
                                start_byte,
                                tab_manager,
                                tabs_enabled,
                                cleared,
                            );
                        }
                        Err(e) => {
                            return vec![FileAction::ShowError(format!(
                                "Failed to read file tail: {}",
                                e
                            ))];
                        }
                    },
                    TooLargeAction::OpenChunk(start_line, end_line) => {
                        let filename = path_ref
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                            .to_string();
                        match read_chunk(path_ref, start_line, end_line) {
                            Ok((content, start_byte, end_byte)) => {
                                return self.open_chunk_content(
                                    path,
                                    content,
                                    &filename,
                                    start_line,
                                    end_line,
                                    start_byte,
                                    end_byte,
                                    tab_manager,
                                    tabs_enabled,
                                    cleared,
                                );
                            }
                            Err(e) => {
                                return vec![FileAction::ShowError(format!(
                                    "Failed to read file chunk: {}",
                                    e
                                ))];
                            }
                        }
                    }
                }
            }
            Ok(FileSizeCheck::Large(size)) => {
                if !show_large_file_warning(path_ref, size, theme_bg) {
                    return vec![]; // User cancelled
                }
                // Stream directly to TextBuffer to avoid ~2x memory
                match load_to_buffer_with_progress(path_ref, size, theme_bg) {
                    StreamLoadResult::Success { buffer, format } => {
                        return self.open_large_file_buffer(
                            path,
                            buffer,
                            format,
                            tab_manager,
                            tabs_enabled,
                            cleared,
                        );
                    }
                    StreamLoadResult::Cancelled => return vec![],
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

        match fs::read_to_string(&path).map(FileText::from_file) {
            Ok(text) => self.open_file_content(path, text, tab_manager, tabs_enabled, cleared),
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
        tabs_enabled: bool,
    ) -> Vec<FileAction> {
        let (file_path, text, format, doc_id, partial_info) = {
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
                )
            } else {
                return vec![];
            }
        };

        if let Some(ref path) = file_path {
            // Call plugin hook - plugins can modify content before save
            let hook_result = plugins.call_hook(PluginHook::OnDocumentSave {
                path: path.clone(),
                content: text.clone(),
            });
            let text_to_save = hook_result.modified_content.unwrap_or(text);

            let save_result = match &partial_info {
                PartialFileInfo::Full => fs::write(path, &text_to_save),
                PartialFileInfo::Tail { start_byte } => {
                    save_partial(
                        std::path::Path::new(path),
                        &text_to_save,
                        *start_byte,
                        // end_byte = file size (tail extends to EOF)
                        fs::metadata(path).map(|m| m.len()).unwrap_or(*start_byte),
                    )
                }
                PartialFileInfo::Chunk {
                    start_byte,
                    end_byte,
                } => save_partial(
                    std::path::Path::new(path),
                    &text_to_save,
                    *start_byte,
                    *end_byte,
                ),
            };

            match save_result {
                Ok(_) => {
                    if let Some(doc) = tab_manager.active_doc_mut() {
                        doc.mark_clean();
                        doc.disk_mtime = fs::metadata(path).ok().and_then(|m| m.modified().ok());
                    }

                    // The preview and the lint hook see line 1 as the editor
                    // holds it: no byte order mark (T0206).
                    let saved = format.without_bom(text_to_save);

                    // Call lint hook after successful save
                    let lint_result = plugins.call_hook(PluginHook::OnDocumentLint {
                        path: path.clone(),
                        content: saved.clone(),
                    });

                    vec![
                        FileAction::UpdateWindowTitle,
                        FileAction::RebuildTabBar,
                        FileAction::UpdatePreviewFile {
                            doc_id,
                            path: path.clone(),
                            text: saved,
                        },
                        FileAction::ProcessLintResult(Box::new(lint_result)),
                    ]
                }
                Err(e) => {
                    vec![FileAction::ShowError(format!("Error saving file: {}", e))]
                }
            }
        } else {
            self.file_save_as(tab_manager, plugins, theme_bg, tabs_enabled)
        }
    }

    pub fn file_save_as(
        &mut self,
        tab_manager: &mut TabManager,
        plugins: &PluginManager,
        theme_bg: (u8, u8, u8),
        _tabs_enabled: bool,
    ) -> Vec<FileAction> {
        self.save_as_with(tab_manager, plugins, theme_bg, native_save_dialog)
    }

    /// Save As, with `pick` asking for the path: the native dialog in the
    /// app, a stand-in in the checks (T0205 review: a document that must
    /// not be saved never reaches the dialog).
    fn save_as_with(
        &mut self,
        tab_manager: &mut TabManager,
        plugins: &PluginManager,
        theme_bg: (u8, u8, u8),
        pick: impl FnOnce(Option<&str>, &str, (u8, u8, u8)) -> Option<String>,
    ) -> Vec<FileAction> {
        let (text, format, suggested_name, start_dir) = {
            if let Some(doc) = tab_manager.active_doc() {
                let text = match disk_text(doc) {
                    Ok(text) => text,
                    Err(refusal) => return vec![refusal],
                };
                (
                    text,
                    doc.disk_format(),
                    doc.suggested_save_name(),
                    save_as_start_dir(
                        doc.file_path.as_deref(),
                        self.last_open_directory.as_deref(),
                    ),
                )
            } else {
                return vec![];
            }
        };

        // The path is written as the dialog returns it: the suggestion's
        // `.txt` is only prefilled (T0202; Windows' Text filter: see
        // `native_save_dialog`).
        if let Some(path) = pick(start_dir.as_deref(), &suggested_name, theme_bg) {
            if let Some(parent) = dialog_parent(&path) {
                self.last_open_directory = Some(parent);
            }
            match fs::write(&path, &text) {
                Ok(_) => {
                    // The preview and the lint hook see line 1 as the editor
                    // holds it: no byte order mark (T0206).
                    let saved = format.without_bom(text);
                    let id = {
                        if let Some(doc) = tab_manager.active_doc_mut() {
                            doc.file_path = Some(path.clone());
                            doc.update_display_name();
                            doc.mark_clean();
                            doc.disk_mtime =
                                fs::metadata(&path).ok().and_then(|m| m.modified().ok());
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

                    // Call lint hook after successful save
                    let lint_result = plugins.call_hook(PluginHook::OnDocumentLint {
                        path,
                        content: saved,
                    });
                    actions.push(FileAction::ProcessLintResult(Box::new(lint_result)));

                    actions
                }
                Err(e) => {
                    vec![FileAction::ShowError(format!("Error saving file: {}", e))]
                }
            }
        } else {
            vec![]
        }
    }

    /// Reload a single document from disk.
    pub fn reload_file(&self, doc_id: DocumentId, tab_manager: &mut TabManager) -> Vec<FileAction> {
        let (path, is_partial) = {
            if let Some(doc) = tab_manager.doc_by_id(doc_id) {
                let path = match doc.file_path.as_ref() {
                    Some(p) => p.clone(),
                    None => return vec![], // untitled
                };
                let is_partial =
                    doc.display_name.contains("(tail)") || doc.display_name.contains("(lines ");
                (path, is_partial)
            } else {
                return vec![];
            }
        };

        if is_partial {
            return vec![];
        }

        let text = match fs::read_to_string(&path).map(FileText::from_file) {
            Ok(text) => text,
            Err(e) => {
                return vec![FileAction::ShowError(format!(
                    "Error reloading file: {}",
                    e
                ))];
            }
        };
        let new_mtime = fs::metadata(&path).ok().and_then(|m| m.modified().ok());

        if let Some(doc) = tab_manager.doc_by_id_mut(doc_id) {
            doc.load_text(&text);
            doc.disk_mtime = new_mtime;
        }

        let mut actions = vec![
            FileAction::DetectAndHighlight(doc_id, path.clone()),
            FileAction::RebuildTabBar,
            FileAction::UpdateWindowTitle,
        ];
        actions.extend(nul_notice(text.format.nul, &path));

        let content = text.text;
        if content.len() > DEFERRED_THRESHOLD {
            actions.push(FileAction::DeferOpenHooks { path, content });
        } else {
            actions.push(FileAction::RunOpenHooks { path, content });
        }
        actions
    }

    /// Reload all file-backed documents from disk.
    pub fn reload_all_files(&self, tab_manager: &mut TabManager) -> Vec<FileAction> {
        let ids: Vec<DocumentId> = tab_manager
            .documents()
            .iter()
            .filter(|d| d.file_path.is_some())
            .map(|d| d.id)
            .collect();

        let mut all_actions = Vec::new();
        for id in ids {
            all_actions.extend(self.reload_file(id, tab_manager));
        }
        all_actions
    }

    /// Check which open documents have been modified or deleted externally.
    pub fn check_external_modifications(
        tab_manager: &TabManager,
    ) -> Vec<(DocumentId, String, bool, ExternalChange)> {
        let mut modified = Vec::new();
        for doc in tab_manager.documents() {
            let path = match doc.file_path.as_ref() {
                Some(p) => p,
                None => continue,
            };
            let stored_mtime = match doc.disk_mtime {
                Some(m) => m,
                None => continue,
            };
            match fs::metadata(path).and_then(|m| m.modified()) {
                Ok(current_mtime) if current_mtime != stored_mtime => {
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

    /// Open file content that has already been read.
    fn open_file_content(
        &self,
        path: String,
        text: FileText,
        tab_manager: &mut TabManager,
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        if tabs_enabled {
            if let Some(existing_id) = tab_manager.find_by_path(&path) {
                return vec![
                    FileAction::SwitchToDocument(existing_id),
                    FileAction::RebuildTabBar,
                ];
            }
            // Close empty Untitled tab if it's the only one
            let empty_untitled = if tab_manager.count() == 1 {
                tab_manager.active_doc().and_then(|doc| {
                    if doc.file_path.is_none() && !doc.is_dirty() && doc.buffer.length() == 0 {
                        Some(doc.id)
                    } else {
                        None
                    }
                })
            } else {
                None
            };
            let id = tab_manager.add_from_file(path.clone(), &text);
            if let Some(doc) = tab_manager.doc_by_id_mut(id) {
                doc.disk_mtime = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
            }
            if let Some(untitled_id) = empty_untitled {
                tab_manager.remove(untitled_id);
            }

            let mut actions = vec![
                FileAction::DetectAndHighlight(id, path.clone()),
                FileAction::SwitchToDocument(id),
                FileAction::RebuildTabBar,
            ];
            actions.extend(nul_notice(text.format.nul, &path));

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
                doc.file_path = Some(path.clone());
                doc.update_display_name();
                doc.disk_mtime = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
            }
            let mut actions = Vec::new();
            if let Some(id) = tab_manager.active_id() {
                actions.push(FileAction::DetectAndHighlight(id, path.clone()));
            }
            actions.push(FileAction::UpdateWindowTitle);
            actions.push(FileAction::UpdateMenusForFileType);
            actions.extend(nul_notice(text.format.nul, &path));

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
        format: DiskFormat,
        tab_manager: &mut TabManager,
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        // The streaming load already left the byte order mark out and showed
        // each NUL as U+00A4 (T0205, T0206).
        let notice = nul_notice(format.nul, &path);
        if tabs_enabled {
            if let Some(existing_id) = tab_manager.find_by_path(&path) {
                return vec![
                    FileAction::SwitchToDocument(existing_id),
                    FileAction::RebuildTabBar,
                ];
            }
            // Close empty Untitled tab if it's the only one
            let empty_untitled = if tab_manager.count() == 1 {
                tab_manager.active_doc().and_then(|doc| {
                    if doc.file_path.is_none() && !doc.is_dirty() && doc.buffer.length() == 0 {
                        Some(doc.id)
                    } else {
                        None
                    }
                })
            } else {
                None
            };
            let id = tab_manager.add_from_buffer(path.clone(), buffer, true, format);
            if let Some(doc) = tab_manager.doc_by_id_mut(id) {
                doc.disk_mtime = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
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
                doc.disk_mtime = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
                doc.file_path = Some(path);
                doc.update_display_name();
            }
            let mut actions = vec![FileAction::UpdateWindowTitle];
            actions.extend(notice);
            actions
        }
    }

    /// Open content from a file tail (last N lines).
    fn open_tail_content(
        &self,
        path: String,
        content: String,
        start_byte: u64,
        tab_manager: &mut TabManager,
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        use crate::app::domain::document::PartialFileInfo;
        // Only a range that starts at byte 0 can hold the byte order mark.
        let text = FileText::from_range(content, start_byte == 0);
        let filename = std::path::Path::new(&path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string();

        if tabs_enabled {
            let empty_untitled = if tab_manager.count() == 1 {
                tab_manager.active_doc().and_then(|doc| {
                    if doc.file_path.is_none() && !doc.is_dirty() && doc.buffer.length() == 0 {
                        Some(doc.id)
                    } else {
                        None
                    }
                })
            } else {
                None
            };

            let id = tab_manager.add_from_file(path.clone(), &text);
            if let Some(untitled_id) = empty_untitled {
                tab_manager.remove(untitled_id);
            }

            if let Some(doc) = tab_manager.doc_by_id_mut(id) {
                doc.display_name = format!("{} (tail)", filename);
                doc.partial_info = PartialFileInfo::Tail { start_byte };
            }

            let mut actions = vec![FileAction::SwitchToDocument(id), FileAction::RebuildTabBar];
            actions.extend(nul_notice(text.format.nul, &path));
            actions.push(FileAction::DeferOpenHooks {
                path,
                content: text.text,
            });
            actions
        } else {
            if let Some(doc) = replace_active(tab_manager, cleared) {
                doc.load_text(&text);
                doc.file_path = Some(path.clone());
                doc.display_name = format!("{} (tail)", filename);
                doc.partial_info = PartialFileInfo::Tail { start_byte };
            }
            let mut actions = vec![FileAction::UpdateWindowTitle];
            actions.extend(nul_notice(text.format.nul, &path));
            actions.push(FileAction::DeferOpenHooks {
                path,
                content: text.text,
            });
            actions
        }
    }

    /// Open content from a specific line range (chunk).
    #[allow(clippy::too_many_arguments)]
    fn open_chunk_content(
        &self,
        path: String,
        content: String,
        filename: &str,
        start_line: usize,
        end_line: usize,
        start_byte: u64,
        end_byte: u64,
        tab_manager: &mut TabManager,
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        use crate::app::domain::document::PartialFileInfo;

        let chunk_label = format!("{} (lines {}-{})", filename, start_line, end_line);
        // Only a range that starts at byte 0 can hold the byte order mark.
        let text = FileText::from_range(content, start_byte == 0);

        if tabs_enabled {
            let empty_untitled = if tab_manager.count() == 1 {
                tab_manager.active_doc().and_then(|doc| {
                    if doc.file_path.is_none() && !doc.is_dirty() && doc.buffer.length() == 0 {
                        Some(doc.id)
                    } else {
                        None
                    }
                })
            } else {
                None
            };

            let id = tab_manager.add_from_file(path.clone(), &text);
            if let Some(untitled_id) = empty_untitled {
                tab_manager.remove(untitled_id);
            }

            if let Some(doc) = tab_manager.doc_by_id_mut(id) {
                doc.display_name = chunk_label;
                doc.partial_info = PartialFileInfo::Chunk {
                    start_byte,
                    end_byte,
                };
            }

            let mut actions = vec![FileAction::SwitchToDocument(id), FileAction::RebuildTabBar];
            actions.extend(nul_notice(text.format.nul, &path));
            actions.push(FileAction::DeferOpenHooks {
                path,
                content: text.text,
            });
            actions
        } else {
            if let Some(doc) = replace_active(tab_manager, cleared) {
                doc.load_text(&text);
                doc.file_path = Some(path.clone());
                doc.display_name = chunk_label;
                doc.partial_info = PartialFileInfo::Chunk {
                    start_byte,
                    end_byte,
                };
            }
            let mut actions = vec![FileAction::UpdateWindowTitle];
            actions.extend(nul_notice(text.format.nul, &path));
            actions.push(FileAction::DeferOpenHooks {
                path,
                content: text.text,
            });
            actions
        }
    }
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
        let actions = files.save_as_with(&mut tabs, &plugins, (0, 0, 0), |_, _, _| {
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
        files.save_as_with(&mut tabs, &plugins, (0, 0, 0), |_, _, _| {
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
        let actions = files.reload_file(id, &mut tabs);
        assert_whole(&tabs, "reload");
        assert_noticed(&actions, "reload");

        // Reloaded again once the NUL is gone, it is an ordinary file.
        std::fs::write(&path, "no NUL now\n").expect("fixture");
        let actions = files.reload_file(id, &mut tabs);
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
                DiskFormat {
                    bom: false,
                    nul: NulBytes::Shown('\u{A4}'),
                },
                &mut tabs,
                tabs_enabled,
                &Cleared(()),
            );
            assert_whole_as(&tabs, &what, '\u{A4}');
            assert_noticed(&actions, &what);
            type_x(&tabs);
            files.file_save(&mut tabs, &PluginManager::new(false), (0, 0, 0), true);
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
            format,
            &mut tabs,
            true,
            &Cleared(()),
        );
        assert!(
            !actions.iter().any(|a| matches!(a, FileAction::Notice(_))),
            "a large file without NUL bytes was noticed"
        );
        type_x(&tabs);
        files.file_save(&mut tabs, &PluginManager::new(false), (0, 0, 0), true);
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
        let actions = files.file_save(&mut tabs, &PluginManager::new(false), (0, 0, 0), true);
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
        files.file_save(&mut tabs, &PluginManager::new(false), (0, 0, 0), true);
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
        let actions = files.file_save(&mut tabs, &PluginManager::new(false), (0, 0, 0), true);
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
            let actions = if chunk {
                files.open_chunk_content(
                    path.clone(),
                    raw.clone(),
                    "test_file.txt",
                    1,
                    2,
                    0,
                    NUL_FILE.len() as u64,
                    &mut tabs,
                    tabs_enabled,
                    &cleared,
                )
            } else {
                files.open_tail_content(
                    path.clone(),
                    raw.clone(),
                    0,
                    &mut tabs,
                    tabs_enabled,
                    &cleared,
                )
            };
            assert_whole(&tabs, &what);
            assert_noticed(&actions, &what);
            tabs.active_doc()
                .expect("the document")
                .buffer
                .clone()
                .insert(0, "x");
            files.file_save(&mut tabs, &PluginManager::new(false), (0, 0, 0), true);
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
        files.file_save(tabs, &PluginManager::new(false), (0, 0, 0), true);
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
            files.reload_file(id, &mut tabs);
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
        files.save_as_with(
            &mut tabs,
            &PluginManager::new(false),
            (0, 0, 0),
            |_, _, _| Some(target_str.clone()),
        );
        let written = std::fs::read(&target).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert_bytes(
            &written,
            &with_bom(&with_x(BOM_REST)),
            "Save As did not keep the BOM at the start",
        );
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
                files.save_as_with(&mut tabs, &plugins, (0, 0, 0), |_, _, _| Some(target))
            } else {
                files.file_save(&mut tabs, &plugins, (0, 0, 0), true)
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
        files.reload_file(id, &mut tabs);
        let added = active_text(&tabs);
        let after_added = type_x_and_save(&mut tabs, &mut files, &path);

        std::fs::write(&path, b"removed\n").expect("fixture");
        files.reload_file(id, &mut tabs);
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
            let cleared = Cleared(());
            let (shown, expected) = match mode {
                "chunk" => {
                    let (content, start, end) = read_chunk(&file, 1, 2).expect("read the chunk");
                    files.open_chunk_content(
                        path.clone(),
                        content,
                        "bom.txt",
                        1,
                        2,
                        start,
                        end,
                        &mut tabs,
                        tabs_enabled,
                        &cleared,
                    );
                    // A chunk or a tail keeps its line endings and its last
                    // newline (T0208).
                    (
                        "Port: 64839\r\nsecond line\r\n",
                        with_bom(b"xPort: 64839\r\nsecond line\r\n"),
                    )
                }
                "tail" => {
                    let (content, start) = read_tail(&file, 2).expect("read the tail");
                    files.open_tail_content(
                        path.clone(),
                        content,
                        start,
                        &mut tabs,
                        tabs_enabled,
                        &cleared,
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
                    let (content, start, end) = read_chunk(&file, 2, 2).expect("read the chunk");
                    files.open_chunk_content(
                        path.clone(),
                        content,
                        "bom.txt",
                        2,
                        2,
                        start,
                        end,
                        &mut tabs,
                        tabs_enabled,
                        &cleared,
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
                    let (content, start) = read_tail(&file, 1).expect("read the tail");
                    files.open_tail_content(
                        path.clone(),
                        content,
                        start,
                        &mut tabs,
                        tabs_enabled,
                        &cleared,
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
        files.open_large_file_buffer(path.clone(), buffer, format, &mut tabs, true, &Cleared(()));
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

    /// T0206, a guard (it holds today): a UTF-16 file (`FF FE`, `FE FF`) is
    /// not taken for UTF-8 with a BOM. It is not UTF-8, so the open fails
    /// with a message, as before, and nothing is loaded.
    pub fn a_utf16_bom_file_is_not_taken_for_utf8() {
        for (i, bytes) in [b"\xFF\xFEa\x00".as_slice(), b"\xFE\xFF\x00a".as_slice()]
            .into_iter()
            .enumerate()
        {
            let (dir, _path, tabs, _files, actions) = open_bytes(&format!("bom-utf16-{i}"), bytes);
            let _ = std::fs::remove_dir_all(&dir);
            assert!(
                actions
                    .iter()
                    .any(|a| matches!(a, FileAction::ShowError(_))),
                "UTF-16 file {i}: the open did not fail with a message"
            );
            assert!(
                tabs.active_doc().is_none_or(|d| d.file_path.is_none()),
                "UTF-16 file {i}: a document was loaded"
            );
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
            format,
            &mut tabs,
            true,
            &Cleared(()),
        );
        files.file_save(&mut tabs, &PluginManager::new(false), (0, 0, 0), true);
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
    /// at a boundary, and in a file cut off inside a character. Save writes
    /// each U+FFFD as `EF BF BD`, as before.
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
                format,
                &mut tabs,
                true,
                &Cleared(()),
            );
            files.file_save(&mut tabs, &PluginManager::new(false), (0, 0, 0), true);
            let on_disk = std::fs::read(&path).expect("the file is still there");
            let _ = std::fs::remove_dir_all(&dir);
            assert!(text == want, "{what}: {}", first_difference(&text, &want));
            assert!(
                on_disk == want.as_bytes(),
                "{what}: Save did not write each U+FFFD as EF BF BD"
            );
        }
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
            let cleared = Cleared(());
            let (start, end) = if chunk {
                let (content, start, end) = read_chunk(&file, 2, 3).expect("read the chunk");
                files.open_chunk_content(
                    path.clone(),
                    content,
                    "crlf.txt",
                    2,
                    3,
                    start,
                    end,
                    &mut tabs,
                    tabs_enabled,
                    &cleared,
                );
                (start as usize, end as usize)
            } else {
                let (content, start) = read_tail(&file, 2).expect("read the tail");
                files.open_tail_content(
                    path.clone(),
                    content,
                    start,
                    &mut tabs,
                    tabs_enabled,
                    &cleared,
                );
                (start as usize, CRLF.len())
            };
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
        let (content, start, end) = read_chunk(&file, first, last).expect("read the chunk");
        files.open_chunk_content(
            path.clone(),
            content,
            "chunk.txt",
            first,
            last,
            start,
            end,
            &mut tabs,
            true,
            &Cleared(()),
        );
        let text = active_text(&tabs);
        let on_disk = type_x_and_save(&mut tabs, &mut files, &path);
        let _ = std::fs::remove_dir_all(&dir);
        (text, (start as usize, end as usize), on_disk)
    }

    /// T0208, red first: a chunk asked for past the file's last line opens
    /// empty, as the empty range at the end of the file. What is typed in
    /// it is saved at the end, and the file's bytes before it stay as they
    /// were (it was emptied before: the range was the whole file).
    pub fn a_chunk_past_the_last_line_appends_what_is_typed() {
        const FILE: &[u8] = b"one\r\ntwo\r\n";
        let (text, range, on_disk) = chunk_typed_and_saved("chunk-past-end", FILE, 5, 9);
        assert_eq!(text, "", "the chunk is not empty");
        assert_eq!(
            range,
            (FILE.len(), FILE.len()),
            "not the empty range at the end"
        );
        let mut expected = FILE.to_vec();
        expected.push(b'x');
        assert_bytes(&on_disk, &expected, "the typed x is not added at the end");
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
        let chunk = read_chunk(&file, 2, 2).map(|(text, ..)| text);
        let tail = read_tail(&file, 2).map(|(text, _)| text);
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
