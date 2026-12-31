use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use crate::app::controllers::tabs::TabManager;
use crate::app::domain::document::PartialFileInfo;
use crate::app::domain::reading_order::ReadingOrder;
use crate::app::infrastructure::atomic_file::{Flush, write_atomic};
use crate::app::infrastructure::buffer::buffer_text_no_leak;
use crate::app::infrastructure::error::AppError;
use crate::app::services::disk_state::{self, DiskState};
use crate::app::services::encoding::TextEncoding;
use crate::app::services::file_size::{FilePart, PartKind, max_editable_bytes, read_whole};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SessionRestore {
    #[default]
    Off,
    SavedFiles,
    Full,
}

const CURRENT_SESSION_VERSION: u32 = 1;

fn default_version() -> u32 {
    CURRENT_SESSION_VERSION
}

#[derive(Serialize, Deserialize)]
pub struct SessionData {
    #[serde(default = "default_version")]
    pub version: u32,
    pub active_index: usize,
    pub documents: Vec<DocumentSession>,
    #[serde(default)]
    pub last_open_directory: Option<String>,
    #[serde(default)]
    pub groups: Vec<GroupSession>,
    #[serde(default)]
    pub instance_id: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct DocumentSession {
    pub file_path: Option<String>,
    pub display_name: String,
    pub cursor_position: i32,
    pub temp_file: Option<String>,
    pub was_dirty: bool,
    #[serde(default)]
    pub group_index: Option<usize>,
    /// The instance that wrote this entry as its own (T0101). Missing in
    /// files from before T0101: then the file's `instance_id` stands in.
    #[serde(default)]
    pub owner: Option<String>,
    /// The part of the file the tab held (T0211): a tail, a line range or
    /// a viewer page, the bytes it was read from and how to read it again.
    /// A restore keeps it a part, never the whole file. Missing for a whole
    /// file, and in files from before T0211.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<FilePart>,
    /// The file's encoding when it is not UTF-8 (T0221), so a restored
    /// tab reads and saves its file in it: a Windows-1252 file with
    /// unsaved edits is never written back as UTF-8. Missing for UTF-8,
    /// and in files from before T0221. A name it does not know, or a value
    /// that is not a name, reads as missing (see [`encoding_field`]).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "encoding_field"
    )]
    pub encoding: Option<TextEncoding>,
    /// The file the unsaved edits of a whole file were made on (T0236): the
    /// save after a restore asks when another program changed it since.
    /// Missing without such edits, and in files from before T0236: then the
    /// file is taken as it is at the restore.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "disk_state::lenient"
    )]
    pub disk: Option<DiskState>,
    /// The document's reading order when it is not the default (T0231).
    /// Missing for the default, and in files from before T0231; what is not
    /// a name it knows reads as the default (see [`reading_order_field`]).
    #[serde(
        default,
        skip_serializing_if = "is_default_order",
        with = "reading_order_field"
    )]
    pub reading_order: ReadingOrder,
}

fn is_default_order(order: &ReadingOrder) -> bool {
    *order == ReadingOrder::default()
}

/// The session's `reading_order` field (T0231), by its name
/// ([`ReadingOrder::id`]), read as leniently as [`encoding_field`].
mod reading_order_field {
    use super::ReadingOrder;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(
        order: &ReadingOrder,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(order.id())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<ReadingOrder, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(value
            .as_str()
            .and_then(ReadingOrder::from_id)
            .unwrap_or_default())
    }
}

/// The session's `encoding` field (T0221), by its name
/// ([`TextEncoding::id`]). The session file is not trusted: any value that
/// is not the name of a known encoding reads as no encoding, never as an
/// error that would drop the whole session.
mod encoding_field {
    use super::TextEncoding;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(
        encoding: &Option<TextEncoding>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match encoding {
            Some(encoding) => serializer.serialize_str(encoding.id()),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<TextEncoding>, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(value.as_str().and_then(TextEncoding::from_id))
    }
}

/// A session document's identity (T0099/T0101): the file path of a file,
/// with the part it holds (see [`file_identity`]), or the temp file of an
/// unsaved untitled document. Only kept in memory, never written.
pub fn session_identity(doc: &DocumentSession) -> Option<String> {
    match &doc.file_path {
        Some(path) => Some(file_identity(path, doc.part.as_ref())),
        None => doc.temp_file.clone(),
    }
}

/// The identity of the file at `path`, or of its `part` (T0216): the path
/// alone for a whole file, then for a part a NUL, which no path holds, and
/// the part's kind. Not its bytes: a tail that grew is the same tail.
pub fn file_identity(path: &str, part: Option<&FilePart>) -> String {
    match part.map(|p| p.kind) {
        None => path.to_string(),
        Some(PartKind::Tail { lines }) => format!("{path}\0tail {lines}"),
        Some(PartKind::Lines { first, last }) => format!("{path}\0lines {first}-{last}"),
    }
}

/// What names one entry of an instance: its temp file, or its identity
/// when it has none. The same file can have an entry with unsaved edits
/// next to a clean one (T0216).
pub fn entry_key(doc: &DocumentSession) -> Option<String> {
    doc.temp_file.clone().or_else(|| session_identity(doc))
}

/// The instance a session entry belongs to: its `owner`, or for entries
/// from before T0101 the instance that wrote the file.
pub fn entry_owner(doc: &DocumentSession, file: &SessionData) -> String {
    doc.owner
        .clone()
        .or_else(|| file.instance_id.clone())
        .unwrap_or_default()
}

/// This process's instance id, as written to `owner` and `instance_id`
/// (T0101): `<pid>-<nonce>`, the nonce random per run. A bare pid is not
/// enough: a new process that gets a crashed instance's pid would take that
/// instance's entries for its own and drop them.
pub fn instance_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        use std::hash::BuildHasher;
        // `RandomState` is seeded from the OS's random source; the time and
        // the pid only add to it.
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        std::process::id().hash(&mut hasher);
        std::time::SystemTime::now().hash(&mut hasher);
        format!("{}-{:016x}", std::process::id(), hasher.finish())
    })
}

/// What an instance id names, seen from this process (T0101).
#[derive(Debug, PartialEq, Eq)]
enum InstanceState {
    /// This process.
    Us,
    /// An instance that is no longer running.
    Gone,
    /// Another instance that is still running.
    Alive,
    /// Not an instance id (empty, or not `<pid>[-<nonce>]`).
    Unknown,
}

fn instance_state(id: &str) -> InstanceState {
    if id == instance_id() {
        return InstanceState::Us;
    }
    match instance_pid(id) {
        None => InstanceState::Unknown,
        // Another run with our pid: it is gone, we hold its pid now.
        Some(pid) if pid == std::process::id() => InstanceState::Gone,
        Some(pid) if process_is_alive(pid) => InstanceState::Alive,
        Some(_) => InstanceState::Gone,
    }
}

/// The process id an instance id names: its `<pid>` prefix (a bare pid in
/// files from before T0101).
fn instance_pid(id: &str) -> Option<u32> {
    id.split('-').next()?.parse().ok()
}

/// Whether a restored tab may stand for the entry of `owner` (T0101): only
/// when that instance is gone. If it still runs (or cannot be told), its
/// entry stays next to our tab's: a duplicate tab on a later restore is
/// acceptable, a lost text is not.
pub fn can_take_over(owner: &str) -> bool {
    matches!(
        instance_state(owner),
        InstanceState::Us | InstanceState::Gone
    )
}

/// Who is saving (T0101): the instance and the entries it took over.
struct Saver<'a> {
    instance_id: &'a str,
    /// See [`Ownership::adopt`].
    adopted: &'a HashSet<(String, String)>,
    /// See [`Ownership::keep_unread`].
    unread: &'a HashSet<String>,
    /// See [`Ownership::settle`].
    settled: &'a HashSet<String>,
}

/// What one instance took over from the session, so its saves can tell
/// "another instance has this open" (keep) from "this was ours to keep or
/// close" (drop) (T0101). In memory only, for the life of the process.
#[derive(Debug, Default)]
pub struct Ownership {
    /// See [`Self::adopt`].
    adopted: HashSet<(String, String)>,
    /// Temp files of unsaved edits the restore could not read (T0213).
    unread: HashSet<String>,
    /// Temp files that were gone at the restore, or whose edits the user
    /// discarded (T0213).
    settled: HashSet<String>,
}

impl Ownership {
    /// Keep `temp_file`, whose unsaved edits the restore could not read
    /// (T0213): every save writes its entry back, whoever owns it, so the
    /// clean-up does not delete it.
    pub fn keep_unread(&mut self, temp_file: String) {
        self.unread.insert(temp_file);
    }

    /// No edits are left in `temp_file` (T0213): the next save drops its
    /// entry, unless another instance has written the file again.
    pub fn settle(&mut self, temp_file: String) {
        self.unread.remove(&temp_file);
        self.settled.insert(temp_file);
    }

    /// The entry `key` ([`entry_key`]) of `owner`, an instance that is gone,
    /// came back as one of our tabs. From now on that tab stands for it,
    /// whatever its identity, with unsaved edits or without: every save
    /// drops the entry and writes the tab, if it is still open (T0216).
    pub fn adopt(&mut self, key: String, owner: String) {
        self.adopted.insert((key, owner));
    }
}

#[derive(Serialize, Deserialize)]
pub struct GroupSession {
    pub name: String,
    pub color: String,
    pub collapsed: bool,
}

/// Default session name used when no --session flag is provided.
pub const DEFAULT_SESSION_NAME: &str = "default";

/// Returns the base session directory: data_dir/ferrispad/session/
fn session_base_dir() -> PathBuf {
    let mut path = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    path.push("ferrispad");
    path.push("session");
    path
}

/// Returns the session directory for a named session: data_dir/ferrispad/session/{name}/
pub fn session_dir(name: &str) -> PathBuf {
    session_base_dir().join(name)
}

/// List all available session names (subdirectories of the session base dir).
pub fn list_sessions() -> Vec<String> {
    let base = session_base_dir();
    let mut names: Vec<String> = fs::read_dir(&base)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

/// Delete a named session (removes its directory and all temp files).
pub fn delete_session(name: &str) -> Result<(), AppError> {
    let dir = session_dir(name);
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    Ok(())
}

/// Migrate old flat session layout into the new named-session directory structure.
/// If `session_base_dir()/session.json` exists (old format), moves it and all
/// `.tmp` files into `session_base_dir()/default/`.
pub fn migrate_flat_session() {
    let base = session_base_dir();
    let old_session_file = base.join("session.json");
    if !old_session_file.exists() {
        return;
    }
    // Already migrated if default/ exists
    let default_dir = base.join(DEFAULT_SESSION_NAME);
    if default_dir.join("session.json").exists() {
        // Old file is stale leftover — remove it
        let _ = fs::remove_file(&old_session_file);
        return;
    }
    let _ = fs::create_dir_all(&default_dir);
    let _ = fs::rename(&old_session_file, default_dir.join("session.json"));
    // Move all .tmp files
    if let Ok(entries) = fs::read_dir(&base) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file()
                && path.extension().map(|e| e == "tmp").unwrap_or(false)
                && let Some(name) = path.file_name()
            {
                let _ = fs::rename(&path, default_dir.join(name));
            }
        }
    }
}

/// Sanitize a session name to safe filesystem characters [a-zA-Z0-9_-].
/// Returns None if the result would be empty.
pub fn sanitize_session_name(name: &str) -> Option<String> {
    let sanitized: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = sanitized.trim_matches('-');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Check if a session name's instance_id refers to a still-running process.
pub fn session_is_locked(name: &str) -> bool {
    let session_file = session_dir(name).join("session.json");
    let Ok(contents) = fs::read_to_string(&session_file) else {
        return false;
    };
    let Ok(data) = serde_json::from_str::<SessionData>(&contents) else {
        return false;
    };
    // Portable liveness check — the old `/proc/{pid}` probe silently never
    // engaged off Linux, so the lock did nothing on macOS/Windows (audit M7).
    data.instance_id
        .as_deref()
        .is_some_and(|id| instance_state(id) == InstanceState::Alive)
}

/// Whether a process with this PID is currently running, portably.
///
/// Replaces the Linux-only `/proc/{pid}` existence probe so session locking
/// engages on macOS and Windows too (audit M7). This is best-effort liveness,
/// not an advisory lock: a recycled PID can still read as alive, which only
/// yields a spurious "session open in another window", never data loss.
#[cfg(unix)]
fn process_is_alive(pid: u32) -> bool {
    // `kill(pid, 0)` delivers no signal — it only reports whether the process
    // exists and is signalable.
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    let Ok(pid) = i32::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 delivers nothing and touches no memory; `pid` is a plain
    // integer. On a -1 return errno is set and read immediately below.
    if unsafe { kill(pid, 0) } == 0 {
        return true;
    }
    // EPERM (1): the process exists but is owned by another user — still alive.
    // ESRCH (3), or anything else: treat as gone.
    std::io::Error::last_os_error().raw_os_error() == Some(1)
}

#[cfg(windows)]
fn process_is_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, FALSE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    const STILL_ACTIVE: u32 = 259; // STATUS_PENDING — the process has not exited

    // SAFETY: each call takes a valid pid / the handle we just opened; every
    // failure path is handled and the handle is always closed.
    unsafe {
        let handle = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid) {
            Ok(handle) => handle,
            // Only "no such process" (ERROR_INVALID_PARAMETER) means gone.
            // Anything else, e.g. access denied for another user's or an
            // elevated process, reads as alive: a caller then keeps that
            // instance's documents or forks its temp file (T0101).
            Err(e) => {
                return e.code() != windows::core::HRESULT::from_win32(ERROR_INVALID_PARAMETER.0);
            }
        };
        if handle.is_invalid() {
            return false;
        }
        let mut code: u32 = 0;
        let alive = GetExitCodeProcess(handle, &mut code).is_ok() && code == STILL_ACTIVE;
        let _ = CloseHandle(handle);
        alive
    }
}

#[cfg(not(any(unix, windows)))]
fn process_is_alive(_pid: u32) -> bool {
    // Unknown platform: fail open (report "not locked") rather than block the user.
    false
}

/// Save the current session to disk under the given session name. Only for
/// `SessionController::save_now`, which stores the cursor first (T0253).
pub(crate) fn save_session(
    tab_manager: &TabManager,
    mode: SessionRestore,
    last_open_directory: Option<&str>,
    session_name: &str,
    ownership: &mut Ownership,
) -> Result<(), AppError> {
    let dir = session_dir(session_name);
    save_session_in(
        tab_manager,
        mode,
        last_open_directory,
        &dir,
        instance_id(),
        ownership,
    )
}

/// [`save_session`] for the instance `instance_id`, in the session
/// directory `dir`: split out so the checks can name both (T0213).
pub(crate) fn save_session_in(
    tab_manager: &TabManager,
    mode: SessionRestore,
    last_open_directory: Option<&str>,
    dir: &Path,
    instance_id: &str,
    ownership: &mut Ownership,
) -> Result<(), AppError> {
    if mode == SessionRestore::Off {
        return Ok(());
    }

    let docs = tab_manager.documents();

    // Don't overwrite an existing session if this instance has nothing meaningful
    // (e.g. a single empty untitled doc from a second app instance). One
    // that restored unreadable edits, or discarded some, has: its closed
    // files must leave the session (T0213).
    let is_trivial = docs.len() == 1
        && docs[0].file_path.is_none()
        && buffer_text_no_leak(&docs[0].buffer).is_empty()
        && ownership.unread.is_empty()
        && ownership.settled.is_empty();
    if is_trivial {
        return Ok(());
    }

    fs::create_dir_all(dir)?;

    // Build group sessions (documents refer to them by index)
    let group_sessions: Vec<GroupSession> = tab_manager
        .groups()
        .iter()
        .map(|g| GroupSession {
            name: g.name.clone(),
            color: g.color.as_str().to_string(),
            collapsed: g.collapsed,
        })
        .collect();

    let (doc_sessions, active_index) = session_documents(tab_manager, mode, dir, instance_id)?;

    merge_and_persist(
        doc_sessions,
        active_index,
        last_open_directory.map(|s| s.to_string()),
        group_sessions,
        dir,
        Saver {
            instance_id,
            adopted: &ownership.adopted,
            unread: &ownership.unread,
            settled: &ownership.settled,
        },
    )
}

/// The tabs of `tab_manager` as session entries for `mode`, with the index
/// to save as `active_index`. In Full mode the unsaved text goes to temp
/// files in `dir`. Split out of [`save_session`] so it can be checked with
/// an explicit `dir` (T0128).
pub(crate) fn session_documents(
    tab_manager: &TabManager,
    mode: SessionRestore,
    dir: &Path,
    instance_id: &str,
) -> Result<(Vec<DocumentSession>, usize), AppError> {
    let docs = tab_manager.documents();
    let groups = tab_manager.groups();
    let active_tab = tab_manager
        .active_id()
        .and_then(|id| docs.iter().position(|d| d.id == id));
    let instance_id = instance_id.to_string();
    let mut doc_sessions = Vec::new();
    // The tab position of each entry in doc_sessions: some tabs are not
    // saved, so the two indices differ (T0128).
    let mut saved_tabs = Vec::new();

    for (tab, doc) in docs.iter().enumerate() {
        let saved_before = doc_sessions.len();
        let is_dirty = doc.is_dirty();
        let has_path = doc.file_path.is_some();

        // Find group index for this document
        let group_index = doc
            .group_id
            .and_then(|gid| groups.iter().position(|g| g.id == gid));
        let part = match &doc.partial_info {
            PartialFileInfo::Part(part) => Some(part.clone()),
            PartialFileInfo::Full => None,
        };
        // Recorded for a file that is not UTF-8 only (T0221).
        let encoding = Some(doc.disk_format().encoding).filter(|e| *e != TextEncoding::Utf8);

        match mode {
            SessionRestore::SavedFiles => {
                if has_path {
                    doc_sessions.push(DocumentSession {
                        file_path: doc.file_path.clone(),
                        display_name: doc.display_name.clone(),
                        cursor_position: doc.cursor_position,
                        temp_file: None,
                        was_dirty: false,
                        group_index,
                        owner: Some(instance_id.clone()),
                        part,
                        encoding,
                        disk: None,
                        reading_order: doc.reading_order,
                    });
                }
            }
            SessionRestore::Full => {
                // The text as it goes to the file, NUL bytes written back
                // and the byte order mark first (T0205, T0206), so the copy
                // restores with the same decode as the file itself.
                let content = doc.text_for_session_copy();

                // Skip empty untitled docs entirely
                if !has_path && content.is_empty() {
                    continue;
                }

                let temp_file = if is_dirty || !has_path {
                    let hash_key = doc.file_path.as_deref().unwrap_or(&doc.display_name);
                    let filename = temp_file_name(hash_key, doc.id.0, &instance_id);
                    let temp_path = dir.join(&filename);
                    // Flushed when the name is new, as at the first save after
                    // a start: the temp file the tab was restored from is
                    // deleted once session.json is written, and a power cut
                    // must find one of the two. Later saves are not: this
                    // runs on the UI thread, once for each edited tab, and a
                    // flush takes milliseconds. There a power cut can lose
                    // the newest text only (T0216).
                    let flush = Flush::if_new(&temp_path);
                    write_atomic(&temp_path, content.as_bytes(), flush)?;
                    Some(filename)
                } else {
                    None
                };

                doc_sessions.push(DocumentSession {
                    file_path: doc.file_path.clone(),
                    display_name: doc.display_name.clone(),
                    cursor_position: doc.cursor_position,
                    temp_file,
                    was_dirty: is_dirty,
                    group_index,
                    owner: Some(instance_id.clone()),
                    disk: (is_dirty && has_path && part.is_none()).then(|| doc.disk.clone()),
                    part,
                    encoding,
                    reading_order: doc.reading_order,
                });
            }
            SessionRestore::Off => {} // nothing is saved
        }
        if doc_sessions.len() > saved_before {
            saved_tabs.push(tab);
        }
    }

    Ok((doc_sessions, saved_active_index(&saved_tabs, active_tab)))
}

/// The `active_index` to save: the entry of the active tab among the saved
/// ones (`saved_tabs` holds each entry's tab position, in order). When the
/// active tab is not saved, the nearest saved tab, the earlier one on a
/// tie; with no active or no saved tab, 0.
fn saved_active_index(saved_tabs: &[usize], active_tab: Option<usize>) -> usize {
    let Some(active) = active_tab else {
        return 0;
    };
    saved_tabs
        .iter()
        .enumerate()
        .min_by_key(|&(_, &tab)| (tab.abs_diff(active), tab > active))
        .map_or(0, |(entry, _)| entry)
}

/// Merge `doc_sessions` with any session already on disk in `dir`, write the
/// result, and prune orphaned temp files. Split out of [`save_session`] so the
/// persistence logic can be exercised with an explicit `dir` and `instance_id`
/// (no global data-dir or `TabManager` dependency) in tests.
fn merge_and_persist(
    mut doc_sessions: Vec<DocumentSession>,
    active_index: usize,
    last_open_directory: Option<String>,
    group_sessions: Vec<GroupSession>,
    dir: &Path,
    saver: Saver,
) -> Result<(), AppError> {
    let Saver {
        instance_id,
        adopted,
        unread,
        settled,
    } = saver;
    let session_file = dir.join("session.json");

    // Merge with the session on disk (T0101): our current documents replace
    // every entry we own; another instance's entry stays unless we took it
    // over. No liveness check: an entry nobody closed is kept (a
    // crashed instance's unsaved text survives), and our own earlier file is
    // merged too (it may hold another running instance's documents). This
    // also keeps an instance with nothing open from clobbering a foreign
    // session (audit M6): it writes the foreign entries back.
    let mut listed = HashSet::new();
    if let Ok(existing_json) = fs::read_to_string(&session_file)
        && let Ok(existing) = serde_json::from_str::<SessionData>(&existing_json)
    {
        let our_ids: HashSet<String> = doc_sessions.iter().filter_map(session_identity).collect();
        let file_owner = existing.instance_id.clone();
        for mut doc in existing.documents {
            listed.extend(doc.temp_file.clone());
            let owner = doc
                .owner
                .clone()
                .or_else(|| file_owner.clone())
                .unwrap_or_default();
            // Our tab, or its closing, stands for an entry whose edits are
            // gone (T0213).
            if doc.temp_file.as_ref().is_some_and(|t| {
                settled.contains(t) && !(is_plain_temp_name(t) && dir.join(t).exists())
            }) {
                continue;
            }
            // Edits we could not read back are in none of our documents:
            // their entry stays, even one of ours (T0213).
            if doc.temp_file.as_ref().is_some_and(|t| unread.contains(t)) {
                doc.owner = Some(owner);
                doc_sessions.push(doc);
                continue;
            }
            if owner == instance_id {
                continue; // ours: replaced by our current documents
            }
            let Some(id) = session_identity(&doc) else {
                continue;
            };
            if entry_key(&doc).is_some_and(|key| adopted.contains(&(key, owner.clone()))) {
                continue; // one of our tabs stood for it, open or closed
            }
            let keep = match (&doc.file_path, &doc.temp_file) {
                // Unsaved text of another instance: keep it, in any mode
                // (we never drop what we did not close; a SavedFiles restore
                // skips it anyway), even for a file we also have open: its
                // edits are its own.
                (_, Some(_)) => true,
                // A clean file, or the same part of it (T0216): once in
                // the session is enough.
                (Some(_), None) => !our_ids.contains(&id),
                (None, None) => false,
            };
            if keep {
                doc.owner = Some(owner);
                doc_sessions.push(doc);
            }
        }
    }

    let session_data = SessionData {
        version: CURRENT_SESSION_VERSION,
        active_index,
        documents: doc_sessions,
        last_open_directory,
        groups: group_sessions,
        instance_id: Some(instance_id.to_string()),
    };

    let json = serde_json::to_string_pretty(&session_data)?;

    // One flush for each save: without this file no temp file is found.
    write_atomic(&session_file, json.as_bytes(), Flush::ToDisk)?;

    // Only now, with our temp files and the session written, do the ones it
    // no longer lists go, such as those our tabs were restored from: until
    // here the session on disk could still bring them back (T0216).
    cleanup_orphaned_temp_files(&session_data, &listed, dir);

    Ok(())
}

/// Remove .tmp files that are no longer referenced by any document in the
/// session: those the session on disk listed until this save (`listed`),
/// and those left by a save that never finished. Another instance may be
/// saving right now, its temp file written and its entry not yet (T0216):
/// a file nobody listed goes only when it is not recent.
fn cleanup_orphaned_temp_files(
    session: &SessionData,
    listed: &HashSet<String>,
    dir: &std::path::Path,
) {
    const RECENT: std::time::Duration = std::time::Duration::from_secs(60);
    // A time that cannot be told, or in the future, counts as recent.
    let is_recent = |entry: &fs::DirEntry| {
        let modified = entry.metadata().and_then(|m| m.modified());
        modified.map_or(true, |t| t.elapsed().map_or(true, |age| age < RECENT))
    };
    // Collect all referenced temp files
    let referenced: HashSet<&str> = session
        .documents
        .iter()
        .filter_map(|d| d.temp_file.as_deref())
        .collect();

    // Find and delete orphaned .tmp files
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(filename) = path.file_name().and_then(|n| n.to_str())
                && filename.ends_with(".tmp")
                && !referenced.contains(filename)
                && (listed.contains(filename) || !is_recent(&entry))
            {
                let _ = fs::remove_file(&path);
            }
        }
    }
}

/// Load session data from disk for the given session name.
pub fn load_session(mode: SessionRestore, session_name: &str) -> Option<SessionData> {
    if mode == SessionRestore::Off {
        return None;
    }

    let session_file = session_dir(session_name).join("session.json");
    let contents = fs::read_to_string(&session_file).ok()?;
    let session_data: SessionData = serde_json::from_str(&contents).ok()?;

    if session_data.version > CURRENT_SESSION_VERSION {
        eprintln!(
            "Warning: session file version {} is newer than supported version {}",
            session_data.version, CURRENT_SESSION_VERSION
        );
    }

    if session_data.documents.is_empty() {
        return None;
    }

    Some(session_data)
}

/// Read temp file content from the session directory: see
/// [`read_temp_file_in`]. The limit is the editor's own, not the user's
/// `max_editable_size_mb`: lowering that must not drop edits (T0213).
pub fn read_temp_file(temp_file: &str, session_name: &str) -> io::Result<Option<String>> {
    let limit = max_editable_bytes(u64::MAX);
    read_temp_file_in(&session_dir(session_name), temp_file, limit)
}

/// Delete the temp file `temp_file` of `dir`, whose edits the user
/// discarded (T0213). Only a plain name, as in [`read_temp_file_in`].
pub(crate) fn discard_temp_file_in(dir: &Path, temp_file: &str) -> io::Result<()> {
    if !is_plain_temp_name(temp_file) {
        return Ok(());
    }
    match fs::remove_file(dir.join(temp_file)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Read the temp file `temp_file` of the session directory `dir`. The name
/// comes from session.json (untrusted): only a plain `*.tmp` name is read,
/// as [`temp_file_name`] writes them; anything else is skipped with a log
/// line, and the restore goes on without it (T0099).
///
/// `Ok(None)`: there is nothing to read. `Err`: the file is there but could
/// not be read (T0213): not a regular file, longer than `max_bytes`, not
/// UTF-8, or no permission.
pub(crate) fn read_temp_file_in(
    dir: &Path,
    temp_file: &str,
    max_bytes: u64,
) -> io::Result<Option<String>> {
    if !is_plain_temp_name(temp_file) {
        eprintln!("[session] Skipping temp file {temp_file:?}: not a plain .tmp name");
        return Ok(None);
    }
    match read_whole(&dir.join(temp_file), max_bytes) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.utf8_error())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The temp file holding a document's unsaved text in the session (T0099).
/// It is the same for every save of the document, and no other document's:
/// the name hashes the instance id along with `hash_key` (its file path, or
/// the display name of an untitled document) and its per-process `doc_id`.
/// Ids start at 1 in every instance, so without the instance two
/// instances' "Untitled" #2 would share one file.
///
/// A restored document gets a name of its own too, not the one it was
/// restored from: two instances started together restore the same entry,
/// and would write over each other's text (T0216). The entry it came from
/// is dropped by [`Ownership::adopt`].
pub(crate) fn temp_file_name(hash_key: &str, doc_id: u64, instance_id: &str) -> String {
    let mut hasher = DefaultHasher::new();
    hash_key.hash(&mut hasher);
    doc_id.hash(&mut hasher);
    instance_id.hash(&mut hasher);
    format!("{:016x}.tmp", hasher.finish())
}

/// A bare `*.tmp` file name: no directory part, no `..`.
fn is_plain_temp_name(name: &str) -> bool {
    name.ends_with(".tmp")
        && !name.starts_with('.')
        && Path::new(name).file_name().and_then(|f| f.to_str()) == Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T0221: the session file is not trusted. An `encoding` that is not
    /// the name of a known encoding (a number, an object, an unknown or
    /// overlong name) reads as none, and the rest of the session still
    /// loads; a known one reads in any case; a file from before T0221 has
    /// none.
    #[test]
    fn encoding_a_malformed_session_encoding_reads_as_none() {
        let entry = |encoding: &str| {
            format!(
                r#"{{"file_path":"/a.txt","display_name":"a.txt","cursor_position":3,"temp_file":null,"was_dirty":false{encoding}}}"#
            )
        };
        let long = format!(r#","encoding":"{}""#, "x".repeat(100_000));
        let cases = [
            (String::new(), None),
            (r#","encoding":null"#.to_string(), None),
            (r#","encoding":5"#.to_string(), None),
            (r#","encoding":{"a":[1,2]}"#.to_string(), None),
            (r#","encoding":"utf-7""#.to_string(), None),
            (r#","encoding":"""#.to_string(), None),
            (long, None),
            (
                r#","encoding":"WINDOWS-1252""#.to_string(),
                Some(TextEncoding::Windows1252),
            ),
            (
                r#","encoding":"utf-16le""#.to_string(),
                Some(TextEncoding::Utf16Le),
            ),
        ];
        for (field, want) in cases {
            let json = format!(
                r#"{{"version":1,"active_index":0,"documents":[{}]}}"#,
                entry(&field)
            );
            let data: SessionData = serde_json::from_str(&json)
                .unwrap_or_else(|e| panic!("{field:.40}: the session did not load: {e}"));
            assert_eq!(data.documents.len(), 1);
            assert_eq!(data.documents[0].cursor_position, 3);
            assert_eq!(data.documents[0].encoding, want, "{field:.40}");
        }
        // UTF-8 is not written: the field is for the other encodings.
        let utf8 = DocumentSession {
            file_path: Some("/a.txt".into()),
            display_name: "a.txt".into(),
            cursor_position: 0,
            temp_file: None,
            was_dirty: false,
            group_index: None,
            owner: None,
            part: None,
            encoding: None,
            disk: None,
            reading_order: Default::default(),
        };
        let json = serde_json::to_string(&utf8).expect("JSON");
        assert!(!json.contains("encoding"), "{json}");
    }

    /// T0128: the saved index is the active tab's entry among the saved
    /// ones; an unsaved active tab gives the nearest saved one.
    #[test]
    fn saved_active_index_counts_only_saved_tabs() {
        // Tabs 0..3, tab 0 not saved: tab 1 is entry 0.
        assert_eq!(saved_active_index(&[1, 2], Some(1)), 0);
        assert_eq!(saved_active_index(&[1, 2], Some(2)), 1);
        // Every tab saved: the tab position itself.
        assert_eq!(saved_active_index(&[0, 1, 2], Some(2)), 2);
        // The active tab 1 is not saved: tabs 0 and 2 are as near; the
        // earlier one wins.
        assert_eq!(saved_active_index(&[0, 2], Some(1)), 0);
        // The active tab 3 is not saved: tab 1 is the nearest.
        assert_eq!(saved_active_index(&[0, 1], Some(3)), 1);
        // The active tab 0 is not saved: tab 2 is the nearest.
        assert_eq!(saved_active_index(&[2, 4], Some(0)), 0);
        // No active tab, or nothing saved: 0.
        assert_eq!(saved_active_index(&[0, 1], None), 0);
        assert_eq!(saved_active_index(&[], Some(1)), 0);
    }

    #[test]
    fn test_session_restore_default() {
        let mode: SessionRestore = SessionRestore::default();
        assert_eq!(mode, SessionRestore::Off);
    }

    #[test]
    fn test_session_data_serialization() {
        let data = SessionData {
            version: 1,
            active_index: 0,
            documents: vec![DocumentSession {
                file_path: Some("/tmp/test.txt".to_string()),
                display_name: "test.txt".to_string(),
                cursor_position: 42,
                temp_file: None,
                was_dirty: false,
                group_index: None,
                owner: None,
                part: None,
                encoding: None,
                disk: None,
                reading_order: Default::default(),
            }],
            last_open_directory: Some("/tmp".to_string()),
            groups: vec![],
            instance_id: None,
        };

        let json = serde_json::to_string(&data).unwrap();
        let loaded: SessionData = serde_json::from_str(&json).unwrap();

        assert_eq!(loaded.version, 1);
        assert_eq!(loaded.active_index, 0);
        assert_eq!(loaded.documents.len(), 1);
        assert_eq!(
            loaded.documents[0].file_path,
            Some("/tmp/test.txt".to_string())
        );
        assert_eq!(loaded.documents[0].cursor_position, 42);
    }

    #[test]
    fn test_session_data_missing_version_uses_default() {
        // Old format without version field
        let json = r#"{
            "active_index": 0,
            "documents": []
        }"#;

        let loaded: SessionData = serde_json::from_str(json).unwrap();
        assert_eq!(loaded.version, CURRENT_SESSION_VERSION);
    }

    #[test]
    fn test_document_session_serialization() {
        let doc = DocumentSession {
            file_path: None,
            display_name: "Untitled".to_string(),
            cursor_position: 0,
            temp_file: Some("abc123.tmp".to_string()),
            was_dirty: true,
            group_index: Some(0),
            owner: None,
            part: None,
            encoding: None,
            disk: None,
            reading_order: Default::default(),
        };

        let json = serde_json::to_string(&doc).unwrap();
        let loaded: DocumentSession = serde_json::from_str(&json).unwrap();

        assert!(loaded.file_path.is_none());
        assert_eq!(loaded.display_name, "Untitled");
        assert_eq!(loaded.temp_file, Some("abc123.tmp".to_string()));
        assert!(loaded.was_dirty);
        assert_eq!(loaded.group_index, Some(0));
    }

    #[test]
    fn test_group_session_serialization() {
        let group = GroupSession {
            name: "Test Group".to_string(),
            color: "coral".to_string(),
            collapsed: true,
        };

        let json = serde_json::to_string(&group).unwrap();
        let loaded: GroupSession = serde_json::from_str(&json).unwrap();

        assert_eq!(loaded.name, "Test Group");
        assert_eq!(loaded.color, "coral");
        assert!(loaded.collapsed);
    }

    #[test]
    fn test_load_session_off_returns_none() {
        let result = load_session(SessionRestore::Off, DEFAULT_SESSION_NAME);
        assert!(result.is_none());
    }

    #[test]
    fn test_session_dir_returns_path() {
        let dir = session_dir("default");
        assert!(
            dir.ends_with("ferrispad/session/default")
                || dir.ends_with("ferrispad\\session\\default")
        );
    }

    #[test]
    fn test_sanitize_session_name() {
        assert_eq!(
            sanitize_session_name("my-project"),
            Some("my-project".to_string())
        );
        assert_eq!(
            sanitize_session_name("My Project!"),
            Some("My-Project".to_string())
        );
        assert_eq!(sanitize_session_name(""), None);
        assert_eq!(sanitize_session_name("---"), None);
        assert_eq!(
            sanitize_session_name("hello world"),
            Some("hello-world".to_string())
        );
    }

    #[test]
    fn test_list_sessions_returns_vec() {
        // Just verify it doesn't panic; actual sessions depend on environment
        let _ = list_sessions();
    }

    // --- T0101: a doc leaves the session only when an instance closed it ---

    /// An entry `id` owned by `owner`: untitled with temp `temp`, or a file
    /// at `path` (unsaved edits in `temp` if given).
    fn entry(path: Option<&str>, temp: Option<&str>, owner: &str) -> DocumentSession {
        DocumentSession {
            file_path: path.map(str::to_string),
            display_name: "x".to_string(),
            cursor_position: 0,
            temp_file: temp.map(str::to_string),
            was_dirty: temp.is_some(),
            group_index: None,
            owner: Some(owner.to_string()),
            part: None,
            encoding: None,
            disk: None,
            reading_order: Default::default(),
        }
    }

    fn write_session(dir: &Path, writer: &str, docs: Vec<DocumentSession>) {
        let data = SessionData {
            version: CURRENT_SESSION_VERSION,
            active_index: 0,
            documents: docs,
            last_open_directory: None,
            groups: vec![],
            instance_id: Some(writer.to_string()),
        };
        fs::write(
            dir.join("session.json"),
            serde_json::to_string_pretty(&data).unwrap(),
        )
        .unwrap();
    }

    fn save(dir: &Path, us: &str, ours: Vec<DocumentSession>, adopted: &[(&str, &str)]) {
        let adopted: HashSet<(String, String)> = adopted
            .iter()
            .map(|(id, o)| (id.to_string(), o.to_string()))
            .collect();
        merge_and_persist(
            ours,
            0,
            None,
            Vec::new(),
            dir,
            Saver {
                instance_id: us,
                adopted: &adopted,
                unread: &HashSet::new(),
                settled: &HashSet::new(),
            },
        )
        .unwrap();
    }

    fn ids(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = persisted(dir)
            .documents
            .iter()
            .filter_map(session_identity)
            .collect();
        v.sort();
        v
    }

    /// (b) A's own file also lists B's unsaved b1 (merged earlier). A's next
    /// save must keep it and its temp file: B is running and may never save
    /// again before a crash.
    #[test]
    fn session_closed_live_owner_entry_survives_own_save() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::write(d.join("ta.tmp"), "a1").unwrap();
        fs::write(d.join("tb.tmp"), "b1").unwrap();
        write_session(
            d,
            "A",
            vec![
                entry(None, Some("ta.tmp"), "A"),
                entry(None, Some("tb.tmp"), "B"),
            ],
        );
        save(d, "A", vec![entry(None, Some("ta.tmp"), "A")], &[]);
        assert_eq!(ids(d), ["ta.tmp", "tb.tmp"], "B's document was dropped");
        assert_eq!(
            fs::read_to_string(d.join("tb.tmp")).ok().as_deref(),
            Some("b1")
        );
    }

    /// The 0.9.10 Known Issue, exactly: B quits with unsaved text and is
    /// gone. A then saves three times with only its own document: a merge
    /// auto-save, an auto-save of its own file, and the save on quit. B's
    /// entry and its temp file must survive all three.
    #[test]
    fn session_closed_quit_instance_text_survives_other_saves() {
        // A pid that is gone: a reaped child of ours (any platform).
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "no_such_test"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let gone_b = format!("{}-feedfacefeedface", child.id());
        child.wait().unwrap();
        assert_eq!(instance_state(&gone_b), InstanceState::Gone);
        let a = instance_id();

        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::write(d.join("ta.tmp"), "a1").unwrap();
        save(d, a, vec![entry(None, Some("ta.tmp"), a)], &[]);
        // B quits with its unsaved document; the session keeps it.
        fs::write(d.join("tb.tmp"), "b1").unwrap();
        save(d, &gone_b, vec![entry(None, Some("tb.tmp"), &gone_b)], &[]);
        // A: merge auto-save, own-file auto-save, quit save.
        for i in 1..=3 {
            save(d, a, vec![entry(None, Some("ta.tmp"), a)], &[]);
            assert_eq!(
                ids(d),
                ["ta.tmp", "tb.tmp"],
                "A's save {i}: B's text left the session"
            );
            assert_eq!(
                fs::read_to_string(d.join("tb.tmp")).ok().as_deref(),
                Some("b1"),
                "A's save {i}: B's temp file was deleted"
            );
        }
    }

    /// (a) B closed b1 and saves with nothing open: b1 leaves the session,
    /// A's document stays.
    #[test]
    fn session_closed_in_other_instance_stays_closed() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::write(d.join("ta.tmp"), "a1").unwrap();
        fs::write(d.join("tb.tmp"), "b1").unwrap();
        write_session(
            d,
            "A",
            vec![
                entry(None, Some("ta.tmp"), "A"),
                entry(None, Some("tb.tmp"), "B"),
            ],
        );
        save(d, "B", vec![], &[("tb.tmp", "B")]);
        assert_eq!(ids(d), ["ta.tmp"], "the closed b1 came back");
        assert!(!d.join("tb.tmp").exists());
        // A saves afterwards: still out.
        save(d, "A", vec![entry(None, Some("ta.tmp"), "A")], &[]);
        assert_eq!(ids(d), ["ta.tmp"]);
    }

    /// B closed file X; A has X open (its own copy): A's copy survives B's
    /// save.
    #[test]
    fn session_closed_reopen_in_other_instance_survives() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write_session(d, "A", vec![entry(Some("/w/x.rs"), None, "A")]);
        save(d, "B", vec![], &[("/w/x.rs", "B")]);
        assert_eq!(ids(d), ["/w/x.rs"]);
    }

    /// A crashed instance's unsaved document that nobody closed is kept.
    #[test]
    fn session_closed_crashed_instance_docs_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::write(d.join("tc.tmp"), "unsaved").unwrap();
        write_session(d, "100", vec![entry(None, Some("tc.tmp"), "100")]);
        save(d, "200", vec![entry(Some("/w/z.rs"), None, "200")], &[]);
        assert_eq!(ids(d), ["/w/z.rs", "tc.tmp"]);
        assert!(d.join("tc.tmp").exists());
    }

    /// The same file open with unsaved edits in two instances: both temp
    /// files survive (a duplicate tab on restore beats a loss).
    #[test]
    fn session_closed_shared_dirty_file_keeps_both_edits() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::write(d.join("ta.tmp"), "A's edits").unwrap();
        fs::write(d.join("tb.tmp"), "B's edits").unwrap();
        write_session(d, "A", vec![entry(Some("/w/p.rs"), Some("ta.tmp"), "A")]);
        save(
            d,
            "B",
            vec![entry(Some("/w/p.rs"), Some("tb.tmp"), "B")],
            &[],
        );
        let temps: Vec<_> = persisted(d)
            .documents
            .iter()
            .filter_map(|x| x.temp_file.clone())
            .collect();
        assert!(
            temps.contains(&"ta.tmp".to_string()),
            "A's unsaved edits dropped: {temps:?}"
        );
        assert_eq!(
            fs::read_to_string(d.join("ta.tmp")).ok().as_deref(),
            Some("A's edits")
        );
    }

    /// An entry from before T0101 (no owner) belongs to the file's writer.
    #[test]
    fn session_closed_old_entries_without_owner() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        fs::write(d.join("tx.tmp"), "x").unwrap();
        let mut old = entry(None, Some("tx.tmp"), "ignored");
        old.owner = None;
        write_session(d, "100", vec![old]);
        let json = fs::read_to_string(d.join("session.json")).unwrap();
        let json = json
            .replace("      \"owner\": null\n", "")
            .replace(",\n    }", "\n    }");
        fs::write(d.join("session.json"), json).unwrap();
        // Restored (adopted from 100) and closed: dropped.
        save(d, "200", vec![], &[("tx.tmp", "100")]);
        assert_eq!(ids(d), Vec::<String>::new());
    }

    /// Close and reopen in the same instance; a restored copy closed later.
    #[test]
    fn session_closed_ownership_close_and_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let (x, y) = (Some("/w/x.rs"), Some("/w/y.rs"));
        write_session(d, "100", vec![entry(y, None, "100")]);
        let ours = |paths: &[Option<&str>]| paths.iter().map(|p| entry(*p, None, "A")).collect();
        let restored = [("/w/y.rs", "100")];
        for (open, left) in [
            (vec![x, y], vec!["/w/x.rs", "/w/y.rs"]),
            (vec![y], vec!["/w/y.rs"]),
            (vec![x, y], vec!["/w/x.rs", "/w/y.rs"]),
            (vec![x], vec!["/w/x.rs"]),
        ] {
            save(d, "A", ours(&open), &restored);
            assert_eq!(ids(d), left);
        }
    }

    /// Adoption at restore: take over an entry only from an instance that is
    /// gone. Another live instance (or one we cannot tell) keeps its own.
    #[test]
    fn session_closed_adoption_only_when_owner_is_gone() {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let dead = child.id().to_string();
        child.wait().unwrap();
        assert!(can_take_over(&dead), "a gone instance: take over");
        assert!(can_take_over(instance_id()), "ours: take over");
        assert!(!can_take_over("1"), "a live instance");
        assert!(!can_take_over(""), "unknown owner");
        assert!(!can_take_over("not-a-pid"), "unknown owner");
    }

    /// PID reuse: an instance that crashed with the pid we now run under
    /// wrote its unsaved `old.tmp` as its own (a bare pid, or the pid with
    /// another run's nonce). Our save must not take it for ours and drop it.
    #[test]
    fn session_closed_pid_reuse_keeps_crashed_entries() {
        let pid = std::process::id();
        for crashed in [pid.to_string(), format!("{pid}-0123456789abcdef")] {
            let dir = tempfile::tempdir().unwrap();
            let d = dir.path();
            fs::write(d.join("old.tmp"), "unsaved").unwrap();
            write_session(d, &crashed, vec![entry(None, Some("old.tmp"), &crashed)]);
            save(d, instance_id(), vec![], &[]);
            assert_eq!(
                ids(d),
                ["old.tmp"],
                "{crashed}: the crashed instance's doc was dropped"
            );
            assert_eq!(
                fs::read_to_string(d.join("old.tmp")).ok().as_deref(),
                Some("unsaved"),
                "{crashed}: its temp file was deleted"
            );
        }
    }

    /// An instance id that names our pid but is not ours belongs to an
    /// instance that is gone (we hold its pid): its entry can be taken
    /// over, and it does not lock the session.
    #[test]
    fn session_closed_same_pid_other_run_is_gone() {
        let pid = std::process::id();
        let other_run = format!("{pid}-0123456789abcdef");
        assert_ne!(instance_id(), other_run);
        assert!(can_take_over(&other_run));
        assert_eq!(instance_state(&other_run), InstanceState::Gone);
        assert_eq!(instance_state(&pid.to_string()), InstanceState::Gone);
        assert_eq!(instance_state(instance_id()), InstanceState::Us);
    }

    // --- T0099: the identity of an unsaved document is its temp file ---

    fn untitled(temp_file: &str) -> DocumentSession {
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

    fn persisted(dir: &Path) -> SessionData {
        serde_json::from_str(&fs::read_to_string(dir.join("session.json")).unwrap()).unwrap()
    }

    /// Two instances, each with an unsaved "Untitled" of different text:
    /// after the second one saves, both texts are still in the session.
    #[test]
    fn session_identity_foreign_untitled_survives_merge() {
        let dir = tempfile::tempdir().unwrap();
        let dir_path = dir.path();
        // Instance 111 persisted its untitled document first.
        fs::write(dir_path.join("aaaa.tmp"), "from instance 111").unwrap();
        let first = SessionData {
            version: CURRENT_SESSION_VERSION,
            active_index: 0,
            documents: vec![untitled("aaaa.tmp")],
            last_open_directory: None,
            groups: vec![],
            instance_id: Some("111".to_string()),
        };
        fs::write(
            dir_path.join("session.json"),
            serde_json::to_string_pretty(&first).unwrap(),
        )
        .unwrap();

        // Instance 222 saves its own, different, untitled document.
        fs::write(dir_path.join("bbbb.tmp"), "from instance 222").unwrap();
        merge_and_persist(
            vec![untitled("bbbb.tmp")],
            0,
            None,
            Vec::new(),
            dir_path,
            Saver {
                instance_id: "222",
                adopted: &HashSet::new(),
                unread: &HashSet::new(),
                settled: &HashSet::new(),
            },
        )
        .unwrap();

        let temps: Vec<_> = persisted(dir_path)
            .documents
            .iter()
            .filter_map(|d| d.temp_file.clone())
            .collect();
        assert!(
            temps.contains(&"aaaa.tmp".to_string()),
            "instance 111's unsaved text was dropped from the session: {temps:?}"
        );
        assert!(temps.contains(&"bbbb.tmp".to_string()));
        assert_eq!(
            fs::read_to_string(dir_path.join("aaaa.tmp"))
                .ok()
                .as_deref(),
            Some("from instance 111"),
            "instance 111's temp file was deleted"
        );
    }

    /// Document ids start at 1 in every process: the same name and id in two
    /// instances must not share a temp file.
    #[test]
    fn session_identity_temp_names_differ_across_instances() {
        let a = temp_file_name("Untitled", 2, "111");
        let b = temp_file_name("Untitled", 2, "222");
        assert_ne!(a, b);
        // Stable within one instance (auto-saves overwrite the same file).
        assert_eq!(a, temp_file_name("Untitled", 2, "111"));
        assert!(a.ends_with(".tmp"));
    }

    /// T0216, red first: two instances started together save at the same
    /// moment. The temp file the other one has just written is not in the
    /// session yet: our save must not delete it, nor a file dated in the
    /// future (the clock was set back). What a crash left behind is older,
    /// and goes.
    #[test]
    fn session_identity_clean_up_spares_a_temp_file_just_written() {
        enum Age {
            New,
            HourOld,
            HourAhead,
        }
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        write_session(d, "100", vec![entry(None, Some("old.tmp"), "100")]);
        // The name, how old it is, and whether it stays.
        let files = [
            ("old.tmp", Age::New, false),
            ("ours.tmp", Age::New, true),
            ("theirs.tmp", Age::New, true),
            ("crashed.tmp", Age::HourOld, false),
            // What `write_atomic` leaves when the app ends in the middle.
            (".session.json.42.tmp", Age::HourOld, false),
            ("future.tmp", Age::HourAhead, true),
        ];
        let hour = std::time::Duration::from_secs(3600);
        let now = std::time::SystemTime::now();
        for (name, age, _) in &files {
            fs::write(d.join(name), "unsaved").unwrap();
            let time = match age {
                Age::New => now,
                Age::HourOld => now - hour,
                Age::HourAhead => now + hour,
            };
            let file = fs::File::options().write(true).open(d.join(name));
            file.unwrap().set_modified(time).unwrap();
        }
        let ours = vec![entry(None, Some("ours.tmp"), "A")];
        save(d, "A", ours, &[("old.tmp", "100")]);
        for (name, _, stays) in &files {
            assert_eq!(d.join(name).exists(), *stays, "{name}");
        }
    }

    /// A temp file name from session.json is read only when it is a plain
    /// `*.tmp` name inside the session directory: an absolute path or `..`
    /// must never pull another file into a tab on Full restore.
    #[test]
    fn session_identity_read_only_plain_temp_names() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("default");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("good.tmp"), "unsaved").unwrap();
        fs::write(root.path().join("x.tmp"), "outside the session dir").unwrap();
        let outside = root.path().join("x.tmp");
        let outside = outside.to_str().unwrap();

        assert_eq!(
            read_temp_file_in(&dir, "good.tmp", 100).unwrap().as_deref(),
            Some("unsaved")
        );
        for bad in ["../x.tmp", outside, "/etc/hostname"] {
            assert_eq!(
                read_temp_file_in(&dir, bad, 100).unwrap(),
                None,
                "{bad} must not be read"
            );
        }
    }

    /// T0213, red first: a temp file that is not a regular file is never
    /// opened. A FIFO named `*.tmp` in the session folder blocked the
    /// startup, waiting for a writer.
    #[cfg(unix)]
    #[test]
    fn read_temp_refuses_a_fifo() {
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("pipe.tmp");
        let made = std::process::Command::new("mkfifo").arg(&fifo).status();
        assert!(made.is_ok_and(|s| s.success()), "mkfifo");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(read_temp_file_in(dir.path(), "pipe.tmp", 100).is_err());
        });
        let refused = rx.recv_timeout(std::time::Duration::from_secs(5));
        assert_eq!(refused, Ok(true), "the FIFO was opened and blocked");
    }

    /// T0213, red first: a temp file over the limit is not read.
    #[test]
    fn read_temp_refuses_more_than_the_buffer_limit() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.tmp"), "12345").unwrap();
        assert_eq!(
            read_temp_file_in(dir.path(), "a.tmp", 5)
                .unwrap()
                .as_deref(),
            Some("12345")
        );
        assert!(
            read_temp_file_in(dir.path(), "a.tmp", 4).is_err(),
            "5 bytes were read under a limit of 4"
        );
    }

    /// Several simulated runs of one session: each run restores the unsaved
    /// documents, maybe adds or closes one, and saves. The temp dir never
    /// holds more files than the session lists.
    #[test]
    fn session_identity_no_temp_file_leak_over_runs() {
        let dir = tempfile::tempdir().unwrap();
        let dir_path = dir.path();
        // One "run": the documents the instance holds, and the entries it
        // restored (temp file, owner) -> what it saves.
        let save_run =
            |instance: &str, docs: &[(&str, u64, &str)], restored: &[(String, String)]| {
                let sessions: Vec<DocumentSession> = docs
                    .iter()
                    .map(|(name, id, text)| {
                        let file = temp_file_name(name, *id, instance);
                        fs::write(dir_path.join(&file), text).unwrap();
                        DocumentSession {
                            display_name: name.to_string(),
                            ..entry(None, Some(&file), instance)
                        }
                    })
                    .collect();
                let restored: Vec<(&str, &str)> = restored
                    .iter()
                    .map(|(t, o)| (t.as_str(), o.as_str()))
                    .collect();
                save(dir_path, instance, sessions, &restored);
            };
        let tmp_count = || {
            fs::read_dir(dir_path)
                .unwrap()
                .filter(|e| {
                    e.as_ref()
                        .unwrap()
                        .file_name()
                        .to_string_lossy()
                        .ends_with(".tmp")
                })
                .count()
        };
        let restored = || -> Vec<(String, String)> {
            persisted(dir_path)
                .documents
                .iter()
                .map(|d| (d.temp_file.clone().unwrap(), d.owner.clone().unwrap()))
                .collect()
        };

        // Run 1 (pid 100): two new unsaved documents.
        let (a, b, c) = (
            ("Untitled", 1, "a"),
            ("Untitled 2", 2, "b"),
            ("Untitled 3", 3, "c"),
        );
        save_run("100", &[a, b], &[]);
        assert_eq!(tmp_count(), 2);
        // Runs 2-4 (new pids, new ids): restore both and save again.
        for (run, pid) in ["200", "300", "400"].iter().enumerate() {
            let run = run as u64;
            let docs = [("Untitled", 10 + run, "a"), ("Untitled 2", 20 + run, "b")];
            save_run(pid, &docs, &restored());
            assert_eq!(tmp_count(), 2, "run {pid}: a file left over");
            assert_eq!(restored().len(), 2, "run {pid}: no duplicates");
        }
        // Run 5: one more document.
        save_run("500", &[a, b, c], &restored());
        assert_eq!(tmp_count(), 3);
        // Run 6: restores all three and saves; then the user closes one and
        // it saves again.
        let r = restored();
        save_run("600", &[a, b, c], &r);
        assert_eq!(tmp_count(), 3);
        save_run("600", &[a, c], &r);
        assert_eq!(tmp_count(), 2, "the closed document's temp file is removed");
        assert_eq!(restored().len(), 2);
    }

    /// A session written by 0.9.9 / 0.9.10-rc.2: old-style temp names
    /// (hash of name + id only), no instance in them. It restores as before,
    /// and the first save after the upgrade keeps exactly those documents
    /// and files: no loss, no duplicate.
    #[test]
    fn session_identity_old_session_upgrades_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let dir_path = dir.path();
        let old_json = r#"{
  "version": 1,
  "active_index": 1,
  "documents": [
    {"file_path": null, "display_name": "Untitled 2", "cursor_position": 3,
     "temp_file": "6cbb5b99cd7f50b2.tmp", "was_dirty": true, "group_index": null},
    {"file_path": null, "display_name": "Untitled 3", "cursor_position": 0,
     "temp_file": "620ea35db537a593.tmp", "was_dirty": true, "group_index": null}
  ],
  "last_open_directory": null,
  "groups": [],
  "instance_id": "4242"
}"#;
        fs::write(dir_path.join("session.json"), old_json).unwrap();
        fs::write(dir_path.join("6cbb5b99cd7f50b2.tmp"), "first unsaved").unwrap();
        fs::write(dir_path.join("620ea35db537a593.tmp"), "second unsaved").unwrap();

        // Restore: the old format parses, and each temp file is readable.
        let old: SessionData = persisted(dir_path);
        let texts: Vec<String> = old
            .documents
            .iter()
            .map(|d| fs::read_to_string(dir_path.join(d.temp_file.as_ref().unwrap())).unwrap())
            .collect();
        assert_eq!(texts, ["first unsaved", "second unsaved"]);

        // First save by the new version (new pid, new ids, T0091 names):
        // each restored document replaces its old entry and temp file.
        let sessions: Vec<DocumentSession> = texts
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let name = if i == 0 { "Untitled" } else { "Untitled 2" };
                let file = temp_file_name(name, i as u64 + 1, "777");
                fs::write(dir_path.join(&file), text).unwrap();
                DocumentSession {
                    display_name: name.to_string(),
                    ..entry(None, Some(&file), "777")
                }
            })
            .collect();
        let restored = [
            ("6cbb5b99cd7f50b2.tmp", "4242"),
            ("620ea35db537a593.tmp", "4242"),
        ];
        save(dir_path, "777", sessions, &restored);
        let after: Vec<String> = persisted(dir_path)
            .documents
            .iter()
            .map(|d| fs::read_to_string(dir_path.join(d.temp_file.as_ref().unwrap())).unwrap())
            .collect();
        assert_eq!(after, ["first unsaved", "second unsaved"]);
        for (old, _) in restored {
            assert!(!dir_path.join(old).exists(), "{old} is left over");
        }
    }

    // --- T0216: a part of a file is not the whole file, nor another part ---

    /// An entry of `path`'s part `kind`, read as `bytes`; no unsaved edits.
    fn part_entry(path: &str, kind: PartKind, bytes: &[u8], owner: &str) -> DocumentSession {
        DocumentSession {
            part: Some(FilePart::new(0, bytes, kind)),
            ..entry(Some(path), None, owner)
        }
    }

    /// The part kinds in the session, in order (`None`: a whole file).
    fn kinds(dir: &Path) -> Vec<Option<PartKind>> {
        persisted(dir)
            .documents
            .iter()
            .map(|d| d.part.as_ref().map(|p| p.kind))
            .collect()
    }

    /// T0216, red first: another instance's tab on a part of a file stays in
    /// the session when we save with the whole file, or another part of it.
    #[test]
    fn session_identity_a_foreign_part_survives_our_whole_file() {
        let log = "/x/app.log";
        let tail = PartKind::Tail { lines: 100 };
        let first = PartKind::Lines { first: 1, last: 5 };
        let next = PartKind::Lines { first: 6, last: 10 };
        for (theirs, ours) in [
            (Some(tail), None),
            (Some(first), None),
            (Some(first), Some(next)),
            (Some(tail), Some(first)),
            (None, Some(tail)),
        ] {
            let of = |kind: Option<PartKind>, owner: &str| match kind {
                Some(kind) => part_entry(log, kind, b"text", owner),
                None => entry(Some(log), None, owner),
            };
            let dir = tempfile::tempdir().unwrap();
            write_session(dir.path(), "B", vec![of(theirs, "B")]);
            for save_no in 1..=2 {
                save(dir.path(), "A", vec![of(ours, "A")], &[]);
                assert_eq!(
                    kinds(dir.path()),
                    [ours, theirs],
                    "A's save {save_no}: B's tab left the session"
                );
            }
        }
    }

    /// T0216: each kind and each number in it counts, and no path reads as
    /// the identity of a part.
    #[test]
    fn session_identity_differs_for_each_part_and_path() {
        let of = |path: &str, kind: Option<PartKind>| {
            let part = kind.map(|kind| FilePart::new(0, b"text", kind));
            file_identity(path, part.as_ref())
        };
        let tail = |lines| Some(PartKind::Tail { lines });
        let lines = |first, last| Some(PartKind::Lines { first, last });
        let mut all = vec![
            of("/x/app.log", None),
            of("/x/app.log", tail(1)),
            of("/x/app.log", tail(10)),
            of("/x/app.log", lines(1, 5)),
            of("/x/app.log", lines(1, 10)),
            of("/x/app.log", lines(6, 10)),
        ];
        for sep in ["", " ", "#", ":", "/"] {
            all.push(of(&format!("/x/app.log{sep}tail 10"), None));
            all.push(of(&format!("/x/app.log{sep}lines 1-5"), None));
        }
        let distinct: HashSet<&String> = all.iter().collect();
        assert_eq!(distinct.len(), all.len(), "{all:?}");
    }

    /// T0216: the same part in two instances is once in the session, as a
    /// whole file is, and a tail that grew is still the same tail.
    #[test]
    fn session_identity_a_grown_tail_is_the_same_part() {
        let dir = tempfile::tempdir().unwrap();
        let tail = PartKind::Tail { lines: 100 };
        let tail_of = |bytes, owner| part_entry("/x/app.log", tail, bytes, owner);
        write_session(dir.path(), "B", vec![tail_of(b"old", "B")]);
        save(dir.path(), "A", vec![tail_of(b"old and new", "A")], &[]);
        assert_eq!(kinds(dir.path()), [Some(tail)]);
    }

    /// T0216: sessions go both ways between this version and 0.9.11, which
    /// has no parts, and no tab is lost.
    #[test]
    fn session_identity_sessions_go_both_ways_with_0_9_11() {
        // A session as 0.9.11 writes it: no `part`, no `encoding`. Its
        // entries keep the bare path, so ours for the same file replaces
        // one and the other stays.
        let old = r#"{"version": 1, "active_index": 1, "documents": [
  {"file_path": "/x/app.log", "display_name": "app.log (tail)", "cursor_position": 7,
   "temp_file": null, "was_dirty": false, "group_index": null, "owner": "B"},
  {"file_path": "/x/b.txt", "display_name": "b.txt", "cursor_position": 0,
   "temp_file": null, "was_dirty": false, "group_index": null, "owner": "B"}
 ], "last_open_directory": null, "groups": [], "instance_id": "B"}"#;
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("session.json"), old).unwrap();
        assert_eq!(ids(dir.path()), ["/x/app.log", "/x/b.txt"]);
        save(
            dir.path(),
            "A",
            vec![entry(Some("/x/app.log"), None, "A")],
            &[],
        );
        assert_eq!(ids(dir.path()), ["/x/app.log", "/x/b.txt"]);

        // Ours, read by 0.9.11: the fields it knows, with its types.
        #[derive(Deserialize)]
        struct OldSession {
            documents: Vec<OldEntry>,
        }
        #[derive(Deserialize)]
        #[allow(dead_code)] // only their types are checked
        struct OldEntry {
            file_path: Option<String>,
            display_name: String,
            cursor_position: i32,
            temp_file: Option<String>,
            was_dirty: bool,
            group_index: Option<usize>,
            owner: Option<String>,
        }
        let tail = PartKind::Tail { lines: 100 };
        write_session(
            dir.path(),
            "B",
            vec![part_entry("/x/app.log", tail, b"text", "B")],
        );
        save(
            dir.path(),
            "A",
            vec![entry(Some("/x/app.log"), None, "A")],
            &[],
        );
        let json = fs::read_to_string(dir.path().join("session.json")).unwrap();
        let read: OldSession = serde_json::from_str(&json).unwrap();
        let paths: Vec<_> = read.documents.iter().map(|d| &d.file_path).collect();
        assert_eq!(paths, [&Some("/x/app.log".to_string()); 2]);
    }

    // Regression (T0015, audit M6): an instance with nothing to contribute must
    // not overwrite another instance's persisted session — neither its
    // `documents` list nor its temp files.
    #[test]
    fn empty_instance_does_not_wipe_another_instances_session() {
        use tempfile::tempdir;

        let dir = tempdir().unwrap();
        let dir_path = dir.path();

        // Instance A ("111") persists a saved doc referencing a temp file, and
        // the temp file itself on disk.
        let a_temp = "aaaa.tmp";
        fs::write(dir_path.join(a_temp), b"instance A buffer").unwrap();
        let a_session = SessionData {
            version: CURRENT_SESSION_VERSION,
            active_index: 0,
            documents: vec![DocumentSession {
                file_path: Some("/home/user/a.rs".to_string()),
                display_name: "a.rs".to_string(),
                cursor_position: 10,
                temp_file: Some(a_temp.to_string()),
                was_dirty: true,
                group_index: None,
                owner: None,
                part: None,
                encoding: None,
                disk: None,
                reading_order: Default::default(),
            }],
            last_open_directory: None,
            groups: vec![],
            instance_id: Some("111".to_string()),
        };
        fs::write(
            dir_path.join("session.json"),
            serde_json::to_string_pretty(&a_session).unwrap(),
        )
        .unwrap();

        // Instance B ("222") saves with nothing to contribute (only untitled
        // tabs → empty doc list in SavedFiles mode).
        merge_and_persist(
            Vec::new(),
            0,
            None,
            Vec::new(),
            dir_path,
            Saver {
                instance_id: "222",
                adopted: &HashSet::new(),
                unread: &HashSet::new(),
                settled: &HashSet::new(),
            },
        )
        .unwrap();

        // A's session must survive untouched.
        let after: SessionData =
            serde_json::from_str(&fs::read_to_string(dir_path.join("session.json")).unwrap())
                .unwrap();
        assert_eq!(
            after.documents.len(),
            1,
            "empty instance B erased instance A's documents"
        );
        assert_eq!(
            after.documents[0].file_path.as_deref(),
            Some("/home/user/a.rs")
        );
        assert!(
            dir_path.join(a_temp).exists(),
            "empty instance B deleted instance A's temp file"
        );
    }

    // The guard must protect only FOREIGN sessions: an instance clearing its OWN
    // session (the user closed all tabs) still writes an empty document list.
    #[test]
    fn empty_instance_clears_its_own_session() {
        use tempfile::tempdir;

        let dir = tempdir().unwrap();
        let dir_path = dir.path();

        let own = SessionData {
            version: CURRENT_SESSION_VERSION,
            active_index: 0,
            documents: vec![DocumentSession {
                file_path: Some("/home/user/old.rs".to_string()),
                display_name: "old.rs".to_string(),
                cursor_position: 0,
                temp_file: None,
                was_dirty: false,
                group_index: None,
                owner: None,
                part: None,
                encoding: None,
                disk: None,
                reading_order: Default::default(),
            }],
            last_open_directory: None,
            groups: vec![],
            instance_id: Some("222".to_string()),
        };
        fs::write(
            dir_path.join("session.json"),
            serde_json::to_string_pretty(&own).unwrap(),
        )
        .unwrap();

        merge_and_persist(
            Vec::new(),
            0,
            None,
            Vec::new(),
            dir_path,
            Saver {
                instance_id: "222",
                adopted: &HashSet::new(),
                unread: &HashSet::new(),
                settled: &HashSet::new(),
            },
        )
        .unwrap();

        let after: SessionData =
            serde_json::from_str(&fs::read_to_string(dir_path.join("session.json")).unwrap())
                .unwrap();
        assert!(
            after.documents.is_empty(),
            "an instance must be able to clear its own session"
        );
        assert_eq!(after.instance_id.as_deref(), Some("222"));
    }

    // T0016 (audit M7): the portable liveness check recognises a live process
    // (here, ourselves) on every platform — the old `/proc` probe did so only on
    // Linux.
    #[test]
    fn process_is_alive_reports_our_own_process() {
        assert!(process_is_alive(std::process::id()));
    }

    // A reaped child's PID is no longer alive. Unix-only: a deterministic spawn +
    // reap; the Windows branch is exercised by the release build.
    #[cfg(unix)]
    #[test]
    fn process_is_alive_is_false_for_a_reaped_child() {
        let mut child = std::process::Command::new("true")
            .spawn()
            .expect("spawn `true`");
        let pid = child.id();
        child.wait().expect("reap child");
        assert!(
            !process_is_alive(pid),
            "a reaped child's pid should not read as alive"
        );
    }
}
