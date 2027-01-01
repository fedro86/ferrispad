//! T0263: `FerrisPad --mcp-server` ends when its client closes stdin, after
//! the answer that is still due. A bridge that stays would keep one of the
//! connections FerrisPad serves at a time.
//!
//! The FerrisPad here is this test: a port file in a home of its own, and a
//! listener that answers late. No window opens.

// On Windows the folder of the port file cannot be moved by the environment.
#![cfg(unix)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const ANSWER: &str = r#"{"jsonrpc":"2.0","id":1,"result":{}}"#;

#[test]
fn bridge_ends_with_its_stdin_after_the_answer() {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join(if cfg!(target_os = "macos") {
        "Library/Application Support/ferrispad"
    } else {
        ".config/ferrispad"
    });
    std::fs::create_dir_all(&config).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::fs::write(config.join("mcp-port"), format!("{port}\ntoken\n")).unwrap();

    // As FerrisPad does: it answers a request, and closes the connection when
    // the bridge has no more to say.
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut writer = stream.try_clone().unwrap();
        let mut lines = BufReader::new(stream).lines();
        let _token = lines.next().unwrap().unwrap();
        let request = lines.next().unwrap().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        writer.write_all(format!("{ANSWER}\n").as_bytes()).unwrap();
        assert!(lines.next().is_none_or(|line| line.is_err()));
        request
    });

    let mut bridge = Command::new(env!("CARGO_BIN_EXE_FerrisPad"))
        .arg("--mcp-server")
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path().join(".config"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let request = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let mut stdin = bridge.stdin.take().unwrap();
    stdin.write_all(format!("{request}\n").as_bytes()).unwrap();
    drop(stdin);

    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(status) = bridge.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = bridge.kill();
            let _ = bridge.wait();
            panic!("the bridge still runs 5 s after its stdin closed");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(status.success(), "{status}");
    let mut out = String::new();
    bridge.stdout.unwrap().read_to_string(&mut out).unwrap();
    assert_eq!(out, format!("{ANSWER}\n"));
    assert_eq!(server.join().unwrap(), request);
}
