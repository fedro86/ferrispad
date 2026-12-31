//! MCP (Model Context Protocol) server for editor integration.
//!
//! Provides two modes:
//! 1. **TCP server** (runs in GUI mode): Background thread accepting MCP requests
//!    and dispatching them to the main thread via `Message::McpRequest`.
//! 2. **Bridge mode** (`--mcp-server`): Stdin/stdout ↔ TCP bridge for Claude Code.
//! 3. **Hook mode** (`--mcp-hook`): hands one event of Claude Code's hooks, an
//!    edit, to the running FerrisPad (T0263).

pub mod protocol;
pub mod tools;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use fltk::app::Sender;

use super::domain::messages::Message;

/// Port file location: `~/.config/ferrispad/mcp-port`
pub(crate) fn port_file_path() -> Option<std::path::PathBuf> {
    dirs::config_dir().map(|d| d.join("ferrispad").join("mcp-port"))
}

/// Shared response channels: request_id → SyncSender<String>
pub type McpResponses = Arc<Mutex<HashMap<u64, std::sync::mpsc::SyncSender<String>>>>;

/// Global request ID counter
static NEXT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);

/// How long a new connection has, in total, to send its first line, the
/// token, before it is closed. It is a deadline for the whole line, not a
/// timeout per read: a client that trickles bytes is dropped as surely as a
/// silent one. It also bounds how long an unauthenticated connection keeps
/// one of the [`MAX_CLIENTS`] places.
const AUTH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// The longest first line read before a connection is closed: the token line
/// is about 80 bytes.
const AUTH_LINE_MAX: u64 = 256;

/// The most connections served at the same time, each on a thread of its
/// own; one more is closed at once. An agent's bridge keeps its connection
/// for the whole session, and its hooks connect meanwhile (T0263).
const MAX_CLIENTS: usize = 16;

/// How long a hook waits for FerrisPad: to connect, and for the answer. The
/// agent waits for the hook, and a FerrisPad with a dialog open does not
/// answer.
const HOOK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// This instance's port and token, as written to the port file: exit removes
/// the file only while it still holds them.
static PORT_FILE_OWNER: std::sync::OnceLock<(u16, String)> = std::sync::OnceLock::new();

/// Start the MCP TCP server in a background thread.
/// Returns the allocated port and the response channel map, or None if binding fails.
///
/// Only the user's own bridge (`--mcp-server`) can use it: a token made for
/// this launch is written with the port to an owner-only port file, and a
/// connection whose first line does not carry it is closed before anything
/// is read as a request. Without a token or a port file, no server runs.
pub fn start_tcp_server(sender: Sender<Message>) -> Option<(u16, McpResponses)> {
    let Some(token) = new_token() else {
        eprintln!("[mcp] No random source for the connection token; MCP is off");
        return None;
    };
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[mcp] Failed to start TCP server: {}", e);
            return None;
        }
    };
    let port = listener.local_addr().ok()?.port();

    let path = port_file_path()?;
    if let Err(e) = write_port_file(&path, port, &token) {
        eprintln!(
            "[mcp] Failed to write {}: {}; MCP is off",
            path.display(),
            e
        );
        return None;
    }
    let _ = PORT_FILE_OWNER.set((port, token.clone()));

    let responses: McpResponses = Arc::new(Mutex::new(HashMap::new()));
    let responses_clone = responses.clone();

    std::thread::spawn(move || {
        accept_clients(&listener, &token, &responses_clone, move |call: McpCall| {
            sender.send(Message::McpRequest {
                request_id: call.request_id,
                json_rpc_id: call.json_rpc_id,
                method: call.method,
                params: call.params,
            })
        });
    });

    Some((port, responses))
}

/// A token for this launch: 32 random bytes from the OS, as 64 hex digits.
fn new_token() -> Option<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(hex::encode(bytes))
}

/// Write `<port>\n<token>\n` to `path`, readable by the owner only. Any
/// previous file is removed first and the new one is created exclusively,
/// so an old file's permissions or a link left at `path` are never reused.
fn write_port_file(path: &std::path::Path, port: u16, token: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    // On Windows the file inherits the user profile's ACL (%APPDATA%).
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(format!("{port}\n{token}\n").as_bytes())?;
    file.flush()
}

/// The port and token of a port file's text, if it has both.
fn parse_port_file(text: &str) -> Option<(u16, String)> {
    let mut lines = text.lines();
    let port = lines.next()?.trim().parse::<u16>().ok()?;
    let token = lines.next()?.trim();
    (!token.is_empty()).then(|| (port, token.to_string()))
}

/// The first line the bridge sends: `{"auth":"<token>"}`.
fn auth_line(token: &str) -> String {
    let mut line = serde_json::json!({ "auth": token }).to_string();
    line.push('\n');
    line
}

/// Whether a connection's first `line` carries `token`. An empty token never
/// matches. The comparison takes the same time wherever the bytes differ.
fn authenticated(line: &str, token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(line.trim_end()) else {
        return false;
    };
    let Some(sent) = value.get("auth").and_then(|a| a.as_str()) else {
        return false;
    };
    constant_time_eq(sent.as_bytes(), token.as_bytes())
}

/// Byte equality without an early exit on the first difference.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// One JSON-RPC request read from a connection, for the main thread.
pub(crate) struct McpCall {
    pub request_id: u64,
    pub json_rpc_id: serde_json::Value,
    pub method: String,
    pub params: serde_json::Value,
}

/// Serve each connection to `listener` on a thread of its own, at most
/// [`MAX_CLIENTS`] at a time.
fn accept_clients(
    listener: &TcpListener,
    token: &str,
    responses: &McpResponses,
    dispatch: impl Fn(McpCall) + Clone + Send + 'static,
) {
    // One reference here, and one for each connection being served.
    let clients = Arc::new(());
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        if Arc::strong_count(&clients) > MAX_CLIENTS {
            continue;
        }
        let (client, token) = (clients.clone(), token.to_string());
        let (responses, dispatch) = (responses.clone(), dispatch.clone());
        // No thread to be had: the connection is closed, as above.
        let _ = std::thread::Builder::new().spawn(move || {
            let _client = client;
            serve_connection(stream, &token, &responses, &dispatch);
        });
    }
}

/// Serve one connection: read newline-delimited JSON, `dispatch` each
/// request, and write back the answer that arrives in `responses`.
///
/// The first line must be the token line ([`authenticated`]), read with a
/// time and size limit; otherwise the connection is closed and nothing is
/// dispatched. After it, a line that is not JSON closes the connection too.
fn serve_connection(
    stream: TcpStream,
    token: &str,
    responses: &McpResponses,
    dispatch: &dyn Fn(McpCall),
) {
    let reader_stream = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let mut writer = stream;
    let mut reader = BufReader::new(reader_stream);

    let deadline = std::time::Instant::now() + AUTH_TIMEOUT;
    match read_auth_line(&mut reader, deadline) {
        Some(first) if authenticated(&first, token) => {}
        _ => return,
    }
    if reader.get_ref().set_read_timeout(None).is_err() {
        return;
    }

    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };

        if line.trim().is_empty() {
            continue;
        }

        // Parse JSON-RPC envelope
        let parsed: serde_json::Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => break,
        };

        let method = parsed
            .get("method")
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_string();
        let id = parsed.get("id").cloned();
        let params = parsed
            .get("params")
            .cloned()
            .unwrap_or(serde_json::Value::Null);

        // Notifications (no id) don't need a response
        let Some(json_rpc_id) = id else {
            continue;
        };
        let request_id = NEXT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);

        // Create response channel
        let (tx, rx) = std::sync::mpsc::sync_channel::<String>(1);
        lock_responses(responses).insert(request_id, tx);

        dispatch(McpCall {
            request_id,
            json_rpc_id: json_rpc_id.clone(),
            method,
            params,
        });

        // Wait for response (timeout 10s)
        let response_body = match rx.recv_timeout(std::time::Duration::from_secs(10)) {
            Ok(r) => r,
            Err(_) => {
                lock_responses(responses).remove(&request_id);
                protocol::json_rpc_error(&json_rpc_id, -32000, "Request timed out")
            }
        };

        let mut out = response_body;
        out.push('\n');
        if writer.write_all(out.as_bytes()).is_err() {
            break;
        }
        let _ = writer.flush();
    }
}

/// A connection's first line, ending in `\n`, read before `deadline` and
/// within [`AUTH_LINE_MAX`] bytes; `None` when the time or the size runs out,
/// the peer closes, or the line is not UTF-8. Each read waits only for what
/// is left until `deadline`. Bytes after the line stay in `reader`.
fn read_auth_line(
    reader: &mut BufReader<TcpStream>,
    deadline: std::time::Instant,
) -> Option<String> {
    let max = AUTH_LINE_MAX as usize;
    let mut line = Vec::new();
    loop {
        let left = deadline
            .checked_duration_since(std::time::Instant::now())
            .filter(|d| !d.is_zero())?;
        reader.get_ref().set_read_timeout(Some(left)).ok()?;
        let buf = reader.fill_buf().ok()?;
        if buf.is_empty() {
            return None;
        }
        if let Some(end) = buf.iter().position(|&b| b == b'\n') {
            line.extend_from_slice(&buf[..=end]);
            reader.consume(end + 1);
            return (line.len() <= max)
                .then(|| String::from_utf8(line).ok())
                .flatten();
        }
        let n = buf.len();
        line.extend_from_slice(buf);
        reader.consume(n);
        if line.len() >= max {
            return None;
        }
    }
}

/// The response map, also after a thread panicked while holding it: it
/// holds only channels, which stay valid.
fn lock_responses(
    responses: &McpResponses,
) -> std::sync::MutexGuard<'_, HashMap<u64, std::sync::mpsc::SyncSender<String>>> {
    responses.lock().unwrap_or_else(|e| e.into_inner())
}

/// Bridge mode: read from stdin, forward to TCP; read from TCP, forward to stdout.
/// This is the `--mcp-server` entry point (no GUI).
pub fn run_bridge() -> ! {
    // Read the port and this launch's token from the port file
    let port_file = port_file_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| parse_port_file(&s));

    let (port, token) = match port_file {
        Some(p) => p,
        None => {
            eprintln!("FerrisPad MCP: No port file found. Is FerrisPad running?");
            std::process::exit(1);
        }
    };

    let stream = match TcpStream::connect(format!("127.0.0.1:{}", port)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("FerrisPad MCP: Failed to connect to port {}: {}", port, e);
            std::process::exit(1);
        }
    };

    let tcp_reader = match stream.try_clone() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("FerrisPad MCP: Failed to clone stream: {}", e);
            std::process::exit(1);
        }
    };
    let mut tcp_writer = stream;
    if tcp_writer
        .write_all(auth_line(&token).as_bytes())
        .and_then(|()| tcp_writer.flush())
        .is_err()
    {
        eprintln!("FerrisPad MCP: Failed to send the connection token");
        std::process::exit(1);
    }

    // Thread: TCP → stdout
    let handle = std::thread::spawn(move || {
        let reader = BufReader::new(tcp_reader);
        let stdout = std::io::stdout();
        let mut stdout = stdout.lock();
        for line in reader.lines() {
            match line {
                Ok(l) => {
                    if writeln!(stdout, "{}", l).is_err() {
                        break;
                    }
                    let _ = stdout.flush();
                }
                Err(_) => break,
            }
        }
    });

    // Main thread: stdin → TCP
    let stdin = std::io::stdin();
    let reader = BufReader::new(stdin.lock());
    for line in reader.lines() {
        match line {
            Ok(l) => {
                let mut data = l;
                data.push('\n');
                if tcp_writer.write_all(data.as_bytes()).is_err() {
                    break;
                }
                let _ = tcp_writer.flush();
            }
            Err(_) => break,
        }
    }

    // stdin has closed: FerrisPad sends the answer still due, then closes the
    // connection, which ends the thread.
    let _ = tcp_writer.shutdown(std::net::Shutdown::Write);
    let _ = handle.join();
    std::process::exit(0);
}

/// Hook mode: hand the event on stdin to the running FerrisPad. This is the
/// `--mcp-hook` entry point (no GUI), the command of the Claude Code plugin's
/// `PreToolUse` and `PostToolUse` hooks. Whatever happens it says nothing and
/// succeeds: an editor that is not running is no problem of the agent.
pub fn run_hook() -> ! {
    let mut event = String::new();
    if std::io::stdin().read_to_string(&mut event).is_ok()
        && let Some(port_file) = port_file_path()
    {
        let _ = send_hook(&event, &port_file);
    }
    std::process::exit(0);
}

/// Send the request for `event` to the FerrisPad of `port_file`, and wait
/// for its answer: a preview reads the file, so the edit must come after it.
fn send_hook(event: &str, port_file: &std::path::Path) -> Option<String> {
    let request = hook_request(event)?;
    let (port, token) = parse_port_file(&std::fs::read_to_string(port_file).ok()?)?;
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&address, HOOK_TIMEOUT).ok()?;
    stream.set_write_timeout(Some(HOOK_TIMEOUT)).ok()?;
    stream.set_read_timeout(Some(HOOK_TIMEOUT)).ok()?;
    let lines = format!("{}{request}\n", auth_line(&token));
    stream.write_all(lines.as_bytes()).ok()?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).ok()?;
    Some(answer)
}

/// The request for an event of Claude Code's hooks: the preview of an edit
/// before it, the file loaded again after it; `None` for any other event.
fn hook_request(event: &str) -> Option<serde_json::Value> {
    let event: serde_json::Value = serde_json::from_str(event).ok()?;
    let input = &event["tool_input"];
    let path = input["file_path"].as_str()?;
    let when = event["hook_event_name"].as_str()?;
    let (name, arguments) = match (when, event["tool_name"].as_str()?) {
        ("PreToolUse", "Edit") => (
            "preview_edit",
            serde_json::json!({
                "path": path,
                "old_string": input["old_string"],
                "new_string": input["new_string"],
                "replace_all": input["replace_all"].as_bool().unwrap_or(false),
            }),
        ),
        ("PostToolUse", "Edit" | "Write") => ("reload_file", serde_json::json!({"path": path})),
        _ => return None,
    };
    Some(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": name, "arguments": arguments},
    }))
}

/// Clean up the MCP port file on exit.
/// Remove the port file at exit, but only while it is still this instance's:
/// with two FerrisPads, the one that exits first must not remove the port
/// and token the other wrote after it.
pub fn cleanup_port_file() {
    if let (Some(path), Some((port, token))) = (port_file_path(), PORT_FILE_OWNER.get()) {
        remove_port_file_if_ours(&path, *port, token);
    }
}

/// Remove `path` if it holds exactly `port` and `token`; true if removed.
fn remove_port_file_if_ours(path: &std::path::Path, port: u16, token: &str) -> bool {
    let ours = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| parse_port_file(&text))
        .is_some_and(|(p, t)| p == port && constant_time_eq(t.as_bytes(), token.as_bytes()));
    ours && std::fs::remove_file(path).is_ok()
}

/// The port in the port file at `path`. Only the port: the token is for the
/// bridge alone and never leaves this module.
pub(crate) fn read_port_at(path: &std::path::Path) -> Option<u16> {
    let text = std::fs::read_to_string(path).ok()?;
    parse_port_file(&text).map(|(port, _token)| port)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Shutdown;
    use std::time::Duration;

    /// Serve one connection on a loopback port with `token`; every request
    /// that reaches the main thread is recorded and answered `{"ok":true}`.
    fn serve_once(token: &str) -> (u16, Arc<Mutex<Vec<String>>>, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = calls.clone();
        let token = token.to_string();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            let responses: McpResponses = Arc::new(Mutex::new(HashMap::new()));
            let answers = responses.clone();
            serve_connection(stream, &token, &responses, &|call: McpCall| {
                seen.lock().expect("calls").push(call.method);
                if let Some(tx) = lock_responses(&answers).remove(&call.request_id) {
                    let _ = tx.send("{\"ok\":true}".to_string());
                }
            });
        });
        (port, calls, server)
    }

    /// Connect, send `lines`, close the sending side, and read until the
    /// server closes the connection.
    fn talk(port: u16, lines: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("read timeout");
        let _ = stream.write_all(lines.as_bytes());
        let _ = stream.shutdown(Shutdown::Write);
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    }

    const CALL: &str = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_open_files","arguments":{}}}"#;
    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn mcp_connection_without_the_token_runs_nothing() {
        let (port, calls, server) = serve_once(TOKEN);
        let answer = talk(port, &format!("{CALL}\n"));
        server.join().expect("server thread");
        assert!(
            calls.lock().expect("calls").is_empty(),
            "a request without the token reached the editor: {:?}, answer {answer:?}",
            calls.lock().expect("calls")
        );
    }

    #[test]
    fn mcp_http_framed_request_runs_nothing() {
        let (port, calls, server) = serve_once(TOKEN);
        let request = format!(
            "POST / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: text/plain\r\n\
             Content-Length: {}\r\n\r\n{CALL}\n",
            CALL.len() + 1
        );
        let answer = talk(port, &request);
        server.join().expect("server thread");
        assert!(
            calls.lock().expect("calls").is_empty(),
            "an HTTP-framed request reached the editor: {:?}, answer {answer:?}",
            calls.lock().expect("calls")
        );
    }

    fn auth(token: &str) -> String {
        auth_line(token)
    }

    #[test]
    fn mcp_connection_with_the_token_runs_requests() {
        let (port, calls, server) = serve_once(TOKEN);
        let answer = talk(port, &format!("{}{CALL}\n{CALL}\n", auth(TOKEN)));
        server.join().expect("server thread");
        assert_eq!(*calls.lock().expect("calls"), ["tools/call", "tools/call"]);
        assert_eq!(answer, "{\"ok\":true}\n{\"ok\":true}\n");
    }

    #[test]
    fn mcp_wrong_or_empty_token_runs_nothing() {
        let wrong = "f".repeat(TOKEN.len());
        for first in [
            auth(&wrong),
            auth(""),
            auth(&TOKEN[..10]),
            "{}\n".to_string(),
        ] {
            let (port, calls, server) = serve_once(TOKEN);
            talk(port, &format!("{first}{CALL}\n"));
            server.join().expect("server thread");
            assert!(
                calls.lock().expect("calls").is_empty(),
                "first line {first:?}"
            );
        }
        // A server with no token accepts no one, not even an empty token.
        let (port, calls, server) = serve_once("");
        talk(port, &format!("{}{CALL}\n", auth("")));
        server.join().expect("server thread");
        assert!(calls.lock().expect("calls").is_empty());
    }

    #[test]
    fn mcp_malformed_line_after_the_token_closes_the_connection() {
        let (port, calls, server) = serve_once(TOKEN);
        talk(port, &format!("{}{CALL}\nnot json\n{CALL}\n", auth(TOKEN)));
        server.join().expect("server thread");
        assert_eq!(*calls.lock().expect("calls"), ["tools/call"]);
    }

    #[test]
    fn mcp_oversized_or_unterminated_first_line_runs_nothing() {
        let padded = format!(
            "{{\"auth\":\"{TOKEN}\",\"pad\":\"{}\"}}\n",
            "x".repeat(AUTH_LINE_MAX as usize)
        );
        let unterminated = auth(TOKEN).trim_end().to_string();
        for first in [padded, unterminated] {
            let (port, calls, server) = serve_once(TOKEN);
            talk(port, &format!("{first}{CALL}\n"));
            server.join().expect("server thread");
            assert!(calls.lock().expect("calls").is_empty());
        }
    }

    #[test]
    fn mcp_tokens_are_random_and_long() {
        let (a, b) = (new_token().expect("token"), new_token().expect("token"));
        assert_eq!(a.len(), 64);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn mcp_constant_time_eq_is_equality() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        assert!(constant_time_eq(b"", b""));
    }

    #[test]
    fn mcp_port_file_round_trips_and_is_owner_only() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("ferrispad").join("mcp-port");
        // A previous, world-readable file is replaced, not reused.
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, "1\nold\n").expect("old file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("chmod");
        }
        write_port_file(&path, 4242, TOKEN).expect("write");
        let text = std::fs::read_to_string(&path).expect("read");
        assert_eq!(parse_port_file(&text), Some((4242, TOKEN.to_string())));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path)
                .expect("metadata")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "port file mode {mode:o}");
        }
        assert_eq!(parse_port_file("4242\n"), None);
        assert_eq!(parse_port_file("4242"), None);
        assert_eq!(parse_port_file("nope\nabc\n"), None);
    }

    #[test]
    fn mcp_silent_connection_is_dropped() {
        let (port, calls, server) = serve_once(TOKEN);
        let started = std::time::Instant::now();
        let stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        server.join().expect("server thread");
        let waited = started.elapsed();
        drop(stream);
        assert!(calls.lock().expect("calls").is_empty());
        assert!(
            waited >= AUTH_TIMEOUT - Duration::from_millis(100) && waited < AUTH_TIMEOUT * 2,
            "a silent connection was held {waited:?}"
        );
    }

    #[test]
    fn mcp_trickled_first_line_is_dropped_at_the_deadline() {
        let (port, calls, server) = serve_once(TOKEN);
        let started = std::time::Instant::now();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        // One byte a second, never a whole line: each read is short, the
        // connection is not.
        let trickle = std::thread::spawn(move || {
            for byte in auth(TOKEN).bytes().take(20) {
                if stream.write_all(&[byte]).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
        server.join().expect("server thread");
        let waited = started.elapsed();
        let _ = trickle.join();
        assert!(calls.lock().expect("calls").is_empty());
        assert!(
            waited < AUTH_TIMEOUT + Duration::from_secs(2),
            "a trickling connection was held {waited:?}"
        );
    }

    #[test]
    fn mcp_exit_removes_only_its_own_port_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("ferrispad").join("mcp-port");
        write_port_file(&path, 4242, TOKEN).expect("write");
        // Another instance wrote its own port and token since: keep them.
        let other = "e".repeat(TOKEN.len());
        write_port_file(&path, 4343, &other).expect("write");
        assert!(!remove_port_file_if_ours(&path, 4242, TOKEN));
        assert!(path.exists(), "the other instance's port file was removed");
        // Its own file: removed.
        assert!(remove_port_file_if_ours(&path, 4343, &other));
        assert!(!path.exists());
        // Nothing there: nothing to do.
        assert!(!remove_port_file_if_ours(&path, 4343, &other));
    }

    #[test]
    fn mcp_read_port_at_gives_only_the_port() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("mcp-port");
        write_port_file(&path, 4242, TOKEN).expect("write");
        assert_eq!(read_port_at(&path), Some(4242));
        std::fs::write(&path, "4242\n").expect("old one-line file");
        assert_eq!(read_port_at(&path), None);
    }

    /// Accept connections on a loopback port, with [`TOKEN`]; every request
    /// is recorded and answered `{"ok":true}`.
    fn serve_all() -> (u16, Arc<Mutex<Vec<serde_json::Value>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = calls.clone();
        std::thread::spawn(move || {
            let responses: McpResponses = Arc::new(Mutex::new(HashMap::new()));
            let answers = responses.clone();
            accept_clients(&listener, TOKEN, &responses, move |call: McpCall| {
                let call_json = serde_json::json!({"method": call.method, "params": call.params});
                seen.lock().expect("calls").push(call_json);
                if let Some(tx) = lock_responses(&answers).remove(&call.request_id) {
                    let _ = tx.send("{\"ok\":true}".to_string());
                }
            });
        });
        (port, calls)
    }

    /// A connection that has sent `lines`, and stays open.
    fn connected(port: u16, lines: &str) -> BufReader<TcpStream> {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("read timeout");
        stream.write_all(lines.as_bytes()).expect("send");
        BufReader::new(stream)
    }

    fn answer(client: &mut BufReader<TcpStream>) -> String {
        let mut line = String::new();
        let _ = client.read_line(&mut line);
        line
    }

    /// T0263: the bridge of an agent stays connected for a whole session, and
    /// its hooks connect meanwhile.
    #[test]
    fn mcp_second_client_is_served_while_the_first_stays_connected() {
        let (port, _) = serve_all();
        let call = format!("{}{CALL}\n", auth(TOKEN));
        let mut first = connected(port, &call);
        assert_eq!(answer(&mut first), "{\"ok\":true}\n");
        let mut second = connected(port, &call);
        assert_eq!(answer(&mut second), "{\"ok\":true}\n");
    }

    #[test]
    fn mcp_clients_past_the_limit_are_closed() {
        let (port, _) = serve_all();
        let call = format!("{}{CALL}\n", auth(TOKEN));
        let mut clients = Vec::new();
        for _ in 0..MAX_CLIENTS {
            let mut client = connected(port, &call);
            assert_eq!(answer(&mut client), "{\"ok\":true}\n");
            clients.push(client);
        }
        // One more asks too: its connection ends, before the read times out.
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("read timeout");
        let _ = stream.write_all(call.as_bytes());
        let end = stream.read(&mut [0u8; 1]).map_err(|e| e.kind());
        assert!(
            matches!(end, Ok(0) | Err(std::io::ErrorKind::ConnectionReset)),
            "{end:?}"
        );
        // A place that is left is taken again.
        clients.pop();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !talk(port, &call).contains("ok") {
            assert!(std::time::Instant::now() < deadline, "no place came free");
        }
    }

    /// The event of one edit, as Claude Code writes it.
    fn event(when: &str, tool: &str, input: serde_json::Value) -> String {
        serde_json::json!({
            "session_id": "abc123",
            "hook_event_name": when,
            "tool_name": tool,
            "tool_input": input,
        })
        .to_string()
    }

    #[test]
    fn mcp_hook_sends_the_preview_and_the_reload() {
        let (port, calls) = serve_all();
        let dir = tempfile::tempdir().expect("temp dir");
        let port_file = dir.path().join("mcp-port");
        write_port_file(&port_file, port, TOKEN).expect("write");
        let path = "/a \"b\" $(c) `d`\n\\\u{e8}.txt";
        let (old, new) = ("'x'\n\t\\", "\u{1f980} $HOME \"y\"\n");
        let edit = serde_json::json!({"file_path": path, "old_string": old, "new_string": new,
            "replace_all": true});
        let write = serde_json::json!({"file_path": path, "content": new});
        for event in [
            event("PreToolUse", "Edit", edit.clone()),
            event("PostToolUse", "Edit", edit),
            event("PostToolUse", "Write", write),
        ] {
            let answer = send_hook(&event, &port_file);
            assert_eq!(answer.as_deref(), Some("{\"ok\":true}\n"), "{event}");
        }
        let preview = serde_json::json!({"name": "preview_edit",
            "arguments": {"path": path, "old_string": old, "new_string": new, "replace_all": true}});
        let reload = serde_json::json!({"name": "reload_file", "arguments": {"path": path}});
        let sent: Vec<_> = calls.lock().expect("calls").drain(..).collect();
        let call = |params| serde_json::json!({"method": "tools/call", "params": params});
        assert_eq!(sent, [call(preview), call(reload.clone()), call(reload)]);
    }

    #[test]
    fn mcp_hook_ignores_what_is_not_an_edit() {
        let input = serde_json::json!({"file_path": "/a", "content": "", "command": "ls"});
        for event in [
            event("PreToolUse", "Write", input.clone()),
            event("PostToolUse", "Read", input.clone()),
            event("UserPromptSubmit", "Edit", input),
            event("PostToolUse", "Edit", serde_json::json!({})),
            "[]".to_string(),
            "not json".to_string(),
            String::new(),
        ] {
            assert_eq!(hook_request(&event), None, "{event}");
        }
    }

    /// No FerrisPad: no port file, or one that a crash left behind.
    #[test]
    fn mcp_hook_without_ferrispad_ends_soon() {
        let dir = tempfile::tempdir().expect("temp dir");
        let port_file = dir.path().join("mcp-port");
        let edit = event(
            "PostToolUse",
            "Edit",
            serde_json::json!({"file_path": "/a"}),
        );
        let started = std::time::Instant::now();
        assert_eq!(send_hook(&edit, &port_file), None);
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        drop(listener);
        write_port_file(&port_file, port, TOKEN).expect("write");
        assert_eq!(send_hook(&edit, &port_file), None);
        assert!(
            started.elapsed() < HOOK_TIMEOUT + Duration::from_secs(1),
            "{:?}",
            started.elapsed()
        );
    }

    /// A FerrisPad that is there and does not answer, with a dialog open.
    #[test]
    fn mcp_hook_does_not_wait_for_a_silent_ferrispad() {
        let dir = tempfile::tempdir().expect("temp dir");
        let port_file = dir.path().join("mcp-port");
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        write_port_file(&port_file, port, TOKEN).expect("write");
        let edit = event(
            "PostToolUse",
            "Edit",
            serde_json::json!({"file_path": "/a"}),
        );
        let (done, ended) = std::sync::mpsc::channel();
        std::thread::spawn(move || done.send(send_hook(&edit, &port_file)));
        let answer = ended.recv_timeout(HOOK_TIMEOUT + Duration::from_secs(3));
        assert_eq!(answer, Ok(None), "the hook still waits");
    }
}
