//! Files opened in the running window (T0134).
//!
//! The first FerrisPad instance listens on a per-user endpoint. A later
//! launch with files sends them there and exits, and the running instance
//! opens them as tabs. Here: the message format, shared by every platform,
//! and the Unix endpoint, a socket in a directory only the current user
//! can enter. Waiting for a client is a blocking thread: nothing runs while
//! no launch happens.
//!
//! Everything read from the endpoint is untrusted. A message is bounded in
//! size and file count, versioned, parsed strictly, and its paths go on to
//! the same checks as a file named on the command line.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// The format's version; a message with another one is refused.
pub const PROTOCOL_VERSION: u32 = 1;
/// The largest message read from the endpoint, in bytes.
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;
/// The most files one message may name.
pub const MAX_FILES: usize = 256;
/// The longest path or working directory a message may carry, in bytes.
pub const MAX_PATH_BYTES: usize = 4096;
/// The longest session name a message may carry, in bytes.
pub const MAX_SESSION_BYTES: usize = 256;

/// The answer to an accepted request.
const ACCEPTED: u8 = b'1';
/// The answer to a request the instance does not take (another session).
const DECLINED: u8 = b'0';

/// The message as it travels.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Wire {
    v: u32,
    cwd: String,
    files: Vec<String>,
    line: Option<usize>,
    new_tab: bool,
    session: Option<String>,
}

/// What a launch asks the running instance to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRequest {
    /// Absolute paths, in the launch's order.
    pub files: Vec<String>,
    /// `--line N`: go to that line of the last file.
    pub line: Option<usize>,
    /// `--new`: open an empty tab.
    pub new_tab: bool,
    /// `--session <name>`, when given: the instance takes the request only
    /// while that session is the one it has open.
    pub session: Option<String>,
}

/// Why a message was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    TooLarge,
    Malformed(String),
    Version(u32),
    TooManyFiles(usize),
    BadPath,
    BadSession,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => write!(f, "message larger than {MAX_MESSAGE_BYTES} bytes"),
            Self::Malformed(e) => write!(f, "malformed message: {e}"),
            Self::Version(v) => write!(f, "unsupported version {v}"),
            Self::TooManyFiles(n) => write!(f, "{n} files, more than {MAX_FILES}"),
            Self::BadPath => write!(f, "an empty, too long or invalid path"),
            Self::BadSession => write!(f, "an empty, too long or invalid session name"),
        }
    }
}

/// A path or name carries no NUL and fits the bound.
fn bounded(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && !s.contains('\0')
}

/// The message for a launch run in `cwd`, or `None` when it cannot travel:
/// a working directory that is not UTF-8, or a message past the bounds.
/// The caller then opens its own window.
pub fn encode(
    cwd: &Path,
    files: &[String],
    line: Option<usize>,
    new_tab: bool,
    session: Option<&str>,
) -> Option<Vec<u8>> {
    let wire = Wire {
        v: PROTOCOL_VERSION,
        cwd: cwd.to_str()?.to_string(),
        files: files.to_vec(),
        line,
        new_tab,
        session: session.map(str::to_string),
    };
    let bytes = serde_json::to_vec(&wire).ok()?;
    // What the receiver would refuse is not sent.
    decode(&bytes).ok()?;
    Some(bytes)
}

/// Parse and check a message read from the endpoint. Relative paths are
/// joined to the sender's working directory, as the command line does.
pub fn decode(bytes: &[u8]) -> Result<OpenRequest, DecodeError> {
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err(DecodeError::TooLarge);
    }
    let wire: Wire =
        serde_json::from_slice(bytes).map_err(|e| DecodeError::Malformed(e.to_string()))?;
    if wire.v != PROTOCOL_VERSION {
        return Err(DecodeError::Version(wire.v));
    }
    if wire.files.len() > MAX_FILES {
        return Err(DecodeError::TooManyFiles(wire.files.len()));
    }
    let cwd = Path::new(&wire.cwd);
    if !bounded(&wire.cwd, MAX_PATH_BYTES) || !cwd.is_absolute() {
        return Err(DecodeError::BadPath);
    }
    let mut files = Vec::with_capacity(wire.files.len());
    for file in &wire.files {
        if !bounded(file, MAX_PATH_BYTES) {
            return Err(DecodeError::BadPath);
        }
        let joined = cwd.join(file);
        let Some(joined) = joined.to_str() else {
            return Err(DecodeError::BadPath);
        };
        if joined.len() > MAX_PATH_BYTES {
            return Err(DecodeError::BadPath);
        }
        files.push(joined.to_string());
    }
    if let Some(session) = &wire.session
        && !bounded(session, MAX_SESSION_BYTES)
    {
        return Err(DecodeError::BadSession);
    }
    Ok(OpenRequest {
        files,
        line: wire.line,
        new_tab: wire.new_tab,
        session: wire.session,
    })
}

/// How a launch was started, as far as forwarding cares.
#[derive(Debug, Clone, Copy, Default)]
pub struct Launch {
    /// `--new`.
    pub new_tab: bool,
    /// `--new-window`.
    pub new_window: bool,
    /// Standard input is a terminal: typed in a shell, or run as `$EDITOR`
    /// by `git commit`, `crontab -e`, `sudoedit` (the user's choice for
    /// the T0134 review). Such a caller waits for the editor to close, so
    /// the launch keeps a window of its own, as before. On Windows also a
    /// launch from a console (`launched_from_console`, T0136).
    pub from_terminal: bool,
    /// The setting "Open files in the running window" is off (T0135).
    pub setting_off: bool,
}

/// The files a launch hands to a running instance, or `None` when it opens
/// its own window: from a terminal, with `--new-window`, or with neither a
/// file nor `--new`, or with the setting off. Folders are left out, as at
/// startup.
pub fn forwarded_files(files: &[String], launch: Launch) -> Option<Vec<String>> {
    if launch.new_window || launch.from_terminal || launch.setting_off {
        return None;
    }
    let files: Vec<String> = files
        .iter()
        .filter(|f| !Path::new(f).is_dir())
        .cloned()
        .collect();
    (!files.is_empty() || launch.new_tab).then_some(files)
}

/// The session a launch names, for the endpoint and the request:
/// `--session default` counts as no `--session` (T0134 review), so it
/// reaches the instance started without one.
pub fn named_session(session: Option<&str>) -> Option<&str> {
    session.filter(|name| *name != crate::app::services::session::DEFAULT_SESSION_NAME)
}

/// The endpoint's name for the session a launch names: `main` without
/// `--session`, else a hash of the name, which keeps the socket path short
/// whatever the name.
pub fn endpoint_key(session: Option<&str>) -> String {
    use sha2::{Digest, Sha256};
    match session {
        None => "main".to_string(),
        Some(name) => {
            let digest = Sha256::digest(name.as_bytes());
            let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
            format!("s-{hex}")
        }
    }
}

/// Whether the running instance's user is ours (T0136): both SIDs known
/// and equal. An unknown one never matches.
pub fn sids_match(ours: Option<Vec<u8>>, theirs: Option<Vec<u8>>) -> bool {
    matches!((ours, theirs), (Some(a), Some(b)) if !a.is_empty() && a == b)
}

/// How long to pause after `failures` accept (or connect) errors in a row,
/// or `None` to stop listening: a lasting error (no file descriptors or
/// handles left, say) must not become a busy loop. Later launches then
/// open their own windows.
pub fn accept_backoff(failures: u32) -> Option<std::time::Duration> {
    (1..=5)
        .contains(&failures)
        .then(|| std::time::Duration::from_millis(100 << (failures - 1)))
}

/// What became of a forwarded launch.
#[derive(Debug, PartialEq, Eq)]
pub enum Forward {
    /// The running instance took the files: this launch is done.
    Sent,
    /// An instance answered but has another session open.
    Declined,
    /// Nothing answered, or not an instance of this user: this launch
    /// opens its own window.
    NoServer,
}

#[cfg(unix)]
pub use unix::*;
#[cfg(windows)]
pub use windows_pipe::*;

#[cfg(windows)]
mod windows_pipe;

/// Unix has no console to ask: standard input tells (T0134).
#[cfg(unix)]
pub fn launched_from_console() -> bool {
    false
}

#[cfg(unix)]
mod unix {
    use super::{
        ACCEPTED, DECLINED, Forward, MAX_MESSAGE_BYTES, OpenRequest, accept_backoff, decode,
        endpoint_key,
    };
    use std::io::{self, Read, Write};
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    /// How long either side waits on the other before giving up.
    const IO_TIMEOUT: Duration = Duration::from_secs(2);
    /// A socket path longer than this does not fit `sockaddr_un` on every
    /// Unix (104 bytes on macOS, 108 on Linux, with the final NUL).
    const MAX_SOCKET_PATH: usize = 100;

    /// Where a launch finds the running instance: a socket path.
    pub type Endpoint = PathBuf;

    /// The directory that holds the sockets: `$XDG_RUNTIME_DIR/ferrispad`,
    /// else `ferrispad/ipc` in the user's cache directory.
    pub fn endpoint_dir() -> Option<PathBuf> {
        match dirs::runtime_dir() {
            Some(dir) => Some(dir.join("ferrispad")),
            None => Some(dirs::cache_dir()?.join("ferrispad").join("ipc")),
        }
    }

    /// Whether a directory with this owner and mode is private to `uid`.
    pub fn is_private(owner: u32, mode: u32, uid: u32) -> bool {
        owner == uid && mode & 0o077 == 0
    }

    /// Create `dir` (mode `0700`) if it is missing, then check it is a real
    /// directory, owned by this user, that nobody else can enter. Anything
    /// else is refused: the caller then neither listens nor forwards.
    pub fn ensure_private_dir(dir: &Path) -> io::Result<()> {
        if let Some(parent) = dir.parent() {
            std::fs::create_dir_all(parent)?;
        }
        match std::fs::DirBuilder::new().mode(0o700).create(dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        // `symlink_metadata`: a symlink in its place is refused, not followed.
        let meta = std::fs::symlink_metadata(dir)?;
        let uid = nix::unistd::geteuid().as_raw();
        if !meta.file_type().is_dir() || !is_private(meta.uid(), meta.mode(), uid) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is not a private directory", dir.display()),
            ));
        }
        Ok(())
    }

    /// The socket for a launch's session, its directory checked. `None`
    /// when there is no private place for it.
    pub fn endpoint(session: Option<&str>) -> Option<PathBuf> {
        let dir = endpoint_dir()?;
        endpoint_in(&dir, session)
    }

    /// [`endpoint`] in a given directory.
    pub fn endpoint_in(dir: &Path, session: Option<&str>) -> Option<PathBuf> {
        if let Err(e) = ensure_private_dir(dir) {
            eprintln!("[single-instance] {e}");
            return None;
        }
        let path = dir.join(format!("{}.sock", endpoint_key(session)));
        (path.as_os_str().len() <= MAX_SOCKET_PATH).then_some(path)
    }

    /// Send a message to the instance listening at `path`.
    pub fn forward(path: &Path, message: &[u8]) -> Forward {
        if !is_own_socket(path) {
            return Forward::NoServer;
        }
        let Ok(mut stream) = UnixStream::connect(path) else {
            return Forward::NoServer;
        };
        let answer = (|| -> io::Result<u8> {
            stream.set_read_timeout(Some(IO_TIMEOUT))?;
            stream.set_write_timeout(Some(IO_TIMEOUT))?;
            stream.write_all(message)?;
            stream.shutdown(std::net::Shutdown::Write)?;
            let mut byte = [0u8; 1];
            stream.read_exact(&mut byte)?;
            Ok(byte[0])
        })();
        match answer {
            Ok(ACCEPTED) => Forward::Sent,
            Ok(DECLINED) => Forward::Declined,
            _ => Forward::NoServer,
        }
    }

    /// A bound endpoint, not yet serving.
    pub struct Listener {
        listener: UnixListener,
        path: PathBuf,
        /// The socket file's device and inode, to remove only our own.
        identity: (u64, u64),
    }

    /// Bind the endpoint. A live instance there keeps it
    /// (`AddrInUse`); a socket nothing accepts on, left by an instance
    /// that crashed, is replaced.
    pub fn listen(path: &Path) -> io::Result<Listener> {
        let listener = match UnixListener::bind(path) {
            Ok(l) => l,
            Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
                if UnixStream::connect(path).is_ok() {
                    return Err(e);
                }
                std::fs::remove_file(path)?;
                UnixListener::bind(path)?
            }
            Err(e) => return Err(e),
        };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        let meta = std::fs::symlink_metadata(path)?;
        Ok(Listener {
            listener,
            path: path.to_path_buf(),
            identity: (meta.dev(), meta.ino()),
        })
    }

    /// What to undo at exit: the socket file, if it is still ours.
    pub struct Cleanup {
        path: PathBuf,
        identity: (u64, u64),
    }

    impl Cleanup {
        /// Remove the socket if its device and inode are still the ones
        /// this instance bound: never another instance's.
        pub fn remove(self) {
            if let Ok(meta) = std::fs::symlink_metadata(&self.path)
                && (meta.dev(), meta.ino()) == self.identity
            {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }

    /// Read one message, bounded in size and in total time: the deadline
    /// runs from the start, so a client that trickles bytes cannot hold
    /// the listener past it.
    fn read_message(stream: &mut UnixStream, deadline: Duration) -> io::Result<Vec<u8>> {
        let end = Instant::now() + deadline;
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the connection's deadline passed",
                ));
            }
            stream.set_read_timeout(Some(left))?;
            let n = stream.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            if bytes.len() + n > MAX_MESSAGE_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("message larger than {MAX_MESSAGE_BYTES} bytes"),
                ));
            }
            bytes.extend_from_slice(&chunk[..n]);
        }
        let left = end.saturating_duration_since(Instant::now());
        stream.set_write_timeout(Some(left.max(Duration::from_millis(10))))?;
        Ok(bytes)
    }

    /// The effective uid of the process at the other end of `stream`.
    pub fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
        use std::os::fd::AsRawFd;
        let fd = stream.as_raw_fd();
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            let mut cred = libc::ucred {
                pid: 0,
                uid: 0,
                gid: 0,
            };
            let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
            // SAFETY: `fd` is an open socket for the call's duration;
            // `cred` and `len` are valid, and `len` holds `cred`'s size.
            let r = unsafe {
                libc::getsockopt(
                    fd,
                    libc::SOL_SOCKET,
                    libc::SO_PEERCRED,
                    (&raw mut cred).cast(),
                    &mut len,
                )
            };
            if r != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(cred.uid)
        }
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        {
            let (mut uid, mut gid): (libc::uid_t, libc::gid_t) = (0, 0);
            // SAFETY: `fd` is an open socket for the call's duration; `uid`
            // and `gid` are valid out pointers.
            let r = unsafe { libc::getpeereid(fd, &mut uid, &mut gid) };
            if r != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(uid)
        }
    }

    /// Whether `path` is a socket owned by this user. A launch sends
    /// nothing to anything else.
    pub fn is_own_socket(path: &Path) -> bool {
        use std::os::unix::fs::FileTypeExt;
        std::fs::symlink_metadata(path).is_ok_and(|meta| {
            meta.file_type().is_socket() && meta.uid() == nix::unistd::geteuid().as_raw()
        })
    }

    impl Listener {
        /// What to undo at exit ([`Cleanup::remove`]).
        pub fn cleanup(&self) -> Cleanup {
            Cleanup {
                path: self.path.clone(),
                identity: self.identity,
            }
        }

        /// Let a listener that never served go, socket and all (T0135).
        pub fn discard(self) {
            let cleanup = self.cleanup();
            drop(self);
            cleanup.remove();
        }

        /// Serve on a thread of its own: each valid request goes to
        /// `handle`, whose answer (taken or not) goes back to the sender.
        /// The thread blocks in `accept` between launches.
        pub fn serve<F>(self, handle: F) -> Server
        where
            F: FnMut(OpenRequest) -> bool + Send + 'static,
        {
            self.serve_with(handle, IO_TIMEOUT)
        }

        /// [`Self::serve`] with a given per-connection deadline (tests use
        /// a short one).
        pub fn serve_with<F>(self, mut handle: F, deadline: Duration) -> Server
        where
            F: FnMut(OpenRequest) -> bool + Send + 'static,
        {
            let stop = Arc::new(AtomicBool::new(false));
            let cleanup = self.cleanup();
            let stopping = stop.clone();
            let thread = std::thread::spawn(move || {
                let uid = nix::unistd::geteuid().as_raw();
                let mut failures = 0;
                for stream in self.listener.incoming() {
                    // [`Server::stop`] sets the flag, then connects to wake
                    // this `accept`: that connection is not a launch.
                    if stopping.load(Ordering::SeqCst) {
                        return;
                    }
                    let mut stream = match stream {
                        Ok(stream) => {
                            failures = 0;
                            stream
                        }
                        Err(e) => {
                            failures += 1;
                            let Some(pause) = accept_backoff(failures) else {
                                eprintln!("[single-instance] accept keeps failing ({e}): stopped");
                                return;
                            };
                            std::thread::sleep(pause);
                            continue;
                        }
                    };
                    // The directory already keeps other users out; this
                    // holds even if it did not.
                    match peer_uid(&stream) {
                        Ok(peer) if peer == uid => {}
                        _ => {
                            eprintln!("[single-instance] refused a connection from another user");
                            continue;
                        }
                    }
                    let request = match read_message(&mut stream, deadline) {
                        // `listen`'s liveness probe connects and closes.
                        Ok(bytes) if bytes.is_empty() => continue,
                        Ok(bytes) => decode(&bytes),
                        Err(e) => {
                            eprintln!("[single-instance] read failed: {e}");
                            continue;
                        }
                    };
                    let answer = match request {
                        Ok(request) => {
                            if handle(request) {
                                ACCEPTED
                            } else {
                                DECLINED
                            }
                        }
                        Err(e) => {
                            eprintln!("[single-instance] message dropped: {e}");
                            continue;
                        }
                    };
                    let _ = stream.write_all(&[answer]);
                }
            });
            Server {
                cleanup,
                stop,
                thread: Some(thread),
            }
        }
    }

    /// Check, before a start at run time (T0135), that the socket's
    /// directory is still private: the same check as at startup.
    pub fn prepare(path: &Path) -> io::Result<()> {
        let dir = path
            .parent()
            .ok_or_else(|| io::Error::other("a socket path with no directory"))?;
        ensure_private_dir(dir)
    }

    /// A listener serving on its thread (T0135): it runs until
    /// [`Server::stop`], which a setting switched off at run time calls.
    pub struct Server {
        cleanup: Cleanup,
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Server {
        /// The socket it serves on.
        pub fn path(&self) -> &Path {
            &self.cleanup.path
        }

        /// Stop serving, cleanly: raise the stop flag, wake the thread's
        /// blocking `accept` with a connection of our own, wait for the
        /// thread to end (a request in progress finishes first, within its
        /// deadline), then remove the socket if it is still ours. No timer
        /// and no polling. If even the wake-up cannot connect, the thread
        /// is left blocked on a socket no one can reach any more.
        pub fn stop(mut self) {
            self.stop.store(true, Ordering::SeqCst);
            // No timeout on this connect: during a flood of connections
            // from the same user it could wait on a full backlog.
            if UnixStream::connect(&self.cleanup.path).is_ok()
                && let Some(thread) = self.thread.take()
            {
                let _ = thread.join();
            }
            self.cleanup.remove();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn msg(files: &[&str]) -> Vec<u8> {
        let files: Vec<String> = files.iter().map(|s| s.to_string()).collect();
        encode(Path::new("/home/u/work"), &files, Some(5), false, None).expect("encodes")
    }

    // Unix paths: on Windows `/home/u/work` is not absolute. The Windows
    // pipe's tests join a relative path to `C:\work`.
    #[cfg(unix)]
    #[test]
    fn single_instance_round_trip_joins_relative_paths() {
        let request = decode(&msg(&["a.txt", "/etc/hosts", "../b.rs"])).unwrap();
        assert_eq!(
            request,
            OpenRequest {
                files: vec![
                    "/home/u/work/a.txt".into(),
                    "/etc/hosts".into(),
                    "/home/u/work/../b.rs".into()
                ],
                line: Some(5),
                new_tab: false,
                session: None,
            }
        );
    }

    #[cfg(unix)]
    #[test]
    fn single_instance_rejects_malformed_messages() {
        let good = msg(&["a.txt"]);
        // Truncated, empty, not JSON, not UTF-8.
        for bad in [
            &good[..good.len() / 2],
            &b""[..],
            &b"open a.txt"[..],
            &[0xff, 0xfe, 0x00][..],
        ] {
            assert!(
                matches!(decode(bad), Err(DecodeError::Malformed(_))),
                "{bad:?}"
            );
        }
        let text = String::from_utf8(good).unwrap();
        let wrong_version = text.replace("\"v\":1", "\"v\":2");
        assert_eq!(
            decode(wrong_version.as_bytes()),
            Err(DecodeError::Version(2))
        );
        let extra_field = text.replace("{\"v\"", "{\"cmd\":\"rm\",\"v\"");
        assert!(matches!(
            decode(extra_field.as_bytes()),
            Err(DecodeError::Malformed(_))
        ));
        let relative_cwd = text.replace("/home/u/work", "work");
        assert_eq!(decode(relative_cwd.as_bytes()), Err(DecodeError::BadPath));
        let nul_path = text.replace("a.txt", "a\\u0000.txt");
        assert_eq!(decode(nul_path.as_bytes()), Err(DecodeError::BadPath));
        let empty_path = text.replace("a.txt", "");
        assert_eq!(decode(empty_path.as_bytes()), Err(DecodeError::BadPath));
        let empty_session = text.replace("\"session\":null", "\"session\":\"\"");
        assert_eq!(
            decode(empty_session.as_bytes()),
            Err(DecodeError::BadSession)
        );
    }

    #[test]
    fn single_instance_rejects_oversized_messages() {
        let too_many: Vec<String> = (0..=MAX_FILES).map(|i| format!("f{i}")).collect();
        let cwd = Path::new("/w");
        assert_eq!(encode(cwd, &too_many, None, false, None), None);
        let wire = Wire {
            v: PROTOCOL_VERSION,
            cwd: "/w".into(),
            files: too_many,
            line: None,
            new_tab: false,
            session: None,
        };
        let bytes = serde_json::to_vec(&wire).unwrap();
        assert_eq!(
            decode(&bytes),
            Err(DecodeError::TooManyFiles(MAX_FILES + 1))
        );

        let long = "x".repeat(MAX_PATH_BYTES + 1);
        assert_eq!(encode(cwd, &[long], None, false, None), None);
        assert_eq!(
            decode(&vec![b' '; MAX_MESSAGE_BYTES + 1]),
            Err(DecodeError::TooLarge)
        );
    }

    #[test]
    fn single_instance_forwards_files_or_new_tab_unless_new_window() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_str().unwrap().to_string();
        let files = vec!["a.txt".to_string(), folder];
        let plain = Launch::default();
        assert_eq!(
            forwarded_files(&files, plain),
            Some(vec!["a.txt".to_string()]),
            "a folder is left out"
        );
        let new_window = Launch {
            new_window: true,
            ..plain
        };
        assert_eq!(forwarded_files(&files, new_window), None, "--new-window");
        assert_eq!(forwarded_files(&[], plain), None, "a bare launch");
        let new_tab = Launch {
            new_tab: true,
            ..plain
        };
        assert_eq!(forwarded_files(&[], new_tab), Some(vec![]), "--new");
        assert_eq!(forwarded_files(&files[1..], plain), None, "only a folder");
    }

    /// With the setting "Open files in the running window" off, every
    /// launch keeps its own window (T0135).
    #[test]
    fn single_instance_setting_off_is_not_forwarded() {
        let off = Launch {
            setting_off: true,
            ..Launch::default()
        };
        assert_eq!(forwarded_files(&["a.txt".to_string()], off), None);
        let with_new_tab = Launch {
            new_tab: true,
            ..off
        };
        assert_eq!(forwarded_files(&[], with_new_tab), None);
    }

    /// A launch from a terminal (a shell, or `$EDITOR` for git) keeps its
    /// own window, files or not, `--new` or not.
    #[test]
    fn single_instance_launch_from_a_terminal_is_not_forwarded() {
        let terminal = Launch {
            from_terminal: true,
            ..Launch::default()
        };
        let files = vec!["COMMIT_EDITMSG".to_string()];
        assert_eq!(forwarded_files(&files, terminal), None);
        let with_new_tab = Launch {
            new_tab: true,
            ..terminal
        };
        assert_eq!(forwarded_files(&files, with_new_tab), None);
    }

    #[test]
    fn single_instance_default_session_is_no_session() {
        assert_eq!(named_session(None), None);
        assert_eq!(named_session(Some("default")), None);
        assert_eq!(named_session(Some("work")), Some("work"));
    }

    #[test]
    fn single_instance_sids_match_only_when_both_known_and_equal() {
        let sid = || Some(vec![1, 5, 0, 0, 0, 0, 0, 5, 21]);
        assert!(sids_match(sid(), sid()));
        assert!(!sids_match(sid(), Some(vec![1, 5, 0, 0, 0, 0, 0, 5, 18])));
        assert!(!sids_match(sid(), None), "the server's user is unknown");
        assert!(!sids_match(None, sid()), "ours is unknown");
        assert!(!sids_match(None, None));
        assert!(
            !sids_match(Some(vec![]), Some(vec![])),
            "empty is not a SID"
        );
    }

    #[test]
    fn single_instance_endpoint_key_is_per_session() {
        assert_eq!(endpoint_key(None), "main");
        let work = endpoint_key(Some("work"));
        assert!(work.starts_with("s-") && work.len() == 18, "{work}");
        assert_eq!(work, endpoint_key(Some("work")));
        assert_ne!(work, endpoint_key(Some("default")));
    }

    #[cfg(unix)]
    mod unix_endpoint {
        use super::super::*;
        use std::os::unix::fs::PermissionsExt;
        use std::sync::mpsc;

        fn private_dir() -> (tempfile::TempDir, std::path::PathBuf) {
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path().join("ferrispad");
            (tmp, dir)
        }

        #[test]
        fn single_instance_dir_is_private() {
            let (_tmp, dir) = private_dir();
            let path = endpoint_in(&dir, None).expect("a private directory");
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
            assert_eq!(path, dir.join("main.sock"));

            // A directory others can enter is refused, not repaired.
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(endpoint_in(&dir, None), None);

            // So is a symlink in its place.
            let (_tmp2, link) = private_dir();
            std::os::unix::fs::symlink(_tmp.path(), &link).unwrap();
            assert_eq!(endpoint_in(&link, None), None);
        }

        #[test]
        fn single_instance_private_means_owner_only() {
            assert!(is_private(1000, 0o40700, 1000));
            assert!(!is_private(1001, 0o40700, 1000), "another owner");
            assert!(!is_private(1000, 0o40750, 1000), "group access");
            assert!(!is_private(1000, 0o40701, 1000), "other access");
        }

        #[test]
        fn single_instance_second_listener_is_refused_and_stale_is_replaced() {
            let (_tmp, dir) = private_dir();
            let path = endpoint_in(&dir, None).unwrap();
            let first = listen(&path).expect("the first listener binds");
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
            let second = listen(&path);
            assert_eq!(
                second.err().map(|e| e.kind()),
                Some(std::io::ErrorKind::AddrInUse)
            );

            // A crashed instance leaves its socket file behind.
            drop(first);
            assert!(path.exists());
            assert_eq!(forward(&path, b"{}"), Forward::NoServer);
            let replaced = listen(&path).expect("a stale socket is replaced");
            replaced.cleanup().remove();
            assert!(!path.exists());
        }

        /// A client that sends a byte now and then, never finishing, must
        /// not hold the listener: it is dropped at the connection's
        /// deadline, and the next launch is served.
        #[test]
        fn single_instance_trickling_client_is_dropped_at_the_deadline() {
            use std::io::Write;
            use std::time::{Duration, Instant};
            let (_tmp, dir) = private_dir();
            let path = endpoint_in(&dir, None).unwrap();
            listen(&path)
                .unwrap()
                .serve_with(|_| true, Duration::from_millis(300));

            let trickle_path = path.clone();
            let trickler = std::thread::spawn(move || {
                let mut stream = std::os::unix::net::UnixStream::connect(trickle_path).unwrap();
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(4) {
                    if stream.write_all(b" ").is_err() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            });
            std::thread::sleep(Duration::from_millis(100));

            let files = vec!["a.txt".to_string()];
            let message = encode(std::path::Path::new("/w"), &files, None, false, None).unwrap();
            let start = Instant::now();
            assert_eq!(forward(&path, &message), Forward::Sent);
            assert!(
                start.elapsed() < Duration::from_secs(1),
                "{:?}",
                start.elapsed()
            );
            trickler.join().unwrap();
        }

        #[test]
        fn single_instance_peer_and_socket_owner_are_this_user() {
            let (a, _b) = std::os::unix::net::UnixStream::pair().unwrap();
            assert_eq!(peer_uid(&a).unwrap(), nix::unistd::geteuid().as_raw());

            let (_tmp, dir) = private_dir();
            let path = endpoint_in(&dir, None).unwrap();
            assert!(!is_own_socket(&path), "nothing there yet");
            let _listener = listen(&path).unwrap();
            assert!(is_own_socket(&path));
            let file = dir.join("plain");
            std::fs::write(&file, b"").unwrap();
            assert!(!is_own_socket(&file), "a regular file is not a socket");
            assert_eq!(forward(&file, b"{}"), Forward::NoServer);
        }

        #[test]
        fn single_instance_accept_errors_back_off_then_stop() {
            use std::time::Duration;
            let pauses: Vec<_> = (1..=6).map(accept_backoff).collect();
            assert_eq!(
                pauses,
                [100, 200, 400, 800, 1600]
                    .map(|ms| Some(Duration::from_millis(ms)))
                    .into_iter()
                    .chain([None])
                    .collect::<Vec<_>>()
            );
            assert_eq!(accept_backoff(0), None, "no error, no pause");
        }

        /// T0135: a listener stopped at run time removes its socket and
        /// answers no launch; started again, it serves as before.
        #[test]
        fn single_instance_listener_stops_and_restarts_in_process() {
            let (_tmp, dir) = private_dir();
            let path = endpoint_in(&dir, None).unwrap();
            let files = vec!["a.txt".to_string()];
            let message = encode(std::path::Path::new("/w"), &files, None, false, None).unwrap();

            let server = listen(&path).unwrap().serve(|_| true);
            assert_eq!(forward(&path, &message), Forward::Sent);
            assert_eq!(server.path(), path.as_path());

            server.stop();
            assert!(!path.exists(), "the socket is removed on stop");
            assert_eq!(forward(&path, &message), Forward::NoServer);

            let server = listen(&path).unwrap().serve(|_| true);
            assert!(path.exists(), "the socket is back");
            assert_eq!(forward(&path, &message), Forward::Sent);
            server.stop();
        }

        #[test]
        fn single_instance_request_reaches_the_handler() {
            let (_tmp, dir) = private_dir();
            let path = endpoint_in(&dir, None).unwrap();
            let (tx, rx) = mpsc::channel();
            listen(&path).unwrap().serve(move |request| {
                let take = request.session.is_none();
                tx.send(request).unwrap();
                take
            });

            let files = vec!["a.txt".to_string()];
            let cwd = std::path::Path::new("/w");
            let message = encode(cwd, &files, Some(3), true, None).unwrap();
            assert_eq!(forward(&path, &message), Forward::Sent);
            let got = rx.recv().unwrap();
            assert_eq!(got.files, vec!["/w/a.txt".to_string()]);
            assert_eq!((got.line, got.new_tab), (Some(3), true));

            let message = encode(cwd, &files, None, false, Some("work")).unwrap();
            assert_eq!(forward(&path, &message), Forward::Declined);
            assert_eq!(rx.recv().unwrap().session.as_deref(), Some("work"));

            // A malformed message gets no answer, and the listener lives on.
            assert_eq!(forward(&path, b"not json"), Forward::NoServer);
            let message = encode(cwd, &files, None, false, None).unwrap();
            assert_eq!(forward(&path, &message), Forward::Sent);
        }
    }
}
