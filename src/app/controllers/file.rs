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

/// Why `doc` must not be written, if it must not (T0205): a file with NUL
/// bytes is shown with U+FFFD in their place, so its text is not the file's.
/// Save and Save As both ask here first, before the plugin save hooks and
/// before any dialog.
fn save_refusal(doc: &Document) -> Option<FileAction> {
    doc.holds_nul_bytes().then(|| {
        FileAction::ShowError(format!(
            "{} was not saved.\n\nThe file contains NUL bytes, shown as \u{FFFD}. Saving would write \u{FFFD} in their place and change the file, so FerrisPad does not save it.",
            doc.display_name
        ))
    })
}

/// The notice for a file with NUL bytes that was just loaded (T0205).
fn nul_notice(nul_bytes: bool, path: &str) -> Option<FileAction> {
    nul_bytes.then(|| {
        FileAction::Notice(format!(
            "{} contains NUL bytes, shown as \u{FFFD}: FerrisPad will not save it",
            crate::app::services::text_ops::extract_filename(path)
        ))
    })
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
                    StreamLoadResult::Success { buffer, nul_bytes } => {
                        return self.open_large_file_buffer(
                            path,
                            buffer,
                            nul_bytes,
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
        let (file_path, text, doc_id, partial_info) = {
            if let Some(doc) = tab_manager.active_doc() {
                if let Some(refusal) = save_refusal(doc) {
                    return vec![refusal];
                }
                (
                    doc.file_path.clone(),
                    buffer_text_no_leak(&doc.buffer),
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

                    // Call lint hook after successful save
                    let lint_result = plugins.call_hook(PluginHook::OnDocumentLint {
                        path: path.clone(),
                        content: text_to_save.clone(),
                    });

                    vec![
                        FileAction::UpdateWindowTitle,
                        FileAction::RebuildTabBar,
                        FileAction::UpdatePreviewFile {
                            doc_id,
                            path: path.clone(),
                            text: text_to_save,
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
        let (text, suggested_name, start_dir) = {
            if let Some(doc) = tab_manager.active_doc() {
                if let Some(refusal) = save_refusal(doc) {
                    return vec![refusal];
                }
                (
                    buffer_text_no_leak(&doc.buffer),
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
                            text: text.clone(),
                        });
                    }
                    actions.push(FileAction::UpdateWindowTitle);
                    actions.push(FileAction::RebuildTabBar);
                    actions.push(FileAction::UpdateMenusForFileType);

                    // Call lint hook after successful save
                    let lint_result = plugins.call_hook(PluginHook::OnDocumentLint {
                        path,
                        content: text,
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
        actions.extend(nul_notice(text.nul_bytes, &path));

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
            actions.extend(nul_notice(text.nul_bytes, &path));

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
            actions.extend(nul_notice(text.nul_bytes, &path));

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
        nul_bytes: bool,
        tab_manager: &mut TabManager,
        tabs_enabled: bool,
        cleared: &Cleared,
    ) -> Vec<FileAction> {
        // The streaming load already showed each NUL as U+FFFD (T0205).
        let notice = nul_notice(nul_bytes, &path);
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
            let id = tab_manager.add_from_buffer(path.clone(), buffer, true, nul_bytes);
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
                    nul_bytes,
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
        let text = FileText::from_file(content);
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
            actions.extend(nul_notice(text.nul_bytes, &path));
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
            actions.extend(nul_notice(text.nul_bytes, &path));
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
        let text = FileText::from_file(content);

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
            actions.extend(nul_notice(text.nul_bytes, &path));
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
            actions.extend(nul_notice(text.nul_bytes, &path));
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
        let doc = tabs.active_doc().expect("the document");
        let text = buffer_text_no_leak(&doc.buffer);
        assert!(
            text.contains(" [after NUL]") && text.contains("This line should be visible."),
            "{what}: the buffer stops at the NUL: {text:?}"
        );
        assert_eq!(
            text, NUL_FILE_SHOWN,
            "{what}: the NUL is not shown as \u{FFFD}"
        );
        assert!(doc.holds_nul_bytes(), "{what}: the document is not marked");
        assert!(
            !doc.is_dirty(),
            "{what}: a fresh load shows unsaved changes"
        );
    }

    /// `actions` tell the user once that the file holds NUL bytes.
    fn assert_noticed(actions: &[FileAction], what: &str) {
        let notices = actions
            .iter()
            .filter(|a| matches!(a, FileAction::Notice(m) if m.contains("NUL bytes")))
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

    /// T0205, red first: a typed character and Save leave the file's bytes
    /// as they were, and the save says why it did not write.
    pub fn saving_a_nul_file_writes_nothing() {
        let (dir, path) = nul_file("nul-save");
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        let mut files = FileController::default();
        files.open_file(path.clone(), &mut tabs, &settings(), (0, 0, 0), true);
        tabs.active_doc()
            .expect("the document")
            .buffer
            .clone()
            .insert(0, "x");
        let actions = files.file_save(&mut tabs, &PluginManager::new(false), (0, 0, 0), true);
        let on_disk = std::fs::read(&path).expect("the file is still there");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            on_disk,
            NUL_FILE,
            "Save changed the file on disk: {:?}",
            String::from_utf8_lossy(&on_disk)
        );
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, FileAction::ShowError(_))),
            "Save wrote nothing but did not say why"
        );
    }

    /// T0205, review of #422: Save As refuses a file with NUL bytes before
    /// it asks for a path, so the file dialog never opens and nothing is
    /// written. A file without NUL bytes, even one that holds a real U+FFFD,
    /// goes on to the dialog and is saved as before.
    pub fn save_as_on_a_nul_file_never_asks_for_a_path() {
        let (dir, path) = nul_file("nul-save-as");
        let target = dir.join("saved-as.txt");
        let target_str = target.to_string_lossy().into_owned();
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        let mut files = FileController::default();
        let plugins = PluginManager::new(false);
        files.open_file(path.clone(), &mut tabs, &settings(), (0, 0, 0), true);
        tabs.active_doc()
            .expect("the document")
            .buffer
            .clone()
            .insert(0, "x");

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
            "Save As asked for a path for a file with NUL bytes"
        );
        assert!(!written, "Save As wrote a file with NUL bytes");
        assert_eq!(on_disk, NUL_FILE, "Save As changed the file on disk");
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
        assert!(!doc.holds_nul_bytes(), "the mark outlived the NUL");
        assert!(!actions.iter().any(|a| matches!(a, FileAction::Notice(_))));
    }

    /// T0205, review of #422: the streaming load of a large file maps each
    /// NUL too, and the document it gives, with tabs on and off, is marked,
    /// noticed once and never saved.
    pub fn a_large_nul_file_streams_whole_and_is_never_saved() {
        let (dir, path) = nul_file("nul-stream");
        let loaded = load_to_buffer_with_progress(
            std::path::Path::new(&path),
            NUL_FILE.len() as u64,
            (0, 0, 0),
        );
        let StreamLoadResult::Success { buffer, nul_bytes } = loaded else {
            panic!("the streaming load failed");
        };
        assert_eq!(
            buffer_text_no_leak(&buffer),
            NUL_FILE_SHOWN,
            "the streaming load did not show the NUL as U+FFFD"
        );
        assert!(nul_bytes, "the streaming load lost the mark");

        for tabs_enabled in [true, false] {
            let what = format!("large file, tabs {tabs_enabled}");
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let mut files = FileController::default();
            let streamed = fltk::text::TextBuffer::default();
            streamed.clone().set_text(NUL_FILE_SHOWN);
            let actions = files.open_large_file_buffer(
                path.clone(),
                streamed,
                true,
                &mut tabs,
                tabs_enabled,
                &Cleared(()),
            );
            assert_whole(&tabs, &what);
            assert_noticed(&actions, &what);
            tabs.active_doc()
                .expect("the document")
                .buffer
                .clone()
                .insert(0, "x");
            let saved = files.file_save(&mut tabs, &PluginManager::new(false), (0, 0, 0), true);
            let on_disk = std::fs::read(&path).expect("the file is still there");
            assert_eq!(on_disk, NUL_FILE, "{what}: Save changed the file on disk");
            assert!(
                saved.iter().any(|a| matches!(a, FileAction::ShowError(_))),
                "{what}: Save did not say why"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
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
            save_refusal(doc).is_none(),
            "the new Untitled kept the NUL file's mark and cannot be saved"
        );
    }

    /// T0205: a tail or a chunk of a large file goes through the same load,
    /// and its save (which writes that range back into the file) refuses.
    pub fn a_nul_tail_or_chunk_is_never_saved() {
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
            let saved = files.file_save(&mut tabs, &PluginManager::new(false), (0, 0, 0), true);
            let on_disk = std::fs::read(&path).expect("the file is still there");
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(on_disk, NUL_FILE, "{what}: Save changed the file on disk");
            assert!(
                saved.iter().any(|a| matches!(a, FileAction::ShowError(_))),
                "{what}: Save did not say why"
            );
        }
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
