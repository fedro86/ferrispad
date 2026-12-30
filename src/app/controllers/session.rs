use std::cell::RefCell;
use std::fs;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use fltk::text::TextEditor;

use super::tabs::{GroupColor, GroupId, TabGroup, TabManager};
use crate::app::domain::document::{Document, DocumentId, FileText, UnreadEdits, part_label};
use crate::app::domain::settings::AppSettings;
use crate::app::services::disk_state::DiskState;
use crate::app::services::file_size::{
    FilePart, PartKind, format_size, max_editable_bytes, read_part, read_whole,
};
use crate::app::services::text_ops::shorten_middle;

/// The longest file or tab name a restore notice shows, as the file
/// notices do (T0210).
const NOTICE_NAME_CHARS: usize = 40;
use crate::app::services::session::{
    self, DEFAULT_SESSION_NAME, DocumentSession, SessionData, SessionRestore,
};

/// Result of restoring a session. AppState uses this to perform
/// cross-cutting operations (highlighting, buffer binding, etc.).
pub struct RestoreResult {
    pub last_open_directory: Option<String>,
    /// Entries (key, owner) of an instance that is gone that came back as
    /// tabs (T0101): see [`session::Ownership::adopt`].
    pub adopted: Vec<(String, String)>,
    /// Documents that need syntax highlighting: (id, path)
    pub highlight_docs: Vec<(DocumentId, String)>,
    /// Temp files of unsaved edits that could not be read (T0213): the
    /// next saves keep them, see [`SessionController::took`].
    pub unread: Vec<String>,
    /// Temp files that are gone: their entries have no edits left (T0213).
    pub gone: Vec<String>,
    /// Where the unsaved text of tabs that could not be bound to their
    /// files went (T0211), or could not be read (T0213): one toast line,
    /// or `None`.
    pub notice: Option<String>,
}

/// Manages session persistence (auto-save, restore, dirty tracking).
pub struct SessionController {
    /// Public for the tests, which cannot wait for the interval (T0253).
    pub last_auto_save: Instant,
    session_dirty: bool,
    /// Name of the currently active session (e.g. "default", "my-project").
    current_session_name: String,
    /// What this instance has had in the current session (T0101).
    ownership: session::Ownership,
    /// A copy of the current session name for another thread, kept in
    /// step by [`Self::set_session_name`] (T0134): see [`Self::shared_name`].
    shared_name: Option<Arc<Mutex<String>>>,
}

impl Default for SessionController {
    fn default() -> Self {
        Self {
            last_auto_save: Instant::now(),
            session_dirty: false,
            current_session_name: DEFAULT_SESSION_NAME.to_string(),
            ownership: session::Ownership::default(),
            shared_name: None,
        }
    }
}

impl SessionController {
    /// Create a new SessionController with the given session name.
    pub fn with_session_name(name: String) -> Self {
        Self {
            current_session_name: name,
            ..Default::default()
        }
    }

    /// The current session name, shared with another thread and kept up to
    /// date when the session changes. The single-instance listener reads it
    /// to take only the launches for the session open here (T0134).
    pub fn shared_name(&mut self) -> Arc<Mutex<String>> {
        let name = &self.current_session_name;
        self.shared_name
            .get_or_insert_with(|| Arc::new(Mutex::new(name.clone())))
            .clone()
    }

    /// Get the current session name.
    pub fn current_session_name(&self) -> &str {
        &self.current_session_name
    }

    /// Set the current session name.
    pub fn set_session_name(&mut self, name: String) {
        if let Some(shared) = &self.shared_name
            && let Ok(mut current) = shared.lock()
        {
            current.clone_from(&name);
        }
        self.current_session_name = name;
        // A different session file: nothing had in it yet (T0101).
        self.ownership = session::Ownership::default();
    }

    /// Save the session now (every save goes through here, T0101): this
    /// instance's documents, merged with what other instances have in the
    /// file, minus the copies this instance closed. The cursor of the
    /// document `editor` shows is stored first (T0253).
    pub fn save_now(
        &mut self,
        tab_manager: &mut TabManager,
        editor: &TextEditor,
        mode: SessionRestore,
        last_open_directory: Option<&str>,
    ) -> Result<(), crate::app::infrastructure::error::AppError> {
        tab_manager.store_cursor(editor);
        session::save_session(
            tab_manager,
            mode,
            last_open_directory,
            &self.current_session_name,
            &mut self.ownership,
        )
    }

    /// Record what a restore took over from the session (T0101).
    pub fn took(&mut self, restored: &RestoreResult) {
        for (key, owner) in &restored.adopted {
            self.ownership.adopt(key.clone(), owner.clone());
        }
        for temp_file in &restored.unread {
            self.ownership.keep_unread(temp_file.clone());
        }
        for temp_file in &restored.gone {
            self.ownership.settle(temp_file.clone());
        }
    }

    /// A tab that stands for `edits`, unsaved edits that could not be read
    /// back, is closing (T0213): `ask` whether to discard them for good.
    /// Kept, they stay in the session, and the tab may come back at the next
    /// start. Nothing is asked when none is unreadable any more (repaired,
    /// or gone). The message for the user when they could not be deleted.
    pub fn close_unread(
        &mut self,
        edits: &[UnreadEdits],
        ask: impl FnOnce(&str) -> bool,
    ) -> Option<String> {
        let dir = session::session_dir(&self.current_session_name);
        self.close_unread_in(&dir, edits, ask)
    }

    /// [`Self::close_unread`] with the session directory `dir`.
    pub(crate) fn close_unread_in(
        &mut self,
        dir: &std::path::Path,
        edits: &[UnreadEdits],
        ask: impl FnOnce(&str) -> bool,
    ) -> Option<String> {
        let limit = max_editable_bytes(u64::MAX);
        let unread: Vec<&UnreadEdits> = edits
            .iter()
            .filter(|e| session::read_temp_file_in(dir, &e.temp_file, limit).is_err())
            .collect();
        let name = shorten_middle(&unread.first()?.tab, NOTICE_NAME_CHARS);
        if !ask(&format!(
            "The unsaved edits of '{name}' could not be read back. They are kept in the session folder, and the tab may come back at the next start.\n\nDiscard them for good?"
        )) {
            return None;
        }
        let mut failed = None;
        for edit in unread {
            match session::discard_temp_file_in(dir, &edit.temp_file) {
                Ok(()) => self.ownership.settle(edit.temp_file.clone()),
                Err(e) => {
                    failed = Some(format!(
                        "The unsaved edits of '{name}' could not be deleted ({e}).\n\nThey are in {}",
                        dir.join(&edit.temp_file).display()
                    ));
                }
            }
        }
        failed
    }

    /// Mark that the session state has changed and should be auto-saved.
    pub fn mark_dirty(&mut self) {
        self.session_dirty = true;
    }

    /// Force-save the current session immediately, regardless of dirty state.
    pub fn force_save(
        &mut self,
        tab_manager: &mut TabManager,
        editor: &TextEditor,
        settings: &Rc<RefCell<AppSettings>>,
        last_open_directory: Option<&str>,
    ) {
        let session_mode = settings.borrow().session_restore;
        if session_mode == SessionRestore::Off {
            return;
        }
        if let Err(e) = self.save_now(tab_manager, editor, session_mode, last_open_directory) {
            eprintln!("Force-save session failed: {}", e);
        }
        self.session_dirty = false;
        self.last_auto_save = Instant::now();
    }

    /// Auto-save the session every 30 seconds if something changed.
    pub fn auto_save_if_needed(
        &mut self,
        tab_manager: &mut TabManager,
        editor: &TextEditor,
        settings: &Rc<RefCell<AppSettings>>,
        last_open_directory: Option<&str>,
    ) {
        const AUTO_SAVE_INTERVAL_SECS: u64 = 30;

        if !self.session_dirty {
            return;
        }
        if self.last_auto_save.elapsed().as_secs() < AUTO_SAVE_INTERVAL_SECS {
            return;
        }

        let session_mode = settings.borrow().session_restore;
        if session_mode == SessionRestore::Off {
            return;
        }

        if let Err(e) = self.save_now(tab_manager, editor, session_mode, last_open_directory) {
            eprintln!("Auto-save session failed: {}", e);
        }
        self.session_dirty = false;
        self.last_auto_save = Instant::now();
    }

    /// Load and restore session data into the tab manager.
    /// Returns `None` if session restore is off/disabled or no session exists.
    /// AppState must still call bind_active_buffer, update_window_title,
    /// rebuild_tab_bar, and plugin hooks after this returns.
    pub fn restore(
        tab_manager: &mut TabManager,
        settings: &Rc<RefCell<AppSettings>>,
        tabs_enabled: bool,
        session_name: &str,
    ) -> Option<RestoreResult> {
        let mode = settings.borrow().session_restore;
        if mode == SessionRestore::Off || !tabs_enabled {
            return None;
        }

        let session_data = session::load_session(mode, session_name)?;
        Some(Self::restore_data(
            tab_manager,
            settings,
            mode,
            &session_data,
            |temp_file| session::read_temp_file(temp_file, session_name),
        ))
    }

    /// Restore already-loaded session data into the tab manager.
    /// `read_temp` reads an unsaved-content temp file of the session, as
    /// [`session::read_temp_file`] does.
    pub fn restore_data(
        tab_manager: &mut TabManager,
        settings: &Rc<RefCell<AppSettings>>,
        mode: SessionRestore,
        session_data: &SessionData,
        read_temp: impl Fn(&str) -> std::io::Result<Option<String>>,
    ) -> RestoreResult {
        let last_open_directory = session_data.last_open_directory.clone();

        // Remove the initial untitled document
        if let Some(id) = tab_manager.active_id() {
            tab_manager.remove(id);
        }

        // Restore groups and build index -> GroupId mapping
        let restored_groups: Vec<TabGroup> = session_data
            .groups
            .iter()
            .map(|gs| TabGroup {
                id: GroupId(0), // placeholder, restore_groups assigns real ids
                name: gs.name.clone(),
                color: GroupColor::from_str(&gs.color).unwrap_or(GroupColor::Grey),
                collapsed: gs.collapsed,
            })
            .collect();
        let group_ids = tab_manager.restore_groups(restored_groups);

        let mut highlight_docs = Vec::new();
        let mut adopted = Vec::new();
        let mut notices = Vec::new();
        // Unsaved edits that could not be read: temp files, tab names.
        let mut unread = Vec::new();
        let mut unread_names = Vec::new();
        let mut gone = Vec::new();
        // No part is read longer than the editable limit (T0211).
        let max_bytes = max_editable_bytes(settings.borrow().max_editable_size_mb as u64);
        // The tab that was active when the session was saved. Every add_*
        // below activates the document it adds, so the choice is applied
        // once, after the last one (T0128). If that document was not
        // restored, the last one added stays active.
        let target_index = session_data.active_index;
        let mut target_id = None;

        for (i, doc_session) in session_data.documents.iter().enumerate() {
            let group_id = doc_session
                .group_index
                .and_then(|idx| group_ids.get(idx).copied());
            // The entry's unsaved text, in Full mode: its temp file and the
            // text the temp file holds.
            let mut unread_here = None;
            let unsaved = match (&doc_session.temp_file, mode) {
                (Some(temp_file), SessionRestore::Full) => match read_temp(temp_file) {
                    Ok(Some(text)) => Some(text),
                    Ok(None) => {
                        gone.push(temp_file.clone());
                        None
                    }
                    Err(e) => {
                        eprintln!("[session] Could not read {temp_file}: {e}");
                        unread.push(temp_file.clone());
                        unread_names.push(doc_session.display_name.as_str());
                        unread_here = Some(UnreadEdits {
                            temp_file: temp_file.clone(),
                            tab: doc_session.display_name.clone(),
                        });
                        None
                    }
                },
                _ => None,
            };
            // An entry whose edits are not restored can sit next to the one
            // for the file, or the same part of it (T0216), as it is on disk:
            // one tab stands for both (T0213).
            let edits_left = doc_session.temp_file.is_some() && unsaved.is_none();
            if edits_left && let Some(id) = find_same_file(tab_manager, doc_session, max_bytes) {
                if let Some(doc) = tab_manager.doc_by_id_mut(id) {
                    doc.unread_edits.extend(unread_here);
                }
                if i == target_index {
                    target_id = Some(id);
                }
                continue;
            }

            // Unsaved text that cannot be bound to its file (T0211): its
            // temp file, the text, and why, for the notice (`None` for an
            // untitled document, which never had a file).
            let mut unbound: Option<(String, Option<String>)> = None;
            let id = match (&doc_session.file_path, &doc_session.part, unsaved) {
                // The session file is untrusted: edits bound to a range
                // over the limit would make the save and the focus check
                // read all of it.
                (Some(_), Some(part), Some(temp_content))
                    if part.end.saturating_sub(part.start) > max_bytes =>
                {
                    let reason = format!(
                        "the lines they were made on are more than the {} FerrisPad edits at once",
                        format_size(max_bytes)
                    );
                    unbound = Some((temp_content, Some(reason)));
                    None
                }
                // A part of a file (T0211) comes back as that part, whatever
                // the file's size now: never as the whole file.
                (Some(path), Some(part), unsaved) => {
                    restore_part(tab_manager, path, part, unsaved, max_bytes)
                }
                // A whole file. An entry from before T0211 that held a part
                // with unsaved edits does not say which bytes they stand
                // for: below, its text comes back unbound to the file.
                (Some(path), None, unsaved)
                    if unsaved.is_none() || !was_a_part(&doc_session.display_name, path) =>
                {
                    // A file too large to edit whole is not opened (no
                    // dialogs at startup). Any other is read as File > Open
                    // reads it: bytes that are not valid shown as U+FFFD
                    // and marked, not refused (T0210, T0221), in the
                    // encoding its byte order mark names, else the one the
                    // session recorded, else UTF-8 (T0221).
                    let not_read = |e: std::io::Error| match e.kind() {
                        std::io::ErrorKind::NotFound => "the file no longer exists".to_string(),
                        std::io::ErrorKind::FileTooLarge => format!(
                            "the file is now too large to edit whole ({})",
                            format_size(fs::metadata(path).map_or(max_bytes, |m| m.len()))
                        ),
                        _ => format!("the file could not be read ({e})"),
                    };
                    let disk = DiskState::stat(std::path::Path::new(path));
                    let read = read_whole(std::path::Path::new(path), max_bytes)
                        .map(|bytes| {
                            let disk = disk.holding(&bytes);
                            let encoding = doc_session.encoding.unwrap_or_default();
                            (FileText::from_bytes(bytes, encoding), disk)
                        })
                        .map_err(not_read)
                        // Read in the session's encoding, it can be more
                        // text than on disk (review of #455).
                        .and_then(|(text, disk)| {
                            if text.exceeds(max_bytes) {
                                Err(format!(
                                    "read as {}, the file is now too large to edit whole (more than {})",
                                    text.format.encoding.label(),
                                    format_size(max_bytes)
                                ))
                            } else {
                                Ok((text, disk))
                            }
                        });
                    match (read, unsaved) {
                        (Ok((content, disk)), unsaved) => {
                            let id = tab_manager.add_from_file(path.clone(), &content);
                            if let Some(doc) = tab_manager.doc_by_id_mut(id) {
                                doc.set_disk(disk);
                            }
                            if let Some(temp_content) = unsaved
                                && let Some(doc) = tab_manager.doc_by_id_mut(id)
                            {
                                // Only overwrite the buffer if the temp content actually
                                // differs from the disk file (i.e., there are real unsaved
                                // edits). set_text() fires the modify callback which marks
                                // the document dirty, so skip it when content is identical.
                                // The temp copy holds the text as it goes to the file,
                                // NUL bytes and byte order mark included, and is
                                // decoded like the file (T0205, T0206). A copy that
                                // differs only in its disk format (another program
                                // added or removed the file's byte order mark since)
                                // is restored too: the format travels with the copy.
                                let mut temp_content = FileText::from_file(temp_content);
                                // Its U+FFFD stand for the file's bytes that are not
                                // UTF-8, as the file's own text does (T0210). The
                                // copy is UTF-8; the file's encoding is the one its
                                // save writes (T0221).
                                temp_content.format.invalid_bytes = content.format.invalid_bytes;
                                temp_content.format.encoding = content.format.encoding;
                                if temp_content != content {
                                    doc.restore_unsaved_text(&temp_content);
                                    // Edits of the file as it was then: a
                                    // save asks if it changed since (T0236).
                                    if let Some(edited) = &doc_session.disk {
                                        doc.disk = edited.clone();
                                    }
                                }
                            }
                            Some(id)
                        }
                        // Its unsaved edits are never dropped (T0211).
                        (Err(reason), Some(temp_content)) => {
                            unbound = Some((temp_content, Some(reason)));
                            None
                        }
                        // Nothing unsaved: nothing is lost.
                        (Err(reason), None) => {
                            eprintln!("[session] Skipping '{path}': {reason}");
                            None
                        }
                    }
                }
                (Some(_), _, Some(temp_content)) => {
                    let reason = "the session did not record which lines of the file they were";
                    unbound = Some((temp_content, Some(reason.to_string())));
                    None
                }
                (None, _, Some(temp_content)) => {
                    unbound = Some((temp_content, None));
                    None
                }
                _ => None,
            };
            // Unsaved text bound to no file comes back in an untitled tab:
            // an untitled document, or edits whose file could not take
            // them back, which never go over the whole file (T0211).
            let id = match (id, unbound) {
                (Some(id), _) => id,
                (None, Some((temp_content, reason))) => {
                    let id = tab_manager.add_untitled();
                    if let Some(doc) = tab_manager.doc_by_id_mut(id) {
                        doc.restore_unsaved_text(&FileText::from_file(temp_content));
                        if let Some(reason) = reason {
                            notices.push(format!(
                                "The unsaved edits of {} are in {}: {reason}",
                                shorten_middle(&doc_session.display_name, NOTICE_NAME_CHARS),
                                doc.display_name
                            ));
                        }
                    }
                    id
                }
                // Nothing to open for edits that could not be read: an empty
                // tab stands for them, so closing it can discard them.
                (None, None) if unread_here.is_some() => tab_manager.add_untitled(),
                (None, None) => continue,
            };

            // The tab stands for the entry from now on, unless the edits are
            // still in the entry, or another live instance still writes it
            // (T0101, T0216).
            let owner = session::entry_owner(doc_session, session_data);
            if !edits_left
                && session::can_take_over(&owner)
                && let Some(key) = session::entry_key(doc_session)
            {
                adopted.push((key, owner));
            }

            if let Some(doc) = tab_manager.doc_by_id_mut(id) {
                // The text may be shorter now, or other text (T0253).
                let saved = doc_session.cursor_position.clamp(0, doc.buffer.length());
                doc.cursor_position = doc.buffer.utf8_align(saved);
                doc.reading_order = doc_session.reading_order;
                doc.group_id = group_id;
                doc.unread_edits.extend(unread_here);
                if let Some(path) = doc.file_path.clone() {
                    highlight_docs.push((id, path));
                }
            }

            if i == target_index {
                target_id = Some(id);
            }
        }
        if let Some(id) = target_id {
            tab_manager.set_active(id);
        }

        if tab_manager.count() == 0 {
            tab_manager.add_untitled();
        }

        let notice = restore_notice(notices, &unread_names);

        RestoreResult {
            last_open_directory,
            adopted,
            highlight_docs,
            unread,
            gone,
            notice,
        }
    }
}

/// The one toast line that says where unsaved text went: `unbound`, a line
/// for each tab whose edits are in an untitled tab (T0211), and `unread`,
/// the names of the tabs whose edits could not be read (T0213).
fn restore_notice(mut unbound: Vec<String>, unread: &[&str]) -> Option<String> {
    let tabs = |n: usize| format!("{n} {}", if n == 1 { "tab" } else { "tabs" });
    match (unbound.len(), unread) {
        (0, []) => None,
        (1, []) => unbound.pop(),
        (n, []) => Some(format!(
            "The unsaved edits of {n} tabs are in Untitled tabs: their files could not take them back"
        )),
        (0, unread) => {
            let whose = match unread {
                [name] => shorten_middle(name, NOTICE_NAME_CHARS),
                _ => tabs(unread.len()),
            };
            Some(format!(
                "The unsaved edits of {whose} could not be read back: they are kept in the session folder"
            ))
        }
        (n, unread) => Some(format!(
            "Unsaved edits: {} came back as Untitled, {} could not be read back (kept in the session folder)",
            tabs(n),
            tabs(unread.len())
        )),
    }
}

/// Restore a part of a file (T0211). With its unsaved edits: the session's
/// text, bound to the bytes it was read from, so its save writes only while
/// the file still holds them (T0209), whatever the file's size now, and
/// even when the file is gone (the save says so). Without: the part as it
/// is now, opened again as Reload opens it, or skipped when it cannot be
/// read or is now longer than `max_bytes`, the editable limit (it had
/// nothing unsaved to lose).
fn restore_part(
    tab_manager: &mut TabManager,
    path: &str,
    part: &FilePart,
    unsaved: Option<String>,
    max_bytes: u64,
) -> Option<DocumentId> {
    let disk = DiskState::stat(std::path::Path::new(path));
    let (text, part, edited) = match unsaved {
        Some(temp_content) => {
            // An edit undone before the session was saved left the part's
            // own bytes: nothing is unsaved.
            let edited = !part.was_read_as(temp_content.as_bytes());
            let text = FileText::from_range(temp_content, part.start == 0);
            (text, part.clone(), edited)
        }
        None => match read_part(std::path::Path::new(path), part.kind, max_bytes) {
            Ok((content, part)) => (FileText::from_range(content, part.start == 0), part, false),
            Err(e) => {
                eprintln!("[session] Skipping '{path}' ({}): {e}", part.kind.label());
                return None;
            }
        },
    };
    let id = tab_manager.add_from_file(path.to_string(), &text);
    if let Some(doc) = tab_manager.doc_by_id_mut(id) {
        doc.set_part(part);
        doc.set_disk(disk);
        doc.has_unsaved_changes.set(edited);
    }
    Some(id)
}

/// The tab that already holds the entry's file, or the same part of it
/// (T0216): the part as the session names it, or as it opens now. Lines
/// 1-100 of a file that has four open as lines 1-4 (T0215).
fn find_same_file(
    tab_manager: &TabManager,
    entry: &DocumentSession,
    max_bytes: u64,
) -> Option<DocumentId> {
    let path = entry.file_path.as_deref()?;
    tab_manager
        .find_file(path, entry.part.as_ref())
        .or_else(|| {
            let kind = entry.part.as_ref()?.kind;
            let (_, now) = read_part(std::path::Path::new(path), kind, max_bytes).ok()?;
            tab_manager.find_file(path, Some(&now))
        })
}

/// Whether an entry from before T0211, which has no part record, held a
/// part of its file: its tab had a part's name, `app.log (tail)` or
/// `app.log (lines 3-4)`, not the file's.
fn was_a_part(display_name: &str, path: &str) -> bool {
    let tail = part_label(path, PartKind::Tail { lines: 0 });
    let Some(stem) = tail.strip_suffix("(tail)") else {
        return false;
    };
    display_name == tail
        || display_name
            .strip_prefix(stem)
            .and_then(|rest| rest.strip_prefix("(lines "))
            .is_some_and(|rest| rest.ends_with(')'))
}

/// Checks that build documents (hence FLTK `TextBuffer`s), so they must run
/// on the process main thread (see `tabs::main_thread_checks`). Called by
/// `tests/fltk_main_thread.rs` (T0089); not part of the public API.
#[doc(hidden)]
pub mod main_thread_checks {
    use super::*;
    use crate::app::domain::messages::Message;
    use std::path::PathBuf;

    fn untitled_session(temp_file: &str) -> DocumentSession {
        DocumentSession {
            file_path: None,
            display_name: "Untitled".to_string(),
            cursor_position: 0,
            temp_file: Some(temp_file.to_string()),
            was_dirty: true,
            group_index: None,
            owner: None,
            part: None,
            encoding: None,
            disk: None,
            reading_order: Default::default(),
        }
    }

    /// T0091: a Full restore of two unsaved untitled tabs names them
    /// "Untitled" and "Untitled 2", although startup created (and restore
    /// removed) a default untitled document first.
    pub fn untitled_full_restore_numbers_from_one() {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled(); // AppState::new's default document
        let settings = Rc::new(RefCell::new(AppSettings {
            session_restore: SessionRestore::Full,
            ..AppSettings::default()
        }));
        let data = SessionData {
            version: 1,
            active_index: 0,
            documents: vec![untitled_session("a.tmp"), untitled_session("b.tmp")],
            last_open_directory: None,
            groups: vec![],
            instance_id: None,
        };
        SessionController::restore_data(
            &mut tabs,
            &settings,
            SessionRestore::Full,
            &data,
            |name| Ok(Some(format!("unsaved text from {name}"))),
        );
        let names: Vec<&str> = tabs
            .documents()
            .iter()
            .map(|d| d.display_name.as_str())
            .collect();
        assert_eq!(names, ["Untitled", "Untitled 2"]);
    }

    fn file_session(path: &std::path::Path) -> DocumentSession {
        DocumentSession {
            file_path: Some(path.to_string_lossy().into_owned()),
            display_name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            cursor_position: 0,
            temp_file: None,
            was_dirty: false,
            group_index: None,
            owner: None,
            part: None,
            encoding: None,
            disk: None,
            reading_order: Default::default(),
        }
    }

    /// Restore `documents` with `active_index` into a fresh tab manager (with
    /// AppState::new's default document) and return the active tab's name.
    fn restored_active_name(
        mode: SessionRestore,
        documents: Vec<DocumentSession>,
        active_index: usize,
    ) -> String {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let settings = Rc::new(RefCell::new(AppSettings {
            session_restore: mode,
            ..AppSettings::default()
        }));
        let data = SessionData {
            version: 1,
            active_index,
            documents,
            last_open_directory: None,
            groups: vec![],
            instance_id: None,
        };
        SessionController::restore_data(&mut tabs, &settings, mode, &data, |name| {
            Ok(Some(format!("unsaved text from {name}")))
        });
        tabs.active_doc()
            .map(|d| d.display_name.clone())
            .unwrap_or_default()
    }

    /// A fresh temp directory holding `a.txt`, `b.txt` and `c.txt`.
    fn fixture_files(tag: &str) -> (std::path::PathBuf, Vec<std::path::PathBuf>) {
        let dir =
            std::env::temp_dir().join(format!("ferrispad-t0128-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create the fixture directory");
        let paths = ["a.txt", "b.txt", "c.txt"]
            .iter()
            .map(|name| {
                let path = dir.join(name);
                fs::write(&path, format!("{name}\n")).expect("write a fixture file");
                path
            })
            .collect();
        (dir, paths)
    }

    /// T0128: a restore leaves active the tab that was active when the
    /// session was saved, not the last one added; files and unsaved
    /// untitled documents alike. An index past the restored documents
    /// keeps the last one active, as before.
    pub fn restore_keeps_the_active_document() {
        let (dir, paths) = fixture_files("restore");
        let files = || paths.iter().map(|p| file_session(p)).collect::<Vec<_>>();

        let first = restored_active_name(SessionRestore::SavedFiles, files(), 0);
        let middle = restored_active_name(SessionRestore::Full, files(), 1);
        let untitled = restored_active_name(
            SessionRestore::Full,
            vec![
                untitled_session("a.tmp"),
                untitled_session("b.tmp"),
                file_session(&paths[2]),
            ],
            1,
        );
        let past_the_end = restored_active_name(SessionRestore::Full, files(), 7);
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(first, "a.txt", "active_index 0 over three files");
        assert_eq!(middle, "b.txt", "active_index 1 over three files");
        assert_eq!(
            untitled, "Untitled 2",
            "active_index 1, an unsaved untitled tab"
        );
        assert_eq!(
            past_the_end, "c.txt",
            "an index past the end keeps the last tab"
        );
    }

    /// T0253: a restored cursor is inside its tab's text and never inside a
    /// character. The file may have changed since the save, and in SavedFiles
    /// mode the position may be one in unsaved text, which is not restored.
    pub fn a_restored_cursor_fits_the_text() {
        let (dir, paths) = fixture_files("cursor");
        let path = &paths[0];
        fs::write(path, "aéé\n").expect("write the file"); // 6 bytes
        let restored = |cursor_position| {
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            let settings = Rc::new(RefCell::new(AppSettings::default()));
            let data = SessionData {
                version: 1,
                active_index: 0,
                documents: vec![DocumentSession {
                    cursor_position,
                    ..file_session(path)
                }],
                last_open_directory: None,
                groups: vec![],
                instance_id: None,
            };
            let mode = SessionRestore::SavedFiles;
            SessionController::restore_data(&mut tabs, &settings, mode, &data, |_| Ok(None));
            tabs.active_doc().expect("the tab").cursor_position
        };
        let saved = [0, 1, 2, 3, 4, 5, 6, 7, i32::MAX, -1, i32::MIN];
        let cursors = saved.map(restored);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(cursors, [0, 1, 1, 3, 3, 5, 6, 6, 6, 0, 0]);
    }

    /// One tab of [`saved_then_restored_active`]: a file of the fixture
    /// directory, or an untitled tab with this text ("" stays empty).
    #[derive(Clone, Copy)]
    enum Tab<'a> {
        File(&'a std::path::Path),
        Untitled(&'a str),
    }

    /// Open `tabs` with the one at `active` active, save them the way
    /// `save_session` does, restore the result into a fresh tab manager, and
    /// return the active tab's name.
    fn saved_then_restored_active(
        mode: SessionRestore,
        dir: &std::path::Path,
        tabs: &[Tab],
        active: usize,
    ) -> String {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut open = TabManager::new(sender);
        let mut ids = Vec::new();
        for tab in tabs {
            let id = match tab {
                Tab::File(path) => {
                    let content = fs::read_to_string(path).expect("read a fixture file");
                    open.add_from_file(
                        path.to_string_lossy().into_owned(),
                        &FileText::from_file(content),
                    )
                }
                Tab::Untitled(text) => {
                    let id = open.add_untitled();
                    if let Some(doc) = open.doc_by_id_mut(id) {
                        doc.buffer.set_text(text);
                    }
                    id
                }
            };
            ids.push(id);
        }
        open.set_active(ids[active]);
        let (documents, active_index) =
            crate::app::services::session::session_documents(&open, mode, dir, "t0128")
                .expect("build the session entries");
        restored_active_name(mode, documents, active_index)
    }

    /// T0128: the saved `active_index` points at the active tab among the
    /// tabs that are saved, so a restart reopens on it. A tab the session
    /// does not keep (an untitled tab in SavedFiles mode, an empty one in
    /// Full mode) no longer shifts it. If the active tab itself is not
    /// kept, the nearest kept tab is active (the earlier one on a tie).
    pub fn save_keeps_the_active_document() {
        let (dir, paths) = fixture_files("save");
        let (a, b) = (Tab::File(&paths[0]), Tab::File(&paths[1]));

        let after_modified_untitled = saved_then_restored_active(
            SessionRestore::SavedFiles,
            &dir,
            &[Tab::Untitled("draft"), a, b],
            1,
        );
        let after_empty_untitled =
            saved_then_restored_active(SessionRestore::Full, &dir, &[Tab::Untitled(""), a, b], 1);
        let active_not_kept_between = saved_then_restored_active(
            SessionRestore::SavedFiles,
            &dir,
            &[a, Tab::Untitled("draft"), b],
            1,
        );
        let active_not_kept_last = saved_then_restored_active(
            SessionRestore::SavedFiles,
            &dir,
            &[a, b, Tab::Untitled("draft")],
            2,
        );
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(
            after_modified_untitled, "a.txt",
            "SavedFiles, a modified untitled tab before the active a.txt"
        );
        assert_eq!(
            after_empty_untitled, "a.txt",
            "Full, an empty untitled tab before the active a.txt"
        );
        assert_eq!(
            active_not_kept_between, "a.txt",
            "SavedFiles, the active untitled tab between a.txt and b.txt"
        );
        assert_eq!(
            active_not_kept_last, "b.txt",
            "SavedFiles, the active untitled tab after b.txt"
        );
    }

    /// T0205, red first: restoring a session tab of a file with a NUL byte
    /// shows all of it.
    pub fn restoring_a_nul_file_loads_whole() {
        let dir = std::env::temp_dir().join(format!(
            "ferrispad-checks-{}-nul-restore",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        let file = dir.join("test_file.txt");
        std::fs::write(
            &file,
            crate::app::controllers::file::main_thread_checks::NUL_FILE,
        )
        .expect("fixture");
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let settings = Rc::new(RefCell::new(AppSettings::default()));
        let data = SessionData {
            version: 1,
            active_index: 0,
            documents: vec![file_session(&file)],
            last_open_directory: None,
            groups: vec![],
            instance_id: None,
        };
        SessionController::restore_data(
            &mut tabs,
            &settings,
            SessionRestore::SavedFiles,
            &data,
            |_| Ok(None),
        );
        let _ = std::fs::remove_dir_all(&dir);
        let doc = tabs.active_doc().expect("the restored document");
        let text = crate::app::infrastructure::buffer::buffer_text_no_leak(&doc.buffer);
        assert!(
            text.contains(" [after NUL]") && text.contains("This line should be visible."),
            "restore: the buffer stops at the NUL: {text:?}"
        );
        assert_eq!(
            text,
            crate::app::controllers::file::main_thread_checks::NUL_FILE_SHOWN
        );
        assert_eq!(
            doc.nul_bytes(),
            crate::app::services::text_ops::NulBytes::Shown('\u{FFFD}'),
            "restore: the document does not know its NUL placeholder"
        );
    }

    /// T0205: unsaved edits of a file with NUL bytes survive a restart.
    /// The session's copy holds the text as it goes to the file, NUL bytes
    /// included; restored from it, the edits show again and a save would
    /// write the NUL bytes where they were.
    pub fn restoring_unsaved_nul_edits_keeps_the_nul_bytes() {
        use crate::app::controllers::file::main_thread_checks::{NUL_FILE, NUL_FILE_SHOWN};
        let dir = std::env::temp_dir().join(format!(
            "ferrispad-checks-{}-nul-restore-unsaved",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        let file = dir.join("test_file.txt");
        std::fs::write(&file, NUL_FILE).expect("fixture");
        let mut edited = b"x".to_vec();
        edited.extend_from_slice(NUL_FILE);

        // Save the session of the edited, unsaved file.
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut open = TabManager::new(sender);
        let raw = String::from_utf8(NUL_FILE.to_vec()).expect("UTF-8 fixture");
        let id = open.add_from_file(
            file.to_string_lossy().into_owned(),
            &FileText::from_file(raw),
        );
        open.doc_by_id(id)
            .expect("the document")
            .buffer
            .clone()
            .insert(0, "x");
        let (documents, active_index) = crate::app::services::session::session_documents(
            &open,
            SessionRestore::Full,
            &dir,
            "t0205",
        )
        .expect("build the session entries");
        let temp = documents[0].temp_file.clone().expect("a copy of the edits");
        let copy = std::fs::read(dir.join(&temp)).expect("the session's copy");

        // Restore it.
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let settings = Rc::new(RefCell::new(AppSettings::default()));
        let data = SessionData {
            version: 1,
            active_index,
            documents,
            last_open_directory: None,
            groups: vec![],
            instance_id: None,
        };
        SessionController::restore_data(
            &mut tabs,
            &settings,
            SessionRestore::Full,
            &data,
            |name| std::fs::read_to_string(dir.join(name)).map(Some),
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            String::from_utf8_lossy(&copy),
            String::from_utf8_lossy(&edited),
            "the session's copy does not hold the NUL byte"
        );
        let doc = tabs.active_doc().expect("the restored document");
        assert_eq!(
            crate::app::infrastructure::buffer::buffer_text_no_leak(&doc.buffer),
            format!("x{NUL_FILE_SHOWN}"),
            "restore: the unsaved edits are not shown"
        );
        assert!(doc.is_dirty(), "restore: the unsaved edits show as saved");
        assert_eq!(
            doc.text_for_disk().map(String::into_bytes),
            Some(edited.clone()),
            "restore: a save would not write the NUL bytes back"
        );

        // The file on disk lost its NUL bytes meanwhile: the copy's own
        // placeholder still decides how its NUL bytes are written.
        std::fs::create_dir_all(&dir).expect("scratch dir");
        std::fs::write(&file, "no NUL now\n").expect("fixture");
        let mut entry = file_session(&file);
        entry.temp_file = Some("edits.tmp".into());
        entry.was_dirty = true;
        let data = SessionData {
            version: 1,
            active_index: 0,
            documents: vec![entry],
            last_open_directory: None,
            groups: vec![],
            instance_id: None,
        };
        let copy_text = String::from_utf8(edited.clone()).expect("UTF-8 copy");
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        SessionController::restore_data(&mut tabs, &settings, SessionRestore::Full, &data, |_| {
            Ok(Some(copy_text.clone()))
        });
        let _ = std::fs::remove_dir_all(&dir);
        let doc = tabs.active_doc().expect("the restored document");
        assert_eq!(
            doc.text_for_disk().map(String::into_bytes),
            Some(edited),
            "restore over a changed file: a save would not write the NUL bytes back"
        );
    }

    /// T0205, review of 5b39d11: a file whose NUL bytes have no safe
    /// placeholder stays refused after a restart with unsaved edits. Its
    /// session copy holds the text as shown, without NUL bytes; restored
    /// from it, the document is still marked, and Save writes nothing.
    pub fn restoring_unsaved_edits_of_an_unsafe_nul_file_stays_refused() {
        use crate::app::controllers::file::{FileAction, FileController};
        use crate::app::services::text_ops::NulBytes;
        let dir = std::env::temp_dir().join(format!(
            "ferrispad-checks-{}-nul-restore-unsafe",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        let file = dir.join("test_file.txt");
        let bytes = "a\0b\u{FFFD}c\u{A4}d\n";
        std::fs::write(&file, bytes).expect("fixture");

        // Save the session of the edited, unsaved file.
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut open = TabManager::new(sender);
        let id = open.add_from_file(
            file.to_string_lossy().into_owned(),
            &FileText::from_file(bytes.into()),
        );
        open.doc_by_id(id)
            .expect("the document")
            .buffer
            .clone()
            .insert(0, "x");
        let (documents, active_index) = crate::app::services::session::session_documents(
            &open,
            SessionRestore::Full,
            &dir,
            "t0205-unsafe",
        )
        .expect("build the session entries");
        assert!(
            documents[0].temp_file.is_some(),
            "the session kept no copy of the edits"
        );

        // Restore it, then Save.
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let settings = Rc::new(RefCell::new(AppSettings::default()));
        let data = SessionData {
            version: 1,
            active_index,
            documents,
            last_open_directory: None,
            groups: vec![],
            instance_id: None,
        };
        SessionController::restore_data(
            &mut tabs,
            &settings,
            SessionRestore::Full,
            &data,
            |name| std::fs::read_to_string(dir.join(name)).map(Some),
        );
        let doc = tabs.active_doc().expect("the restored document");
        let restored = crate::app::infrastructure::buffer::buffer_text_no_leak(&doc.buffer);
        let nul_bytes = doc.nul_bytes();
        let actions = crate::app::controllers::file::main_thread_checks::save_unasked(
            &mut FileController::default(),
            &mut tabs,
            &crate::app::plugins::PluginManager::new(false),
        );
        let on_disk = std::fs::read(&file).expect("the file is still there");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            restored, "xa\u{FFFD}b\u{FFFD}c\u{A4}d\n",
            "restore: the unsaved edits are not shown"
        );
        assert_eq!(
            nul_bytes,
            NulBytes::Unsafe('\u{FFFD}'),
            "restore: the file lost its mark, so it could be saved"
        );
        assert_eq!(
            on_disk,
            bytes.as_bytes(),
            "restore: Save changed a file it cannot write back"
        );
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, FileAction::ShowError(m) if m.contains("NUL bytes"))),
            "restore: Save wrote nothing but did not say why"
        );
    }
    // ===== T0206: a UTF-8 byte order mark stays at the start =====

    /// A scratch folder and a file in it holding `bytes`.
    fn bom_fixture(name: &str, bytes: &[u8]) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("ferrispad-checks-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        let file = dir.join("bom.txt");
        std::fs::write(&file, bytes).expect("fixture");
        (dir, file)
    }

    /// `file` opened in a fresh tab manager, as the user opens it.
    fn open_for_session(file: &std::path::Path) -> TabManager {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut open = TabManager::new(sender);
        let raw = std::fs::read_to_string(file).expect("a UTF-8 fixture");
        open.add_from_file(
            file.to_string_lossy().into_owned(),
            &FileText::from_file(raw),
        );
        read_from(&mut open, file);
        open
    }

    /// The active document was just read from `file`, as the open records it
    /// (T0236).
    fn read_from(tabs: &mut TabManager, file: &std::path::Path) {
        let doc = tabs.active_doc_mut().expect("the document");
        doc.set_disk(DiskState::now(file));
    }

    /// Inserts `text` at `pos` of the active document, as typing does.
    fn type_at(tabs: &TabManager, pos: i32, text: &str) {
        tabs.active_doc()
            .expect("the document")
            .buffer
            .clone()
            .insert(pos, text);
    }

    /// The session entries of `open`, written in `dir` as the auto-save and
    /// the quit write them (both go through `session_documents`).
    fn write_session(open: &TabManager, dir: &std::path::Path) -> SessionData {
        let (documents, active_index) = crate::app::services::session::session_documents(
            open,
            SessionRestore::Full,
            dir,
            "t0206",
        )
        .expect("build the session entries");
        SessionData {
            version: 1,
            active_index,
            documents,
            last_open_directory: None,
            groups: vec![],
            instance_id: None,
        }
    }

    /// `data` restored at the next start (Full), its copies read from `dir`.
    fn restore_full(data: &SessionData, dir: &std::path::Path) -> TabManager {
        restore_with_result(data, dir).0
    }

    /// [`restore_full`], with what the restore reports.
    fn restore_with_result(
        data: &SessionData,
        dir: &std::path::Path,
    ) -> (TabManager, RestoreResult) {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut tabs = TabManager::new(sender);
        tabs.add_untitled();
        let settings = Rc::new(RefCell::new(AppSettings::default()));
        let result = SessionController::restore_data(
            &mut tabs,
            &settings,
            SessionRestore::Full,
            data,
            |name| session::read_temp_file_in(dir, name, u64::MAX),
        );
        (tabs, result)
    }

    /// The active document's text.
    fn active_text(tabs: &TabManager) -> String {
        crate::app::infrastructure::buffer::buffer_text_no_leak(
            &tabs.active_doc().expect("the restored document").buffer,
        )
    }

    /// Saves the active document; `file`'s bytes after the save.
    fn save_active(tabs: &mut TabManager, file: &std::path::Path) -> Vec<u8> {
        crate::app::controllers::file::main_thread_checks::save_unasked(
            &mut crate::app::controllers::file::FileController::default(),
            tabs,
            &crate::app::plugins::PluginManager::new(false),
        );
        std::fs::read(file).expect("the file is still there")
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

    /// T0221: a Windows-1252 file reopened as Windows-1252, edited and not
    /// saved: the session records its encoding, and at the next start the
    /// edits come back in it, so the save writes Windows-1252 byte for
    /// byte. Without the record the tab came back as UTF-8, and its save
    /// wrote UTF-8 without asking.
    pub fn encoding_a_restored_windows_1252_tab_saves_in_windows_1252() {
        use crate::app::services::encoding::TextEncoding;
        const LATIN: &[u8] = b"caf\xE9\r\nna\xEFve\r\n";
        let (dir, file) = bom_fixture("enc-1252-restore", LATIN);
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut open = TabManager::new(sender);
        open.add_from_file(
            file.to_string_lossy().into_owned(),
            &FileText::decoded_as(LATIN.to_vec(), TextEncoding::Windows1252),
        );
        read_from(&mut open, &file);
        type_at(&open, 0, "x");
        let data = write_session(&open, &dir);
        let recorded = data.documents.first().and_then(|d| d.encoding);
        // Through the session file's JSON, as the next start reads it.
        let json = serde_json::to_string(&data).expect("the session as JSON");
        let data: SessionData = serde_json::from_str(&json).expect("the session read back");

        let mut tabs = restore_full(&data, &dir);
        let text = active_text(&tabs);
        let dirty = tabs.active_doc().expect("the restored document").is_dirty();
        let label = tabs
            .active_doc()
            .expect("the restored document")
            .disk_format()
            .label();
        let on_disk = save_active(&mut tabs, &file);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(recorded, Some(TextEncoding::Windows1252));
        assert!(json.contains("\"encoding\":\"windows-1252\""), "{json}");
        assert_eq!(text, "xcafé\r\nnaïve\r\n", "the edits are not restored");
        assert!(dirty, "the unsaved edits show as saved");
        assert_eq!(label, "Windows-1252");
        assert_bytes(
            &on_disk,
            b"xcaf\xE9\r\nna\xEFve\r\n",
            "the restored tab saved in another encoding",
        );
    }

    /// T0231: each tab comes back in its own reading order, an untitled one
    /// too.
    pub fn reading_order_comes_back_with_each_tab() {
        use crate::app::domain::reading_order::ReadingOrder;
        let (dir, file) = bom_fixture("reading-order", b"text\n");
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut open = TabManager::new(sender);
        open.add_from_file(
            file.to_string_lossy().into_owned(),
            &FileText::from_file("text\n".to_string()),
        );
        open.add_untitled();
        type_at(&open, 0, "x");
        open.active_doc_mut().expect("the untitled").reading_order = ReadingOrder::RightToLeft;
        let data = write_session(&open, &dir);
        let restored = restore_full(&data, &dir);
        let orders: Vec<_> = restored
            .documents()
            .iter()
            .map(|d| d.reading_order)
            .collect();
        // The "Saved files" mode keeps the file's tab only, and its order.
        for id in open.documents().iter().map(|d| d.id).collect::<Vec<_>>() {
            open.doc_by_id_mut(id).expect("a tab").reading_order = ReadingOrder::RightToLeft;
        }
        let mode = SessionRestore::SavedFiles;
        let (saved, _) =
            crate::app::services::session::session_documents(&open, mode, &dir, "t0231")
                .expect("build the session entries");
        let saved: Vec<_> = saved.iter().map(|d| d.reading_order).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            orders,
            [ReadingOrder::LeftToRight, ReadingOrder::RightToLeft]
        );
        assert_eq!(saved, [ReadingOrder::RightToLeft], "Saved files");
    }

    /// Review round 2 of #455: read in the encoding the session recorded,
    /// a file can be more text than FerrisPad edits at once (600 KB of
    /// 0xE9 are 1.2 MB of text in Windows-1252, over a 1 MB limit). The
    /// restore does not open it: a clean tab is left out, and a tab's
    /// unsaved edits come back in an untitled tab, with a notice that says
    /// why. Under a limit it fits, the same session restores the file.
    pub fn encoding_a_restore_over_the_limit_keeps_the_edits_apart() {
        use crate::app::services::encoding::TextEncoding;
        let latin = vec![0xE9u8; 600 * 1024];
        let (dir, file) = bom_fixture("enc-restore-limit", &latin);
        let path = file.to_string_lossy().into_owned();
        let session = |edit: bool| {
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut open = TabManager::new(sender);
            open.add_from_file(
                path.clone(),
                &FileText::decoded_as(latin.clone(), TextEncoding::Windows1252),
            );
            if edit {
                type_at(&open, 0, "x");
            }
            let data = write_session(&open, &dir);
            assert_eq!(
                data.documents.first().and_then(|d| d.encoding),
                Some(TextEncoding::Windows1252)
            );
            data
        };
        let restore = |data: &SessionData, max_mb: u32| {
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let settings = Rc::new(RefCell::new(AppSettings {
                large_file_warning_mb: 10,
                max_editable_size_mb: max_mb,
                ..AppSettings::default()
            }));
            let result = SessionController::restore_data(
                &mut tabs,
                &settings,
                SessionRestore::Full,
                data,
                |name| std::fs::read_to_string(dir.join(name)).map(Some),
            );
            let bound = tabs
                .documents()
                .iter()
                .any(|d| d.file_path.as_deref() == Some(path.as_str()));
            (tabs, bound, result.notice)
        };
        let clean = session(false);
        let edited = session(true);
        let (_, clean_bound, clean_notice) = restore(&clean, 1);
        let (tabs, edited_bound, edited_notice) = restore(&edited, 1);
        let edits = active_text(&tabs);
        let (tabs, fits_bound, _) = restore(&clean, 10);
        let fits = active_text(&tabs);
        let _ = std::fs::remove_dir_all(&dir);

        assert!(!clean_bound, "a clean tab over the limit was restored");
        assert_eq!(clean_notice, None, "nothing unsaved, nothing to tell");
        assert!(!edited_bound, "an edited tab over the limit was restored");
        assert_eq!(
            edited_notice.as_deref(),
            Some(
                "The unsaved edits of bom.txt are in Untitled: read as Windows-1252, the file is now too large to edit whole (more than 1.0 MB)"
            )
        );
        assert!(
            edits.starts_with("xéé") && edits.chars().count() == 600 * 1024 + 1,
            "the unsaved edits were lost"
        );
        assert!(
            fits_bound,
            "under a limit it fits, the file was not restored"
        );
        assert_eq!(fits, "é".repeat(600 * 1024));
    }

    /// T0213, red first: unsaved edits that cannot be read back (here,
    /// their temp file is no longer UTF-8) are announced, and the next
    /// saves keep the temp file and its entry, whichever instance wrote
    /// them: one that is gone, or this one (a session left and opened
    /// again). The file itself opens once, however many restarts follow.
    pub fn unreadable_unsaved_edits_are_kept_and_announced() {
        for (writer, us) in [("999999999-1", "999999998-1"), ("t0213", "t0213")] {
            let what = format!("written by {writer}, restored by {us}");
            let (dir, file) = bom_fixture("t0213-unread", b"text\n");
            let save = |tabs: &TabManager, me: &str, ownership: &mut session::Ownership| {
                session::save_session_in(tabs, SessionRestore::Full, None, &dir, me, ownership)
                    .expect("save the session");
                let json = std::fs::read_to_string(dir.join("session.json")).expect("the session");
                serde_json::from_str::<SessionData>(&json).expect("the session read back")
            };
            let open = open_for_session(&file);
            type_at(&open, 0, "x");
            let mut data = save(&open, writer, &mut session::Ownership::default());
            let temp = data.documents[0].temp_file.clone().expect("a temp file");
            const BROKEN: &[u8] = b"x\xFFtext\n";
            std::fs::write(dir.join(&temp), BROKEN).expect("break the temp file");

            for restart in 1..=3 {
                let (tabs, result) = restore_with_result(&data, &dir);
                assert_eq!(
                    (tabs.count(), active_text(&tabs).as_str()),
                    (1, "text\n"),
                    "{what}, restart {restart}: the tabs"
                );
                let mut controller = SessionController::default();
                controller.took(&result);
                data = save(&tabs, us, &mut controller.ownership);
                assert_eq!(
                    std::fs::read(dir.join(&temp)).ok().as_deref(),
                    Some(BROKEN),
                    "{what}, restart {restart}: the save deleted the unsaved edits"
                );
                assert!(
                    data.documents
                        .iter()
                        .any(|d| d.temp_file.as_deref() == Some(temp.as_str())),
                    "{what}, restart {restart}: the session forgot the unsaved edits"
                );
                assert_eq!(
                    result.notice.as_deref(),
                    Some(
                        "The unsaved edits of bom.txt could not be read back: they are kept in the session folder"
                    ),
                    "{what}, restart {restart}: the user is not told"
                );
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// The session in `dir` after `tabs` are saved in it by `me`.
    fn save_as_instance(
        tabs: &TabManager,
        dir: &std::path::Path,
        me: &str,
        controller: &mut SessionController,
    ) -> SessionData {
        session::save_session_in(
            tabs,
            SessionRestore::Full,
            None,
            dir,
            me,
            &mut controller.ownership,
        )
        .expect("save the session");
        let json = std::fs::read_to_string(dir.join("session.json")).expect("the session");
        serde_json::from_str(&json).expect("the session read back")
    }

    /// `bom.txt` with unsaved edits and a clean `other.txt`, saved by an
    /// instance that is gone: the folder, the session and the temp file.
    fn session_with_edits(name: &str) -> (std::path::PathBuf, SessionData, std::path::PathBuf) {
        let (dir, file) = bom_fixture(name, b"text\n");
        let other = dir.join("other.txt");
        std::fs::write(&other, "o\n").expect("fixture");
        let mut open = open_for_session(&file);
        type_at(&open, 0, "x");
        open.add_from_file(
            other.to_string_lossy().into_owned(),
            &FileText::from_file("o\n".into()),
        );
        let data = save_as_instance(
            &open,
            &dir,
            "999999999-1",
            &mut SessionController::default(),
        );
        let temp = dir.join(data.documents[0].temp_file.as_ref().expect("a temp file"));
        (dir, data, temp)
    }

    fn tab_names(tabs: &TabManager) -> Vec<&str> {
        tabs.documents()
            .iter()
            .map(|d| d.display_name.as_str())
            .collect()
    }

    /// T0213, review of #469 (B2), red first: closing the tab whose edits
    /// could not be read back asks once whether to discard them. Kept, the
    /// tab comes back at the next start; discarded, the temp file and the
    /// entry are gone, and so is the tab. An entry with no file to open (an
    /// untitled tab's) comes back as an empty tab, so it can be closed too.
    pub fn closing_a_tab_with_unread_edits_can_discard_them() {
        for untitled in [false, true] {
            let what = if untitled { "untitled" } else { "a file" };
            let (dir, mut data, temp) = session_with_edits("t0213-discard");
            std::fs::write(&temp, b"\xFF").expect("break the temp file");
            if untitled {
                data.documents[0].file_path = None;
                data.documents[0].display_name = "Untitled".to_string();
                let json = serde_json::to_string(&data).expect("the session as JSON");
                std::fs::write(dir.join("session.json"), json).expect("the session");
            }
            let name = data.documents[0].display_name.clone();
            for (restart, discard) in [(1, false), (2, true), (3, true)] {
                let (mut tabs, result) = restore_with_result(&data, &dir);
                let me = format!("99999999{restart}-1");
                let mut controller = SessionController::default();
                controller.took(&result);
                save_as_instance(&tabs, &dir, &me, &mut controller);
                let ours = tabs
                    .documents()
                    .iter()
                    .find(|d| d.display_name == name)
                    .map(|d| (d.id, d.unread_edits.clone()));
                if restart == 3 {
                    assert_eq!(ours, None, "{what}: discarded edits came back");
                    assert_eq!(result.notice, None, "{what}");
                    assert_eq!(tab_names(&tabs), ["other.txt"], "{what}");
                    break;
                }
                let (id, edits) = ours.unwrap_or_else(|| panic!("{what}: no tab to close"));
                let mut asked = Vec::new();
                let error = controller.close_unread_in(&dir, &edits, |question| {
                    asked.push(question.to_string());
                    discard
                });
                tabs.remove(id);
                data = save_as_instance(&tabs, &dir, &me, &mut controller);
                assert_eq!(asked.len(), 1, "{what}, restart {restart}: {asked:?}");
                assert!(asked[0].contains(&name), "{asked:?}");
                assert_eq!(error, None, "{what}");
                assert_eq!(temp.exists(), !discard, "{what}: the temp file");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// T0213, review of #469 (B3), red first: when the temp file is gone,
    /// no edits are left: the file comes back as one clean tab, with no
    /// notice, and closed it stays closed. (One more tab of it opened at
    /// each restart.)
    pub fn an_entry_whose_temp_file_is_gone_restores_once() {
        let (dir, mut data, temp) = session_with_edits("t0213-gone");
        std::fs::remove_file(&temp).expect("remove the temp file");
        let mut seen = Vec::new();
        for restart in 1..=4 {
            let (mut tabs, result) = restore_with_result(&data, &dir);
            let mut controller = SessionController::default();
            controller.took(&result);
            let me = format!("99999999{restart}-1");
            let mut names: Vec<_> = tab_names(&tabs).iter().map(|n| n.to_string()).collect();
            names.sort();
            seen.push((names, result.notice));
            data = save_as_instance(&tabs, &dir, &me, &mut controller);
            if restart == 3 {
                let id = tabs
                    .documents()
                    .iter()
                    .find(|d| d.display_name == "bom.txt")
                    .map(|d| d.id)
                    .expect("the tab");
                tabs.remove(id);
                data = save_as_instance(&tabs, &dir, &me, &mut controller);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        let both = (vec!["bom.txt".to_string(), "other.txt".to_string()], None);
        let closed = (vec!["other.txt".to_string()], None);
        assert_eq!(seen, [both.clone(), both.clone(), both, closed]);
    }

    /// What [`whole_file_and_tail_session`] writes: whose entry has unsaved
    /// edits, the edits (`None`: their temp file is gone), and which entry
    /// comes first.
    #[derive(Debug, Clone, Copy)]
    struct WholeAndTail {
        edited_tail: bool,
        edits: Option<&'static [u8]>,
        tail_first: bool,
    }

    impl WholeAndTail {
        /// Either entry edited, in either order.
        fn all(edits: Option<&'static [u8]>) -> [Self; 4] {
            [(true, false), (true, true), (false, false), (false, true)].map(
                |(edited_tail, tail_first)| Self {
                    edited_tail,
                    edits,
                    tail_first,
                },
            )
        }

        /// The name of the tab with the edits, and the other one's.
        fn names(self) -> (&'static str, &'static str) {
            if self.edited_tail {
                ("bom.txt (tail)", "bom.txt")
            } else {
                ("bom.txt", "bom.txt (tail)")
            }
        }
    }

    /// `bom.txt` whole and its last two lines, open in one session left by
    /// an instance that is gone. The session is in the file's folder.
    fn whole_file_and_tail_session(tag: &str, case: WholeAndTail) -> (PathBuf, SessionData) {
        let (dir, file) = bom_fixture(tag, b"one\ntwo\nthree\nfour\n");
        let (_, part) = read_part(&file, PartKind::Tail { lines: 2 }, 100).expect("the tail");
        let mut whole = file_session(&file);
        let mut tail = DocumentSession {
            display_name: part_label(&file.to_string_lossy(), part.kind),
            part: Some(part),
            ..file_session(&file)
        };
        let edited = if case.edited_tail {
            &mut tail
        } else {
            &mut whole
        };
        edited.temp_file = Some("edits.tmp".to_string());
        edited.was_dirty = true;
        if let Some(edits) = case.edits {
            std::fs::write(dir.join("edits.tmp"), edits).expect("the unsaved edits");
        }
        let data = SessionData {
            version: 1,
            active_index: 0,
            documents: if case.tail_first {
                vec![tail, whole]
            } else {
                vec![whole, tail]
            },
            last_open_directory: None,
            groups: vec![],
            instance_id: Some("999999999-1".to_string()),
        };
        let json = serde_json::to_string(&data).expect("the session as JSON");
        std::fs::write(dir.join("session.json"), json).expect("write the session");
        (dir, data)
    }

    /// The tabs, by name, each with how many unreadable edits it stands for.
    fn tabs_and_unread(tabs: &TabManager) -> Vec<(&str, usize)> {
        let mut found: Vec<_> = tabs
            .documents()
            .iter()
            .map(|d| (d.display_name.as_str(), d.unread_edits.len()))
            .collect();
        found.sort();
        found
    }

    fn entry_names(data: &SessionData) -> Vec<&str> {
        data.documents
            .iter()
            .map(|d| d.display_name.as_str())
            .collect()
    }

    /// The session [`whole_file_and_tail_session`] writes after `x` was
    /// typed in one of the two and undone: its unsaved text is the file's.
    fn undone_edits() -> [WholeAndTail; 4] {
        WholeAndTail::all(None).map(|case| WholeAndTail {
            edits: Some(if case.edited_tail {
                b"three\nfour\n"
            } else {
                b"one\ntwo\nthree\nfour\n"
            }),
            ..case
        })
    }

    /// One start of the app: the session restored, and saved by `me`.
    fn start(
        data: &SessionData,
        dir: &std::path::Path,
        me: &str,
    ) -> (TabManager, SessionController) {
        let (tabs, result) = restore_with_result(data, dir);
        let mut controller = SessionController::default();
        controller.took(&result);
        save_as_instance(&tabs, dir, me, &mut controller);
        (tabs, controller)
    }

    fn close(tabs: &mut TabManager, name: &str) {
        let id = tabs
            .documents()
            .iter()
            .find(|d| d.display_name == name)
            .map(|d| d.id)
            .expect("the tab to close");
        tabs.remove(id);
    }

    /// T0216, red first: `x` typed in a tail and undone, then FerrisPad
    /// quit without saving. The next start shows the tail without unsaved
    /// changes; closed then, it came back at every start while the whole
    /// file was open. The same the other way round.
    pub fn session_identity_a_closed_part_stays_closed() {
        for case in undone_edits() {
            let (dir, data) = whole_file_and_tail_session("t0216-closed", case);
            let (edited, other) = case.names();
            let (mut tabs, mut controller) = start(&data, &dir, "999999991-1");
            assert_eq!(tabs.count(), 2, "{case:?}");
            close(&mut tabs, edited);
            let after = save_as_instance(&tabs, &dir, "999999991-1", &mut controller);
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(entry_names(&after), [other], "{case:?}");
        }
    }

    /// T0216, red first: the same session, only started and quit: the tab
    /// comes back once, not once more at each start.
    pub fn session_identity_an_undone_edit_does_not_multiply_its_tab() {
        for case in undone_edits() {
            let (dir, mut data) = whole_file_and_tail_session("t0216-undone", case);
            let mut entries = Vec::new();
            for restart in 1..=3 {
                let me = format!("99999999{restart}-1");
                let (tabs, mut controller) = start(&data, &dir, &me);
                data = save_as_instance(&tabs, &dir, &me, &mut controller);
                entries.push(data.documents.len());
            }
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(entries, [2, 2, 2], "{case:?}: entries after each start");
        }
    }

    /// Every unsaved text the session `data` in `dir` lists, sorted.
    fn unsaved_texts(data: &SessionData, dir: &std::path::Path) -> Vec<String> {
        let mut texts: Vec<String> = data
            .documents
            .iter()
            .filter_map(|d| d.temp_file.as_ref())
            .map(|name| {
                let text = std::fs::read(dir.join(name)).expect("the temp file of an entry");
                String::from_utf8(text).expect("UTF-8")
            })
            .collect();
        texts.sort();
        texts
    }

    /// The temp files in `dir`, sorted.
    fn temp_files(dir: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("the session folder")
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .into_string()
                    .expect("UTF-8")
            })
            .filter(|name| name.ends_with(".tmp"))
            .collect();
        names.sort();
        names
    }

    /// The one tab with unsaved edits.
    fn edited_tab(tabs: &TabManager) -> &Document {
        let mut edited = tabs.documents().iter().filter(|d| d.is_dirty());
        let doc = edited.next().expect("a tab with unsaved edits");
        assert!(edited.next().is_none(), "one tab with unsaved edits");
        doc
    }

    /// T0216, red first: two FerrisPads started together restore the same
    /// unsaved edits, of an instance that is gone, before either saves. Each
    /// goes on editing: the last one to save must not write over the other's
    /// text. A whole file, a tail, and an untitled document.
    pub fn session_identity_two_started_together_keep_both_edits() {
        let mut cases: Vec<_> = WholeAndTail::all(Some(b"edited\n"))
            .map(|case| (case, false))
            .into();
        cases.push((cases[0].0, true));
        for (case, untitled) in cases {
            let what = format!("{case:?}, untitled {untitled}");
            let (dir, mut data) = whole_file_and_tail_session("t0216-together", case);
            if untitled {
                let entry = data.documents.iter_mut().find(|d| d.temp_file.is_some());
                let entry = entry.expect("the edited entry");
                entry.file_path = None;
                entry.part = None;
                entry.display_name = "Untitled".to_string();
                let json = serde_json::to_string(&data).expect("the session as JSON");
                std::fs::write(dir.join("session.json"), json).expect("write the session");
            }
            let mut windows = ["999999991-1", "999999992-1"].map(|me| {
                let (tabs, result) = restore_with_result(&data, &dir);
                let mut controller = SessionController::default();
                controller.took(&result);
                (me, tabs, controller)
            });
            for (me, tabs, controller) in &mut windows {
                save_as_instance(tabs, &dir, me, controller);
            }
            for ((_, tabs, _), typed) in windows.iter().zip(["FIRST ", "SECOND "]) {
                edited_tab(tabs).buffer.clone().insert(0, typed);
            }
            for (me, tabs, controller) in &mut windows {
                data = save_as_instance(tabs, &dir, me, controller);
            }
            let texts = unsaved_texts(&data, &dir);
            let files = temp_files(&dir).len();
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(texts, ["FIRST edited\n", "SECOND edited\n"], "{what}");
            assert_eq!(files, 2, "{what}: temp files");
        }
    }

    /// T0216: a restored tab saves its edits to a temp file of its own, and
    /// the one it came from goes only when the new one and the session are
    /// written: when either write fails, the session on disk still brings
    /// the edits back. Then one save leaves one temp file.
    pub fn session_identity_a_failed_save_keeps_the_restored_edits() {
        for case in WholeAndTail::all(Some(b"edited\n")) {
            let (dir, data) = whole_file_and_tail_session("t0216-failed", case);
            let me = "999999991-1";
            let (tabs, result) = restore_with_result(&data, &dir);
            let mut controller = SessionController::default();
            controller.took(&result);
            let doc = edited_tab(&tabs);
            doc.buffer.clone().insert(0, "more ");
            let path = doc.file_path.as_deref().expect("a file");
            let new = dir.join(session::temp_file_name(path, doc.id.0, me));
            let mut save = |tabs: &TabManager| {
                let mode = SessionRestore::Full;
                session::save_session_in(tabs, mode, None, &dir, me, &mut controller.ownership)
            };
            let json = dir.join("session.json");
            let aside = dir.join("aside.json");

            // The new temp file cannot be written: a folder has its name.
            std::fs::create_dir(&new).expect("the folder");
            assert!(save(&tabs).is_err(), "{case:?}: the temp file was written");
            std::fs::remove_dir(&new).expect("the folder");
            assert_eq!(unsaved_texts(&data, &dir), ["edited\n"], "{case:?}");

            // It can, but session.json cannot.
            std::fs::rename(&json, &aside).expect("move the session");
            std::fs::create_dir(&json).expect("the folder");
            assert!(save(&tabs).is_err(), "{case:?}: the session was written");
            std::fs::remove_dir(&json).expect("the folder");
            std::fs::rename(&aside, &json).expect("the session back");
            assert_eq!(unsaved_texts(&data, &dir), ["edited\n"], "{case:?}");

            save(&tabs).expect("save the session");
            let json = std::fs::read(&json).expect("the session file");
            let after: SessionData = serde_json::from_slice(&json).expect("the session");
            let texts = unsaved_texts(&after, &dir);
            let files = temp_files(&dir);
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(texts, ["more edited\n"], "{case:?}");
            let new = new.file_name().expect("a name").to_string_lossy();
            assert_eq!(files, [new], "{case:?}: temp files");
        }
    }

    /// The most bytes this process can write to one file; `None`: no limit.
    /// A write past it stops there, as on a full disk. It holds for the
    /// whole process: only for a child process that runs one check.
    #[cfg(unix)]
    pub(crate) fn limit_file_size(bytes: Option<u64>) {
        // SAFETY: plain calls on a local struct; ignoring SIGXFSZ makes the
        // write return an error instead of ending the process.
        unsafe {
            libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
            let mut limit = std::mem::zeroed::<libc::rlimit>();
            assert_eq!(libc::getrlimit(libc::RLIMIT_FSIZE, &mut limit), 0);
            limit.rlim_cur = bytes.map_or(limit.rlim_max, |n| n as libc::rlim_t);
            assert_eq!(libc::setrlimit(libc::RLIMIT_FSIZE, &limit), 0);
        }
    }

    /// Whether this is the child process that may call [`limit_file_size`]
    /// for the check `name`. In the parent it runs that child, which must
    /// pass.
    #[cfg(unix)]
    pub(crate) fn in_cut_short_child(name: &str) -> bool {
        const CHILD: &str = "FERRISPAD_TEST_CUT_SHORT";
        if std::env::var_os(CHILD).is_some() {
            return true;
        }
        let exe = std::env::current_exe().expect("the test program");
        let mut child = std::process::Command::new(exe);
        let child = child.args(["--exact", name]).env(CHILD, "1").output();
        let child = child.expect("run the child");
        let said = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && said.contains("1 passed"),
            "{said}{}",
            String::from_utf8_lossy(&child.stderr)
        );
        false
    }

    /// T0216, red first: a save whose write is cut short, as on a full disk,
    /// leaves the session on disk and its unsaved edits as they were, and no
    /// file of its own. Run in a child process: see [`limit_file_size`].
    #[cfg(unix)]
    pub fn session_identity_a_save_cut_short_keeps_the_session() {
        if !in_cut_short_child("session_identity_a_save_cut_short_keeps_the_session") {
            return;
        }
        for case in WholeAndTail::all(Some(b"edited\n")) {
            let (dir, data) = whole_file_and_tail_session("t0216-cut", case);
            let me = "999999991-1";
            let (tabs, result) = restore_with_result(&data, &dir);
            let mut controller = SessionController::default();
            controller.took(&result);
            let mut save = |limit| {
                let mode = SessionRestore::Full;
                limit_file_size(limit);
                let saved = session::save_session_in(
                    &tabs,
                    mode,
                    None,
                    &dir,
                    me,
                    &mut controller.ownership,
                );
                limit_file_size(None);
                saved
            };
            // What a restart now would bring back, by the session on disk.
            let on_disk = || {
                let json = std::fs::read(dir.join("session.json")).expect("the session file");
                serde_json::from_slice::<SessionData>(&json)
                    .map(|data| unsaved_texts(&data, &dir))
                    .map_err(|e| e.to_string())
            };
            let typed = |text| edited_tab(&tabs).buffer.clone().insert(0, text);

            // Room for the unsaved text, not for all of session.json.
            typed("more ");
            assert!(save(Some(300)).is_err(), "{case:?}: not cut short");
            let after_session_cut = on_disk();
            save(None).expect("save the session");
            let saved = temp_files(&dir);
            // Room for the first bytes of the unsaved text only.
            typed("even ");
            assert!(save(Some(8)).is_err(), "{case:?}: not cut short");
            let after_text_cut = on_disk();
            let left = temp_files(&dir);
            let _ = std::fs::remove_dir_all(&dir);

            let kept = |text: &str| Ok(vec![text.to_string()]);
            assert_eq!(
                [after_session_cut, after_text_cut],
                [kept("edited\n"), kept("more edited\n")],
                "{case:?}: session.json cut, the unsaved text cut"
            );
            assert_eq!(saved.len(), 1, "{case:?}: temp files");
            assert_eq!(left, saved, "{case:?}: a file left over");
        }
    }

    /// The clean lines 1-100 of `bom.txt`, which has four, in a session of
    /// the instance `owner`, with the whole file before them.
    fn long_range_session(tag: &str, owner: &str) -> (PathBuf, SessionData) {
        let case = WholeAndTail {
            edited_tail: true,
            edits: None,
            tail_first: false,
        };
        let (dir, mut data) = whole_file_and_tail_session(tag, case);
        let range = &mut data.documents[1];
        range.temp_file = None;
        range.was_dirty = false;
        range.display_name = "bom.txt (lines 1-100)".to_string();
        range.part.as_mut().expect("a part").kind = PartKind::Lines {
            first: 1,
            last: 100,
        };
        data.instance_id = Some(owner.to_string());
        let json = serde_json::to_string(&data).expect("the session as JSON");
        std::fs::write(dir.join("session.json"), json).expect("write the session");
        (dir, data)
    }

    /// T0216, red first: lines 1-100 of a file that has four come back as
    /// lines 1-4 (T0215), another identity than their entry's. The tab still
    /// replaces the entry, over any number of starts, and
    /// closed it stays closed.
    pub fn session_identity_a_renamed_part_replaces_its_entry() {
        let (dir, mut data) = long_range_session("t0216-renamed", "999999999-1");
        let mut seen = Vec::new();
        for restart in 1..=4 {
            let me = format!("99999999{restart}-1");
            let (mut tabs, result) = restore_with_result(&data, &dir);
            seen.push(tabs.count());
            let mut controller = SessionController::default();
            controller.took(&result);
            data = save_as_instance(&tabs, &dir, &me, &mut controller);
            if restart == 3 {
                close(&mut tabs, "bom.txt (lines 1-4)");
                data = save_as_instance(&tabs, &dir, &me, &mut controller);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            seen,
            [2, 2, 2, 1],
            "tabs at each start, closed after the third"
        );
    }

    /// T0216, red first: the same lines 1-100 with unsaved edits that cannot
    /// be read back. Their entry stays as it is, next to the clean one of
    /// the tab on lines 1-4, and one tab stands for both at every start:
    /// with or without the whole file open, and when a tab still named
    /// lines 1-100, for its own unsaved edits, is there instead.
    pub fn session_identity_an_unread_long_range_opens_once() {
        for (whole, edited) in [(true, false), (false, false), (true, true), (false, true)] {
            let (dir, mut data) = long_range_session("t0216-unread-range", "999999999-1");
            let range = &mut data.documents[1];
            range.temp_file = Some("unread.tmp".to_string());
            range.was_dirty = true;
            std::fs::write(dir.join("unread.tmp"), b"x\xFF\n").expect("write the edits");
            if edited {
                let mut readable: DocumentSession =
                    serde_json::from_value(serde_json::to_value(&*range).expect("JSON"))
                        .expect("the entry");
                readable.temp_file = Some("edits.tmp".to_string());
                std::fs::write(dir.join("edits.tmp"), "edited\n").expect("write the edits");
                data.documents.insert(1, readable);
            }
            if !whole {
                data.documents.remove(0);
            }
            let json = serde_json::to_string(&data).expect("the session as JSON");
            std::fs::write(dir.join("session.json"), json).expect("write the session");

            let name = if edited {
                "bom.txt (lines 1-100)"
            } else {
                "bom.txt (lines 1-4)"
            };
            let mut want = vec![(name, 1)];
            if whole {
                want.insert(0, ("bom.txt", 0));
            }
            for restart in 1..=3 {
                let (tabs, result) = restore_with_result(&data, &dir);
                assert_eq!(
                    tabs_and_unread(&tabs),
                    want,
                    "whole file {whole}, edited {edited}, restart {restart}"
                );
                let mut controller = SessionController::default();
                controller.took(&result);
                let me = format!("99999999{restart}-1");
                data = save_as_instance(&tabs, &dir, &me, &mut controller);
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// T0216: an entry of an instance that still runs (pid 1) is not taken
    /// over: closing our copy of its lines leaves its own in the session.
    #[cfg(unix)]
    pub fn session_identity_a_running_instances_part_is_not_taken() {
        let (dir, data) = long_range_session("t0216-running", "1");
        let (mut tabs, result) = restore_with_result(&data, &dir);
        let mut controller = SessionController::default();
        controller.took(&result);
        let me = "999999991-1";
        let open = save_as_instance(&tabs, &dir, me, &mut controller);
        close(&mut tabs, "bom.txt (lines 1-4)");
        let closed = save_as_instance(&tabs, &dir, me, &mut controller);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            entry_names(&open),
            ["bom.txt", "bom.txt (lines 1-4)", "bom.txt (lines 1-100)"]
        );
        assert_eq!(entry_names(&closed), ["bom.txt", "bom.txt (lines 1-100)"]);
    }

    /// T0216: with session restore on "Saved Files", unsaved edits in the
    /// session are not restored, so their entry stays, also when a clean
    /// entry of the same file and the same instance is taken over.
    pub fn session_identity_edits_not_restored_are_not_taken() {
        let edits = b"xthree\nfour\n";
        for with_clean_entry in [false, true] {
            let case = WholeAndTail {
                edited_tail: true,
                edits: Some(edits),
                tail_first: true,
            };
            let (dir, mut data) = whole_file_and_tail_session("t0216-saved-files", case);
            if with_clean_entry {
                let mut clean: DocumentSession =
                    serde_json::from_value(serde_json::to_value(&data.documents[0]).expect("JSON"))
                        .expect("the entry");
                clean.temp_file = None;
                data.documents.insert(0, clean);
            }
            let mode = SessionRestore::SavedFiles;
            for restart in 1..=3 {
                let json = serde_json::to_string(&data).expect("the session as JSON");
                std::fs::write(dir.join("session.json"), json).expect("write the session");
                let (sender, _receiver) = fltk::app::channel::<Message>();
                let mut tabs = TabManager::new(sender);
                tabs.add_untitled();
                let settings = Rc::new(RefCell::new(AppSettings::default()));
                let result =
                    SessionController::restore_data(&mut tabs, &settings, mode, &data, |name| {
                        session::read_temp_file_in(&dir, name, u64::MAX)
                    });
                let mut controller = SessionController::default();
                controller.took(&result);
                session::save_session_in(
                    &tabs,
                    mode,
                    None,
                    &dir,
                    &format!("99999999{restart}-1"),
                    &mut controller.ownership,
                )
                .expect("save the session");
                let when = format!("clean entry {with_clean_entry}, restart {restart}");
                assert_eq!(
                    tabs.count(),
                    2,
                    "{when}: the tail and the whole file, once each"
                );
                let left = std::fs::read(dir.join("edits.tmp")).ok();
                assert_eq!(
                    left.as_deref(),
                    Some(&edits[..]),
                    "{when}: the edits were deleted"
                );
                let json = std::fs::read(dir.join("session.json")).expect("the session file");
                data = serde_json::from_slice(&json).expect("the session");
                let kept = data.documents.iter().filter(|d| d.temp_file.is_some());
                assert_eq!(kept.count(), 1, "{when}: the entry of the edits");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// T0216, red first: when unsaved edits cannot be read back (T0213), the
    /// tab of the whole file does not stand for its tail, nor the tail for
    /// the whole file: both open, over any number of restarts, and the edits
    /// are with the tab they were made in.
    pub fn session_identity_an_unread_part_opens_next_to_the_whole_file() {
        for case in WholeAndTail::all(Some(b"x\xFFthree\n")) {
            let (dir, mut data) = whole_file_and_tail_session("t0216-unread", case);
            let (edited, other) = case.names();
            let mut want = [(edited, 1), (other, 0)];
            want.sort();
            for restart in 1..=3 {
                let (tabs, result) = restore_with_result(&data, &dir);
                assert_eq!(tabs_and_unread(&tabs), want, "{case:?}, restart {restart}");
                let mut controller = SessionController::default();
                controller.took(&result);
                let me = format!("99999999{restart}-1");
                data = save_as_instance(&tabs, &dir, &me, &mut controller);
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// T0216, red first: the same when the temp file is gone (T0213): both
    /// tabs open, and the save drops the entry of the edits only.
    pub fn session_identity_a_part_whose_edits_are_gone_keeps_its_tab() {
        for case in WholeAndTail::all(None) {
            let (dir, mut data) = whole_file_and_tail_session("t0216-gone", case);
            for restart in 1..=3 {
                let (tabs, result) = restore_with_result(&data, &dir);
                assert_eq!(
                    tabs_and_unread(&tabs),
                    [("bom.txt", 0), ("bom.txt (tail)", 0)],
                    "{case:?}, restart {restart}"
                );
                assert_eq!(result.notice, None, "{case:?}");
                let mut controller = SessionController::default();
                controller.took(&result);
                let me = format!("99999999{restart}-1");
                data = save_as_instance(&tabs, &dir, &me, &mut controller);
                assert_eq!(data.documents.len(), 2, "{case:?}, restart {restart}");
                assert!(
                    data.documents.iter().all(|d| d.temp_file.is_none()),
                    "{case:?}, restart {restart}: the entry of the edits is still there"
                );
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// T0216, red first: closing the whole file does not ask about its
    /// tail's unreadable edits, nor the reverse. Closing the tab they were
    /// made in does, and discarding them leaves the other tab in the session.
    pub fn session_identity_discarding_a_parts_edits_keeps_the_whole_file() {
        for case in WholeAndTail::all(Some(b"x\xFFthree\n")) {
            let (dir, data) = whole_file_and_tail_session("t0216-discard", case);
            let (edited, other) = case.names();
            let (mut tabs, result) = restore_with_result(&data, &dir);
            let mut controller = SessionController::default();
            controller.took(&result);
            let me = "999999998-1";
            save_as_instance(&tabs, &dir, me, &mut controller);
            let tab = |tabs: &TabManager, name: &str| {
                tabs.documents()
                    .iter()
                    .find(|d| d.display_name == name)
                    .map(|d| (d.id, d.unread_edits.clone()))
                    .unwrap_or_else(|| panic!("{case:?}: no tab {name}"))
            };
            let (_, none) = tab(&tabs, other);
            let error = controller.close_unread_in(&dir, &none, |question| {
                panic!("{case:?}: closing {other} asked: {question}")
            });
            assert_eq!(error, None, "{case:?}");

            let (id, edits) = tab(&tabs, edited);
            let mut asked = 0;
            controller.close_unread_in(&dir, &edits, |_| {
                asked += 1;
                true
            });
            tabs.remove(id);
            let after = save_as_instance(&tabs, &dir, me, &mut controller);
            let left = dir.join("edits.tmp").exists();
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!((asked, left), (1, false), "{case:?}: asked, edits left");
            assert_eq!(entry_names(&after), [other], "{case:?}");
        }
    }

    /// T0213, second review of #469 (B4), red first: with only the empty
    /// tab of unreadable edits left, the save still drops the files closed
    /// meanwhile, and keeps those edits. So does the save after Discard
    /// Edits on a file, next to that tab or to an ordinary empty one. An
    /// ordinary empty tab alone leaves the session as it is.
    pub fn closed_files_leave_the_session_when_an_empty_tab_is_left() {
        #[derive(Clone, Copy, Debug, PartialEq)]
        enum Case {
            Draft,
            Discarded,
            DiscardedNextToOrdinary,
            Ordinary,
        }
        for case in [
            Case::Draft,
            Case::Discarded,
            Case::DiscardedNextToOrdinary,
            Case::Ordinary,
        ] {
            let (dir, mut data, temp) = session_with_edits("t0213-trivial");
            let stands = matches!(case, Case::Draft | Case::Discarded);
            let unreadable = "00000000000e0214.tmp";
            if stands {
                std::fs::write(dir.join(unreadable), b"\xFF").expect("the unreadable edits");
                let mut json = serde_json::to_value(&data.documents[0]).expect("an entry");
                json["file_path"] = serde_json::Value::Null;
                json["display_name"] = "Untitled".into();
                json["temp_file"] = unreadable.into();
                data.documents
                    .push(serde_json::from_value(json).expect("the entry"));
                let json = serde_json::to_string(&data).expect("the session as JSON");
                std::fs::write(dir.join("session.json"), json).expect("the session");
            }
            let discard = matches!(case, Case::Discarded | Case::DiscardedNextToOrdinary);
            if discard {
                std::fs::write(&temp, b"\xFF").expect("break the temp file");
            }
            let mut controller = SessionController::default();
            let (mut tabs, result) = restore_with_result(&data, &dir);
            if case == Case::Ordinary {
                // A second FerrisPad with nothing open: not its session.
                tabs.clear();
            } else {
                controller.took(&result);
                save_as_instance(&tabs, &dir, "999999991-1", &mut controller);
            }
            for (id, edits) in tabs
                .documents()
                .iter()
                .filter(|d| d.file_path.is_some())
                .map(|d| (d.id, d.unread_edits.clone()))
                .collect::<Vec<_>>()
            {
                controller.close_unread_in(&dir, &edits, |_| true);
                tabs.remove(id);
            }
            if !stands {
                tabs.add_untitled();
            }
            assert_eq!(tabs.count(), 1, "{case:?}");
            let left: Vec<_> = save_as_instance(&tabs, &dir, "999999991-1", &mut controller)
                .documents
                .into_iter()
                .map(|d| d.display_name)
                .collect();
            let kept = dir.join(unreadable).exists();
            let _ = std::fs::remove_dir_all(&dir);
            let expected: &[&str] = match case {
                Case::Draft | Case::Discarded => &["Untitled"],
                Case::DiscardedNextToOrdinary => &[],
                Case::Ordinary => &["bom.txt", "other.txt"],
            };
            assert_eq!(left, expected, "{case:?}: the entries left");
            assert_eq!(kept, stands, "{case:?}: the unreadable edits");
        }
    }

    /// T0213, second review of #469 (N6): one tab stands for a file and its
    /// unreadable edits also when the file is already open, and carries the
    /// edits. Repaired meanwhile, they are not asked about, nor deleted.
    /// Discarded, but written again by another FerrisPad, their entry stays.
    pub fn unread_edits_are_discarded_only_while_they_are_unreadable() {
        let (dir, data, temp) = session_with_edits("t0213-unread-guards");
        let name = data.documents[0].temp_file.clone().expect("a temp file");
        std::fs::write(&temp, b"\xFF").expect("break the temp file");
        let (tabs, result) = restore_with_result(&data, &dir);
        let mut controller = SessionController::default();
        controller.took(&result);
        // The file's clean entry, ours, now comes before the unread one.
        let data = save_as_instance(&tabs, &dir, "999999991-1", &mut controller);

        let (mut tabs, result) = restore_with_result(&data, &dir);
        let mut controller = SessionController::default();
        controller.took(&result);
        assert_eq!(tab_names(&tabs), ["bom.txt", "other.txt"]);
        let doc = &tabs.documents()[0];
        let (id, edits) = (doc.id, doc.unread_edits.clone());
        let temp_files: Vec<_> = edits.iter().map(|e| e.temp_file.as_str()).collect();
        assert_eq!(temp_files, [name.as_str()], "the open tab has no edits");

        std::fs::write(&temp, "repaired").expect("repair the temp file");
        let asked = std::cell::Cell::new(false);
        controller.close_unread_in(&dir, &edits, |_| {
            asked.set(true);
            true
        });
        assert!(!asked.get(), "asked about edits that can be read");
        assert!(temp.exists(), "readable edits were deleted");

        std::fs::write(&temp, b"\xFF").expect("break the temp file again");
        controller.close_unread_in(&dir, &edits, |_| true);
        assert!(!temp.exists());
        std::fs::write(&temp, "another FerrisPad's").expect("write it again");
        tabs.remove(id);
        let data = save_as_instance(&tabs, &dir, "999999992-1", &mut controller);
        let kept = data
            .documents
            .iter()
            .any(|d| d.temp_file.as_ref() == Some(&name));
        let exists = temp.exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(kept && exists, "edits written again were dropped");
    }

    /// T0206, red first: a file with a BOM, closed with unsaved edits (or
    /// after an auto-save, then a crash): the next start restores the
    /// edits, and the save writes the BOM once, at the start. Edits made
    /// after the last auto-save are lost in a crash, as before; the BOM is
    /// still right. With session restore off, no copy is written (a guard).
    pub fn a_restored_bom_file_saves_its_bom_once() {
        use crate::app::controllers::file::main_thread_checks::{BOM_REST, with_bom, with_x};
        let (dir, file) = bom_fixture("bom-restore", &with_bom(BOM_REST));
        let open = open_for_session(&file);
        type_at(&open, 0, "x");
        let data = write_session(&open, &dir);
        type_at(&open, 0, "lost ");

        let mut tabs = restore_full(&data, &dir);
        let text = active_text(&tabs);
        let dirty = tabs.active_doc().expect("the restored document").is_dirty();
        let on_disk = save_active(&mut tabs, &file);

        let (off, _) = crate::app::services::session::session_documents(
            &open,
            SessionRestore::Off,
            &dir,
            "t0206-off",
        )
        .expect("build the session entries");
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(
            text.as_bytes(),
            with_x(BOM_REST),
            "restore: the BOM is in the buffer, or the edits are not restored"
        );
        assert!(dirty, "restore: the unsaved edits show as saved");
        assert_bytes(
            &on_disk,
            &with_bom(&with_x(BOM_REST)),
            "restore: the BOM is not saved once, at the start",
        );
        assert!(off.is_empty(), "session restore off: something was saved");
    }

    /// T0206, red first: a crash in the first 30 s, before any auto-save of
    /// the edits: the session holds no copy, so the file itself is
    /// restored, and its BOM comes from the file.
    pub fn a_bom_file_restored_without_a_copy_takes_the_bom_from_the_file() {
        use crate::app::controllers::file::main_thread_checks::{BOM_REST, with_bom, with_x};
        let (dir, file) = bom_fixture("bom-no-copy", &with_bom(BOM_REST));
        let data = write_session(&open_for_session(&file), &dir);
        let copied = data.documents[0].temp_file.is_some();

        let mut tabs = restore_full(&data, &dir);
        let text = active_text(&tabs);
        type_at(&tabs, 0, "x");
        let on_disk = save_active(&mut tabs, &file);
        let _ = std::fs::remove_dir_all(&dir);

        assert!(!copied, "a clean file got a copy");
        assert_eq!(
            text.as_bytes(),
            BOM_REST,
            "restore: the BOM is in the buffer"
        );
        assert_bytes(
            &on_disk,
            &with_bom(&with_x(BOM_REST)),
            "restore from the file: the BOM is not saved at the start",
        );
    }

    /// T0206, red first: a copy of unsaved edits written by the previous
    /// version holds the BOM as a U+FEFF at the start of its text. It comes
    /// back as a BOM, saved once. A copy where the user had typed before
    /// that U+FEFF (the bug this ticket fixes) keeps it as text, where it
    /// was: nothing is guessed.
    pub fn an_old_bom_temp_copy_restores_as_a_bom() {
        use crate::app::controllers::file::main_thread_checks::{BOM_REST, with_bom};
        for (what, copy, shown, saved) in [
            (
                "a copy with a leading U+FEFF",
                "\u{FEFF}Port: 64839 edited\r\n",
                "Port: 64839 edited\r\n",
                with_bom(b"Port: 64839 edited\r\n"),
            ),
            (
                "a copy typed before the U+FEFF",
                "x\u{FEFF}Port: 64839\r\n",
                "x\u{FEFF}Port: 64839\r\n",
                "x\u{FEFF}Port: 64839\r\n".as_bytes().to_vec(),
            ),
        ] {
            let (dir, file) = bom_fixture("bom-old-copy", &with_bom(BOM_REST));
            std::fs::write(dir.join("old.tmp"), copy).expect("the old copy");
            let mut entry = file_session(&file);
            entry.temp_file = Some("old.tmp".into());
            entry.was_dirty = true;
            let data = SessionData {
                version: 1,
                active_index: 0,
                documents: vec![entry],
                last_open_directory: None,
                groups: vec![],
                instance_id: None,
            };
            let mut tabs = restore_full(&data, &dir);
            let text = active_text(&tabs);
            let on_disk = save_active(&mut tabs, &file);
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(text, shown, "{what}: the buffer");
            assert_bytes(&on_disk, &saved, &format!("{what}: the saved bytes"));
        }
    }

    /// T0206, red first: the BOM travels with the copy of unsaved edits,
    /// not with the file as it is at the next start. Another program may
    /// add or remove the file's BOM between two sessions: the restored
    /// edits are saved with the BOM of the text they were copied from,
    /// also when the copy's text equals the file's new text.
    pub fn the_bom_travels_with_the_copy_when_the_file_changed() {
        use crate::app::controllers::file::main_thread_checks::{BOM_REST, with_bom};
        let edited = b"Port: 64839\r\nsecond line\r\nx";
        // The last case is ferrispad-a0's C7: a copy equal to the file, in
        // text and format, leaves the restored document clean.
        for (what, before, after, unchanged_text, saved, dirty) in [
            (
                "BOM removed between sessions",
                with_bom(BOM_REST),
                edited.to_vec(),
                false,
                with_bom(edited),
                true,
            ),
            (
                "BOM added between sessions",
                BOM_REST.to_vec(),
                with_bom(edited),
                false,
                edited.to_vec(),
                true,
            ),
            (
                "BOM removed, the copy's text equal to the file's",
                with_bom(BOM_REST),
                BOM_REST.to_vec(),
                true,
                with_bom(BOM_REST),
                true,
            ),
            (
                "nothing changed: the copy equal to the file",
                with_bom(BOM_REST),
                with_bom(BOM_REST),
                true,
                with_bom(BOM_REST),
                false,
            ),
        ] {
            let (dir, file) = bom_fixture("bom-moved", &before);
            let open = open_for_session(&file);
            let end = open.active_doc().expect("the document").buffer.length();
            type_at(&open, end, "x");
            if unchanged_text {
                // Unsaved, but the same text again: typed, then deleted.
                open.active_doc()
                    .expect("the document")
                    .buffer
                    .clone()
                    .remove(end, end + 1);
            }
            let data = write_session(&open, &dir);
            std::fs::write(&file, &after).expect("the other program's change");

            let mut tabs = restore_full(&data, &dir);
            let text = active_text(&tabs);
            let restored_dirty = tabs.active_doc().expect("the document").is_dirty();
            // The file changed since the edits, so the save asks (T0236).
            crate::app::controllers::file::FileController::default().save_with(
                &mut tabs,
                &crate::app::plugins::PluginManager::new(false),
                (0, 0, 0),
                |_, _| true,
                crate::app::controllers::file::main_thread_checks::never_picked,
            );
            let on_disk = std::fs::read(&file).expect("the file is still there");
            let _ = std::fs::remove_dir_all(&dir);
            assert!(
                !text.starts_with('\u{FEFF}'),
                "{what}: the BOM is in the buffer"
            );
            assert_eq!(
                restored_dirty, dirty,
                "{what}: the restored document's unsaved-changes mark"
            );
            assert_bytes(&on_disk, &saved, &format!("{what}: the saved bytes"));
        }
    }

    /// T0236, red first: unsaved edits remember the file they were made on.
    /// Restored after another program changed it, their save asks; restored
    /// on the file as it was, touched or not, it asks nothing.
    pub fn restored_edits_ask_before_they_replace_a_change() {
        let mut wrong = Vec::new();
        for (what, theirs, questions) in [
            ("changed while closed", Some("other\n"), 1),
            ("written again, the same", Some("old\n"), 0),
            ("untouched", None, 0),
        ] {
            let (dir, file) = bom_fixture("t0236-restore", b"old\n");
            let open = open_for_session(&file);
            type_at(&open, 0, "x");
            let data = write_session(&open, &dir);
            // As it is read from session.json.
            let json = serde_json::to_string(&data).expect("the session");
            let data: SessionData = serde_json::from_str(&json).expect("the session");
            if let Some(theirs) = theirs {
                std::fs::write(&file, theirs).expect("the other program");
            }
            let mut tabs = restore_full(&data, &dir);
            let asked = std::cell::Cell::new(0);
            crate::app::controllers::file::FileController::default().save_with(
                &mut tabs,
                &crate::app::plugins::PluginManager::new(false),
                (0, 0, 0),
                |_, _| {
                    asked.set(asked.get() + 1);
                    false
                },
                crate::app::controllers::file::main_thread_checks::never_picked,
            );
            let on_disk = std::fs::read_to_string(&file).expect("the file");
            let _ = std::fs::remove_dir_all(&dir);
            let expected = if questions == 0 { "xold\n" } else { "other\n" };
            if (asked.get(), on_disk.as_str()) != (questions, expected) {
                wrong.push((what, asked.get(), on_disk));
            }
        }
        assert_eq!(wrong, [], "(case, questions asked, the file after Cancel)");
    }

    /// T0236: a whole file and a part of it, restored: the focus check
    /// reports a change of the file for both, so both know their file.
    pub fn restored_tabs_notice_a_change() {
        for case in WholeAndTail::all(Some(b"edited\n")) {
            let (dir, data) = whole_file_and_tail_session("t0236-notice", case);
            let (mut tabs, _) = restore_with_result(&data, &dir);
            let file = data.documents[0].file_path.clone().expect("a file");
            std::fs::write(&file, "another text, of another length\n").expect("the other program");
            let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
            let touched = std::fs::OpenOptions::new().write(true).open(&file);
            touched
                .and_then(|f| f.set_modified(time))
                .expect("another time");
            let reported =
                crate::app::controllers::file::FileController::check_external_modifications(
                    &mut tabs,
                );
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(reported.len(), 2, "{case:?}: tabs reported");
        }
    }

    /// T0210, red first: a streamed file with a byte that is not UTF-8,
    /// closed with unsaved edits. The session writes its copy, never the
    /// file; the next start restores the edits with the file's mark, so a
    /// save still asks before writing U+FFFD over the byte. An edit undone
    /// before the quit (a copy whose text is the file's) comes back with
    /// the mark and without unsaved changes: the copy takes the file's mark
    /// before the restore compares them (ferrispad-a0's review).
    pub fn a_streamed_file_not_utf8_comes_back_with_its_mark() {
        use crate::ui::dialogs::large_file::{StreamLoadResult, load_to_buffer_with_progress};
        let bytes: &[u8] = b"caf\xE9\nplain\n";
        for (what, undone, text, dirty) in [
            ("an edit", false, "xcaf\u{FFFD}\nplain\n", true),
            ("an edit undone", true, "caf\u{FFFD}\nplain\n", false),
        ] {
            let (dir, file) = bom_fixture("not-utf8-restore", bytes);
            let loaded =
                load_to_buffer_with_progress(&file, bytes.len() as u64, u64::MAX, (0, 0, 0));
            let StreamLoadResult::Success { buffer, format } = loaded else {
                panic!("{what}: the streaming load failed");
            };
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut open = TabManager::new(sender);
            open.add_from_buffer(file.to_string_lossy().into_owned(), buffer, true, format);
            type_at(&open, 0, "x");
            if undone {
                open.active_doc()
                    .expect("the document")
                    .buffer
                    .clone()
                    .remove(0, 1);
            }
            let data = write_session(&open, &dir);
            let after_session = std::fs::read(&file).expect("the file");

            // The next start: every file over 0 MB is large, as this one was.
            let (sender, _receiver) = fltk::app::channel::<Message>();
            let mut tabs = TabManager::new(sender);
            tabs.add_untitled();
            let settings = Rc::new(RefCell::new(AppSettings {
                large_file_warning_mb: 0,
                ..AppSettings::default()
            }));
            SessionController::restore_data(
                &mut tabs,
                &settings,
                SessionRestore::Full,
                &data,
                |name| std::fs::read_to_string(dir.join(name)).map(Some),
            );
            let restored = tabs.active_doc().map(|doc| {
                (
                    doc.file_path.clone(),
                    doc.disk_format().invalid_bytes,
                    doc.is_dirty(),
                )
            });
            let restored_text = tabs.active_doc().map(|_| active_text(&tabs));
            let asked = std::cell::Cell::new(0);
            crate::app::controllers::file::FileController::default().save_with(
                &mut tabs,
                &crate::app::plugins::PluginManager::new(false),
                (0, 0, 0),
                |_, _| {
                    asked.set(asked.get() + 1);
                    false
                },
                crate::app::controllers::file::main_thread_checks::never_picked,
            );
            let after_save = std::fs::read(&file).expect("the file");
            let _ = std::fs::remove_dir_all(&dir);

            assert_eq!(after_session, bytes, "{what}: the session wrote the file");
            assert_eq!(
                restored,
                Some((Some(file.to_string_lossy().into_owned()), true, dirty)),
                "{what}: restore: (the document's file, its mark, unsaved changes)"
            );
            assert_eq!(
                restored_text.as_deref(),
                Some(text),
                "{what}: restore: the text"
            );
            assert_eq!(asked.get(), 1, "{what}: restore: the save did not ask");
            assert_eq!(
                after_save, bytes,
                "{what}: restore: the cancelled save wrote"
            );
        }
    }

    /// T0206: a file with a BOM whose NUL bytes have no safe placeholder.
    /// Its session copy cannot hold the NUL bytes, but it keeps the BOM in
    /// front; the restored document still knows both its BOM and that it
    /// is never saved.
    pub fn an_unsafe_bom_file_keeps_its_bom_across_a_restart() {
        use crate::app::controllers::file::main_thread_checks::{BOM, with_bom};
        use crate::app::services::text_ops::NulBytes;
        let bytes = with_bom("a\0b\u{FFFD}c\u{A4}d\n".as_bytes());
        let (dir, file) = bom_fixture("bom-unsafe", &bytes);
        let open = open_for_session(&file);
        type_at(&open, 0, "x");
        let data = write_session(&open, &dir);
        let temp = data.documents[0]
            .temp_file
            .clone()
            .expect("a copy of the edits");
        let copy = std::fs::read(dir.join(&temp)).expect("the session's copy");

        let mut tabs = restore_full(&data, &dir);
        let format = tabs
            .active_doc()
            .expect("the restored document")
            .disk_format();
        let on_disk = save_active(&mut tabs, &file);
        let _ = std::fs::remove_dir_all(&dir);

        assert!(copy.starts_with(BOM), "the session's copy lost the BOM");
        assert!(format.bom, "restore: the document lost its BOM");
        assert!(
            matches!(format.nul, NulBytes::Unsafe(_)),
            "restore: the document can be saved"
        );
        assert_eq!(on_disk, bytes, "restore: Save changed the file");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The single-instance listener's copy of the session name follows a
    /// switch (T0134).
    #[test]
    fn single_instance_shared_name_follows_the_session() {
        let mut controller = SessionController::with_session_name("work".to_string());
        let shared = controller.shared_name();
        assert_eq!(shared.lock().unwrap().as_str(), "work");
        controller.set_session_name("other".to_string());
        assert_eq!(shared.lock().unwrap().as_str(), "other");
        assert!(Arc::ptr_eq(&shared, &controller.shared_name()));
    }

    /// T0213: the toast shows one line, so edits in untitled tabs and edits
    /// that could not be read share it, counted apart.
    #[test]
    fn a_restore_notice_is_one_line_that_counts_both_kinds() {
        let one = || vec!["The unsaved edits of a.txt are in Untitled: why".to_string()];
        assert_eq!(restore_notice(vec![], &[]), None);
        assert_eq!(restore_notice(one(), &[]), one().pop());
        assert_eq!(
            restore_notice(vec![], &["a.txt", "b.txt"]).as_deref(),
            Some(
                "The unsaved edits of 2 tabs could not be read back: they are kept in the session folder"
            )
        );
        assert_eq!(
            restore_notice(one(), &["b.txt", "c.txt"]).as_deref(),
            Some(
                "Unsaved edits: 1 tab came back as Untitled, 2 tabs could not be read back (kept in the session folder)"
            )
        );
    }

    /// T0211: an entry from before T0211 held a part when its tab had a
    /// part's name for its own file; any other name is a whole file's.
    #[test]
    fn an_old_entry_held_a_part_when_its_tab_had_a_parts_name() {
        let path = "/logs/app.log";
        for (name, part) in [
            ("app.log (tail)", true),
            ("app.log (lines 3-4)", true),
            ("app.log (lines 1-100000)", true),
            ("app.log", false),
            ("other.log (tail)", false),
            ("app.log (tail) 2", false),
            ("app.log (lines 3-4", false),
            ("app.log (copy)", false),
            ("Untitled", false),
        ] {
            assert_eq!(was_a_part(name, path), part, "{name}");
        }
    }
}
