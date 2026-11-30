//! The Windows endpoint (T0136): a named pipe only the current user can
//! open.
//!
//! - **The name** carries a hash of the user's SID and the session key, so
//!   each user and session has its own.
//! - **The DACL** grants access to the current user's SID alone, and the
//!   first instance is created with `FILE_FLAG_FIRST_PIPE_INSTANCE`, so a
//!   second listener on the name fails.
//! - **Squatting:** pipe names are shared by every user on the machine, so
//!   another user could create ours first. Before sending anything, the
//!   client checks that the server process runs as the same user. It opens
//!   the pipe at the identification level only, so the server can never
//!   impersonate it.
//! - **Remote clients** are refused (`PIPE_REJECT_REMOTE_CLIENTS`).
//! - **Framing:** a message travels as a 4-byte little-endian length, then
//!   the bytes; the answer is one byte.

use super::{ACCEPTED, DECLINED, Forward, MAX_MESSAGE_BYTES, OpenRequest, decode, endpoint_key};
use std::ffi::c_void;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use windows::Win32::Foundation::{
    BOOL, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetLengthSid, GetTokenInformation, IsValidSid, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES,
    TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
};
use windows::Win32::System::IO::CancelSynchronousIo;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
    PIPE_WAIT, WaitNamedPipeW,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use windows::core::{PCWSTR, PWSTR};

/// How long the client waits for a busy pipe and for the answer.
const IO_TIMEOUT: Duration = Duration::from_secs(2);
/// A SID is at most 68 bytes; a `TOKEN_USER` with one is well under this.
const MAX_TOKEN_USER_BYTES: u32 = 1024;

/// Where a launch finds the running instance: a pipe name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    name: String,
}

impl Endpoint {
    fn wide(&self) -> Vec<u16> {
        std::ffi::OsStr::new(&self.name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }
}

/// The current user's SID, as bytes.
fn current_user_sid() -> Option<Vec<u8>> {
    // SAFETY: GetCurrentProcess returns a pseudo-handle that needs no
    // closing and is valid for the whole process.
    let process = unsafe { GetCurrentProcess() };
    token_user_sid(process)
}

/// The user SID of the process `pid` runs as.
fn process_user_sid(pid: u32) -> Option<Vec<u8>> {
    // SAFETY: OpenProcess has no memory preconditions; a failure is an Err.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, BOOL(0), pid) }.ok()?;
    // SAFETY: the handle was just opened and is owned here alone.
    let process = unsafe { OwnedHandle::from_raw_handle(process.0) };
    token_user_sid(HANDLE(process.as_raw_handle()))
}

/// The user SID in a process's token, copied out as bytes.
fn token_user_sid(process: HANDLE) -> Option<Vec<u8>> {
    let mut token = HANDLE::default();
    // SAFETY: `token` is a valid out pointer; a failure is an Err.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    // SAFETY: the token handle was just opened and is owned here alone.
    let token = unsafe { OwnedHandle::from_raw_handle(token.0) };
    let token = HANDLE(token.as_raw_handle());

    let mut len = 0u32;
    // SAFETY: a size query: no buffer, `len` receives the needed size.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut len) };
    if len == 0 || len > MAX_TOKEN_USER_BYTES {
        return None;
    }
    // u64 elements: the buffer is aligned for TOKEN_USER.
    let mut buffer = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: the buffer holds at least `len` bytes.
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast::<c_void>()),
            len,
            &mut len,
        )
    }
    .ok()?;
    // SAFETY: GetTokenInformation filled the buffer with a TOKEN_USER,
    // whose SID points into the same buffer, alive until the copy below.
    unsafe {
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let sid = user.User.Sid;
        if !IsValidSid(sid).as_bool() {
            return None;
        }
        let n = GetLengthSid(sid) as usize;
        Some(std::slice::from_raw_parts(sid.0.cast::<u8>(), n).to_vec())
    }
}

/// The current user's SID as a string (`S-1-5-21-…`), for the DACL.
fn current_user_sid_string() -> Option<String> {
    let sid = current_user_sid()?;
    // A SID is read as 32-bit words: copy it into a u32-aligned buffer.
    let mut words = vec![0u32; sid.len().div_ceil(4)];
    // SAFETY: `words` holds at least `sid.len()` bytes; the two buffers
    // do not overlap.
    unsafe {
        std::ptr::copy_nonoverlapping(sid.as_ptr(), words.as_mut_ptr().cast::<u8>(), sid.len());
    }
    let mut text = PWSTR::null();
    // SAFETY: `words` holds a valid SID (checked when it was copied), now
    // aligned; on success `text` is a LocalAlloc'd, NUL-terminated string
    // freed below.
    unsafe {
        ConvertSidToStringSidW(PSID(words.as_mut_ptr().cast()), &mut text).ok()?;
        let string = text.to_string().ok();
        let _ = LocalFree(HLOCAL(text.0.cast()));
        string
    }
}

/// The pipe for a launch's session: `\\.\pipe\ferrispad-<user>-<key>`,
/// `<user>` a hash of the user's SID. `None` when the SID cannot be read.
pub fn endpoint(session: Option<&str>) -> Option<Endpoint> {
    use sha2::{Digest, Sha256};
    let sid = current_user_sid()?;
    let digest = Sha256::digest(&sid);
    let user: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    Some(Endpoint {
        name: format!(r"\\.\pipe\ferrispad-{user}-{}", endpoint_key(session)),
    })
}

/// Open the pipe at the identification level: the server may learn who we
/// are, never act as us. A busy pipe is waited for, once.
fn open_pipe(endpoint: &Endpoint) -> io::Result<File> {
    let open = || {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(&endpoint.name)
    };
    match open() {
        Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {
            let wide = endpoint.wide();
            // SAFETY: `wide` is a NUL-terminated UTF-16 name.
            let ready =
                unsafe { WaitNamedPipeW(PCWSTR(wide.as_ptr()), IO_TIMEOUT.as_millis() as u32) };
            if ready.as_bool() { open() } else { Err(e) }
        }
        other => other,
    }
}

/// Whether this launch comes from a console (T0136): cmd, PowerShell, Git
/// Bash, or a console program that started it, such as git running its
/// `core.editor`. Such a launch opens its own window and never forwards,
/// as on Linux (the user's decision, 2026-11-30), so a caller that waits
/// for the editor waits. A GUI-subsystem release build has no terminal on
/// its standard handles, so `IsTerminal` cannot tell (found in the winvm
/// VM: git's commit was forwarded and aborted on an empty message). This
/// asks for the parent's console instead: `AttachConsole` succeeds when
/// the parent has one, and is undone at once (`FreeConsole`, the standard
/// handles put back), so no console stays attached and nothing shows.
///
/// Fails toward not forwarding: only "the parent has no console"
/// (`ERROR_INVALID_HANDLE`: Explorer, a shortcut) lets the launch
/// forward. "Already attached" (`ERROR_ACCESS_DENIED`), a parent that is
/// gone, or any other error keep a window of its own.
///
/// It swaps the process-global standard handles for a moment, so it must
/// run before any thread starts: it does, from `single_instance_forward`
/// at the top of `main` (`--mcp-server` exits before that).
///
/// While attached, a Ctrl+C in the parent's console would reach this
/// process too. That window is a few calls long, and it is left so:
/// `SetConsoleCtrlHandler(NULL, TRUE)` would be inherited by child
/// processes, the terminal panel's shells among them, and break their
/// Ctrl+C.
pub fn launched_from_console() -> bool {
    use windows::Win32::Foundation::{ERROR_INVALID_HANDLE, HANDLE};
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, FreeConsole, GetStdHandle, STD_ERROR_HANDLE,
        STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
    };
    use windows::core::HRESULT;

    let std = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];
    // SAFETY: reads this process's standard handles; none is `None`.
    let saved: [HANDLE; 3] = std.map(|s| unsafe { GetStdHandle(s) }.unwrap_or_default());
    // SAFETY: no memory preconditions; the result is checked below.
    match unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } {
        Ok(()) => {
            // SAFETY: detaches the console attached just above, and puts
            // back the standard handles saved before it.
            unsafe {
                let _ = FreeConsole();
                for (s, h) in std.iter().zip(saved) {
                    let _ = SetStdHandle(*s, h);
                }
            }
            true
        }
        Err(e) => e.code() != HRESULT::from_win32(ERROR_INVALID_HANDLE.0),
    }
}

/// Send a message to the instance listening on `endpoint`.
pub fn forward(endpoint: &Endpoint, message: &[u8]) -> Forward {
    let Ok(pipe) = open_pipe(endpoint) else {
        return Forward::NoServer;
    };
    let mut server_pid = 0u32;
    // SAFETY: `pipe` is an open pipe handle; `server_pid` a valid out pointer.
    let known =
        unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut server_pid) };
    if known.is_err() || !super::sids_match(current_user_sid(), process_user_sid(server_pid)) {
        eprintln!("[single-instance] the pipe's server is not this user's: not forwarded");
        return Forward::NoServer;
    }
    // Let the running instance bring its window to the front: Windows
    // allows that only to the process that has the foreground, or one it
    // names. Failing only means the window may stay behind.
    // SAFETY: no memory preconditions.
    let _ = unsafe { AllowSetForegroundWindow(server_pid) };

    // The exchange runs on a helper thread, so a server that stalls costs
    // this launch at most IO_TIMEOUT.
    let message = message.to_vec();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut pipe = pipe;
        let answer = (|| -> io::Result<u8> {
            let len = u32::try_from(message.len()).map_err(io::Error::other)?;
            pipe.write_all(&len.to_le_bytes())?;
            pipe.write_all(&message)?;
            let mut byte = [0u8; 1];
            pipe.read_exact(&mut byte)?;
            Ok(byte[0])
        })();
        let _ = tx.send(answer);
    });
    match rx.recv_timeout(IO_TIMEOUT) {
        Ok(Ok(ACCEPTED)) => Forward::Sent,
        Ok(Ok(DECLINED)) => Forward::Declined,
        _ => Forward::NoServer,
    }
}

/// A security descriptor from SDDL, freed on drop.
struct SecurityDescriptor(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor is an immutable LocalAlloc'd block, only read by
// CreateNamedPipeW; moving it to the listener thread is sound.
unsafe impl Send for SecurityDescriptor {}

impl SecurityDescriptor {
    /// A protected DACL with one entry: full access for the current user.
    fn current_user_only() -> io::Result<Self> {
        let sid = current_user_sid_string()
            .ok_or_else(|| io::Error::other("cannot read the current user's SID"))?;
        let sddl: Vec<u16> = format!("D:P(A;;GA;;;{sid})")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `sddl` is NUL-terminated; on success `descriptor` is a
        // LocalAlloc'd block, freed in Drop.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .map_err(io::Error::other)?;
        Ok(Self(descriptor))
    }
}

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        // SAFETY: the block came from LocalAlloc and is freed once.
        unsafe {
            let _ = LocalFree(HLOCAL(self.0.0));
        }
    }
}

/// One instance of the pipe, created with the current-user DACL. The
/// first one of a listener also claims the name.
fn create_instance(
    endpoint: &Endpoint,
    descriptor: &SecurityDescriptor,
    first: bool,
) -> io::Result<OwnedHandle> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0.0,
        bInheritHandle: BOOL(0),
    };
    let mut open_mode = PIPE_ACCESS_DUPLEX;
    if first {
        open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    let wide = endpoint.wide();
    // SAFETY: `wide` is NUL-terminated; `attributes` and the descriptor it
    // points to outlive the call.
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(wide.as_ptr()),
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            4096,
            MAX_MESSAGE_BYTES as u32 + 4,
            0,
            Some(&attributes),
        )
    };
    if handle.is_invalid() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a valid handle, just created and owned here alone.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

/// Cancel the blocked read of a reader thread whose deadline passed, so a
/// client that connects and never writes does not keep a thread and a pipe
/// instance alive. The read is synchronous: `CancelSynchronousIo` aborts
/// it. A cancel that lands between two reads finds nothing to abort, so it
/// is repeated until the reader reports back, a few times at most.
fn cancel_read(
    reader: &std::thread::JoinHandle<()>,
    reported: &mpsc::Receiver<io::Result<Vec<u8>>>,
) {
    for _ in 0..10 {
        // SAFETY: the reader thread is alive until it reports back and is
        // told the answer (it waits on a channel this function's caller
        // still holds), so its handle is valid; the call only cancels.
        let _ = unsafe { CancelSynchronousIo(HANDLE(reader.as_raw_handle())) };
        if reported.recv_timeout(Duration::from_millis(50)).is_ok() {
            return;
        }
    }
    eprintln!("[single-instance] a reader did not stop after its deadline");
}

/// A claimed pipe name, not yet serving.
pub struct Listener {
    endpoint: Endpoint,
    descriptor: SecurityDescriptor,
    first: OwnedHandle,
}

/// Claim the pipe name. Another listener on it, alive or another user's,
/// keeps it: a pipe that opens is left alone (`AddrInUse`), and
/// `FILE_FLAG_FIRST_PIPE_INSTANCE` refuses a name that exists. Both, since
/// Wine does not honour the flag, and a second server on one name would
/// split the launches between two windows. A crashed instance leaves
/// nothing behind: its pipe goes with its last handle.
pub fn listen(endpoint: &Endpoint) -> io::Result<Listener> {
    if open_pipe(endpoint).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AddrInUse,
            "another instance listens on this pipe",
        ));
    }
    let descriptor = SecurityDescriptor::current_user_only()?;
    let first = create_instance(endpoint, &descriptor, true)?;
    Ok(Listener {
        endpoint: endpoint.clone(),
        descriptor,
        first,
    })
}

/// Nothing to check before a start at run time: the pipe's DACL is set
/// when it is created (T0135).
pub fn prepare(_endpoint: &Endpoint) -> io::Result<()> {
    Ok(())
}

/// A listener serving on its thread (T0135): it runs until
/// [`Server::stop`], which a setting switched off at run time calls.
pub struct Server {
    endpoint: Endpoint,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Server {
    /// Stop serving, cleanly: raise the stop flag, wake the thread's
    /// blocking `ConnectNamedPipe` by opening our own pipe as a client,
    /// wait for the thread to end (a request in progress finishes first,
    /// within its deadline), then close. The pipe goes with its last
    /// instance handle. No timer and no polling. If even the wake-up
    /// cannot open the pipe, the thread is left blocked and not waited for.
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The open waits at most IO_TIMEOUT for a busy pipe.
        let wake = open_pipe(&self.endpoint);
        if wake.is_ok()
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
        drop(wake);
    }
}

/// Read one framed message: a length within the bound, then the bytes.
fn read_message(pipe: &mut File) -> io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    pipe.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_MESSAGE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too large",
        ));
    }
    let mut bytes = vec![0u8; len];
    pipe.read_exact(&mut bytes)?;
    Ok(bytes)
}

impl Listener {
    /// Let a listener that never served go: its pipe closes with it.
    pub fn discard(self) {}

    /// Serve on a thread of its own: each valid request goes to `handle`,
    /// whose answer goes back to the sender. The thread blocks in
    /// `ConnectNamedPipe` between launches. The next pipe instance is
    /// created before a request is read, so launches that arrive together
    /// all find one.
    pub fn serve<F>(self, handle: F) -> Server
    where
        F: FnMut(OpenRequest) -> bool + Send + 'static,
    {
        self.serve_with(handle, IO_TIMEOUT)
    }

    /// [`Self::serve`] with a given per-connection deadline (tests use a
    /// short one).
    ///
    /// A synchronous pipe read has no timeout, so each exchange runs on a
    /// thread of its own, and the listener waits for its request at most
    /// `deadline`. A client that stalls or trickles keeps only its own
    /// thread, until it disconnects; the listener goes on to the next.
    pub fn serve_with<F>(self, mut handle: F, deadline: Duration) -> Server
    where
        F: FnMut(OpenRequest) -> bool + Send + 'static,
    {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let server_endpoint = self.endpoint.clone();
        let thread = std::thread::spawn(move || {
            let Listener {
                endpoint,
                descriptor,
                first,
            } = self;
            let ours = current_user_sid();
            let mut current = first;
            let mut failures = 0;
            loop {
                // SAFETY: `current` is an open pipe instance handle.
                let connected = unsafe { ConnectNamedPipe(HANDLE(current.as_raw_handle()), None) };
                // [`Server::stop`] sets the flag, then opens the pipe to
                // wake this call: that client is not a launch.
                if stopping.load(Ordering::SeqCst) {
                    return;
                }
                // The next instance, retried with the same back-off as a
                // connect error: one failure must not end the listener.
                let next = loop {
                    match create_instance(&endpoint, &descriptor, false) {
                        Ok(next) => break Some(next),
                        Err(e) => {
                            failures += 1;
                            let Some(pause) = super::accept_backoff(failures) else {
                                eprintln!(
                                    "[single-instance] no further pipe instance ({e}): stopped"
                                );
                                break None;
                            };
                            std::thread::sleep(pause);
                        }
                    }
                };
                let Some(next) = next else {
                    return;
                };
                // A stop raised while the next instance was being created
                // (during its back-off, say): return now, dropping `next`.
                // Otherwise that instance would sit orphaned in
                // ConnectNamedPipe, holding the name, and a later restart's
                // probe would take our own orphan for a live instance. Not
                // tested: CreateNamedPipeW cannot be made to fail on demand.
                if stopping.load(Ordering::SeqCst) {
                    return;
                }
                let pipe = std::mem::replace(&mut current, next);
                if let Err(e) = connected
                    && e.code() != ERROR_PIPE_CONNECTED.to_hresult()
                {
                    failures += 1;
                    let Some(pause) = super::accept_backoff(failures) else {
                        eprintln!("[single-instance] connect keeps failing ({e}): stopped");
                        return;
                    };
                    std::thread::sleep(pause);
                    continue;
                }
                failures = 0;

                // The DACL already keeps other users out; this holds even
                // if it did not.
                let mut client_pid = 0u32;
                // SAFETY: `pipe` is a connected pipe instance; `client_pid`
                // a valid out pointer.
                let known = unsafe {
                    GetNamedPipeClientProcessId(HANDLE(pipe.as_raw_handle()), &mut client_pid)
                };
                if known.is_err() || !super::sids_match(ours.clone(), process_user_sid(client_pid))
                {
                    eprintln!("[single-instance] refused a connection from another user");
                    continue;
                }

                let (request_tx, request_rx) = mpsc::channel();
                let (answer_tx, answer_rx) = mpsc::channel::<u8>();
                let reader = std::thread::spawn(move || {
                    let mut pipe = File::from(pipe);
                    let _ = request_tx.send(read_message(&mut pipe));
                    if let Ok(answer) = answer_rx.recv() {
                        // Wait for the client to read the answer before
                        // the instance closes (FlushFileBuffers).
                        let _ = pipe.write_all(&[answer]).and_then(|()| pipe.sync_all());
                    }
                });
                let received = request_rx.recv_timeout(deadline);
                if received.is_err() {
                    cancel_read(&reader, &request_rx);
                }
                let bytes = match received {
                    Ok(Ok(bytes)) => bytes,
                    // `listen`'s liveness probe opens and closes.
                    Ok(Err(e)) if e.kind() == io::ErrorKind::UnexpectedEof => continue,
                    Ok(Err(e)) => {
                        eprintln!("[single-instance] read failed: {e}");
                        continue;
                    }
                    Err(_) => {
                        eprintln!("[single-instance] the connection's deadline passed");
                        continue;
                    }
                };
                let answer = match decode(&bytes) {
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
                let _ = answer_tx.send(answer);
            }
        });
        Server {
            endpoint: server_endpoint,
            stop,
            thread: Some(thread),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::encode;
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A pipe name of this test's own, so tests never meet each other or a
    /// running FerrisPad.
    fn test_endpoint() -> Endpoint {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        endpoint(Some(&format!("test-{}-{n}", std::process::id()))).expect("a SID")
    }

    #[test]
    fn single_instance_pipe_name_is_per_user_and_session() {
        let main = endpoint(None).unwrap();
        assert!(main.name.starts_with(r"\\.\pipe\ferrispad-"), "{main:?}");
        assert!(main.name.ends_with("-main"), "{main:?}");
        assert_ne!(main, endpoint(Some("work")).unwrap());
    }

    #[test]
    fn single_instance_pipe_second_listener_is_refused() {
        let at = test_endpoint();
        let _first = listen(&at).expect("the first listener claims the name");
        assert!(listen(&at).is_err(), "FILE_FLAG_FIRST_PIPE_INSTANCE");
    }

    /// The flag alone, without `listen`'s probe: a second first instance on
    /// a name that exists is refused.
    #[test]
    fn single_instance_pipe_first_instance_flag_refuses_a_second() {
        let at = test_endpoint();
        let descriptor = SecurityDescriptor::current_user_only().unwrap();
        let _first = create_instance(&at, &descriptor, true).unwrap();
        assert!(create_instance(&at, &descriptor, true).is_err());
    }

    #[test]
    fn single_instance_pipe_request_reaches_the_handler() {
        let at = test_endpoint();
        assert_eq!(forward(&at, b"{}"), Forward::NoServer, "nothing listens");
        let (tx, rx) = mpsc::channel();
        listen(&at).unwrap().serve(move |request| {
            let take = request.session.is_none();
            tx.send(request).unwrap();
            take
        });
        let cwd = std::path::Path::new(r"C:\work");
        let files = vec!["a.txt".to_string()];
        let message = encode(cwd, &files, Some(3), false, None).unwrap();
        assert_eq!(forward(&at, &message), Forward::Sent);
        let got = rx.recv().unwrap();
        assert_eq!(got.files, vec![r"C:\work\a.txt".to_string()]);
        assert_eq!(got.line, Some(3));

        let message = encode(cwd, &files, None, false, Some("work")).unwrap();
        assert_eq!(forward(&at, &message), Forward::Declined);
        rx.recv().unwrap();

        // An oversized frame is dropped without an answer; the listener
        // serves the next launch.
        let mut raw = open_pipe(&at).unwrap();
        raw.write_all(&(MAX_MESSAGE_BYTES as u32 + 1).to_le_bytes())
            .unwrap();
        let mut byte = [0u8; 1];
        assert!(raw.read_exact(&mut byte).is_err());
        let message = encode(cwd, &files, None, false, None).unwrap();
        assert_eq!(forward(&at, &message), Forward::Sent);
    }

    /// A client that sends its frame a byte at a time, never finishing,
    /// does not hold the listener: the next launch is served.
    #[test]
    fn single_instance_pipe_trickling_client_does_not_hold_the_listener() {
        use std::time::Instant;
        let at = test_endpoint();
        listen(&at)
            .unwrap()
            .serve_with(|_| true, Duration::from_millis(300));
        let mut trickler = open_pipe(&at).unwrap();
        // A valid length, then the bytes one at a time.
        trickler.write_all(&1000u32.to_le_bytes()).unwrap();
        let trickle = std::thread::spawn(move || {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(3) {
                if trickler.write_all(&[1]).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        std::thread::sleep(Duration::from_millis(100));
        let cwd = std::path::Path::new(r"C:\work");
        let message = encode(cwd, &["a.txt".to_string()], None, false, None).unwrap();
        let start = Instant::now();
        assert_eq!(forward(&at, &message), Forward::Sent);
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "{:?}",
            start.elapsed()
        );
        trickle.join().unwrap();
    }

    /// A client that connects and never writes is cut off at the deadline:
    /// its read on the pipe ends, so it keeps no thread or pipe instance
    /// alive on the listener's side.
    #[test]
    fn single_instance_pipe_silent_client_is_cut_off_at_the_deadline() {
        let at = test_endpoint();
        listen(&at)
            .unwrap()
            .serve_with(|_| true, Duration::from_millis(300));
        let mut silent = open_pipe(&at).unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut byte = [0u8; 1];
            let _ = tx.send(silent.read(&mut byte).map(|n| n == 0));
        });
        // Without the cancel this read would block until the test process
        // ends: wait for it with a bound instead of joining it.
        let ended = rx.recv_timeout(Duration::from_secs(5));
        assert!(
            matches!(ended, Ok(Ok(true)) | Ok(Err(_))),
            "the silent client's pipe stayed open: {ended:?}"
        );
        let cwd = std::path::Path::new(r"C:\work");
        let message = encode(cwd, &["a.txt".to_string()], None, false, None).unwrap();
        assert_eq!(forward(&at, &message), Forward::Sent);
    }

    /// T0135 on Windows: a listener stopped at run time answers no launch,
    /// and its pipe name can be claimed again; started again, it serves.
    #[test]
    fn single_instance_pipe_stops_and_restarts_in_process() {
        let at = test_endpoint();
        let cwd = std::path::Path::new(r"C:\work");
        let message = encode(cwd, &["a.txt".to_string()], None, false, None).unwrap();

        let server = listen(&at).unwrap().serve(|_| true);
        assert_eq!(forward(&at, &message), Forward::Sent);
        server.stop();
        assert_eq!(forward(&at, &message), Forward::NoServer, "stopped");

        let server = listen(&at).expect("the name is free again").serve(|_| true);
        assert_eq!(forward(&at, &message), Forward::Sent, "restarted");
        server.stop();
    }

    #[test]
    fn single_instance_pipe_server_is_this_user() {
        let ours = current_user_sid();
        assert!(ours.is_some());
        assert!(super::super::sids_match(
            ours,
            process_user_sid(std::process::id())
        ));
        assert!(current_user_sid_string().unwrap().starts_with("S-1-"));
    }
}
