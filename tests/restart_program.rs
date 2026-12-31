//! T0260: what starts after an update is the new file: the restart, on the
//! same session, and a session window opened when the user kept FerrisPad open.
//!
//! No real program is touched. This binary copies itself into a folder of its
//! own as a stand-in for FerrisPad. The stand-in installs a second copy over
//! itself with the real `install_update`, then restarts as `main.rs` does;
//! what starts says which file it is and which arguments it got.
//!
//! `harness = false`: the stand-in gets FerrisPad's arguments, which libtest
//! would refuse. No window is opened. CI also runs it on macOS and Windows.

use std::path::Path;
use std::process::Command;

use ferris_pad::app::services::updater::{
    install_update, open_session_window, program_path, session_command,
};

const ROLE: &str = "FERRISPAD_TEST_STAND_IN";
const SESSION: &str = "FERRISPAD_TEST_SESSION";
/// The stand-in opens a session window instead of restarting.
const WINDOW: &str = "window";

fn main() {
    match std::env::var(ROLE).as_deref() {
        Ok("running") => stand_in(),
        Ok(_) => {
            let args: Vec<String> = std::env::args().skip(1).collect();
            println!("started {} {args:?}", own_name());
        }
        Err(_) => {
            the_new_file_starts();
            main_remembers_the_program_first();
            nothing_else_asks_the_system();
            println!("restart_program: ok");
        }
    }
}

/// The name of the file this process runs from, as the system tells it.
fn own_name() -> String {
    let exe = std::env::current_exe().expect("this program's path");
    exe.file_name().unwrap().to_string_lossy().into_owned()
}

/// FerrisPad's part: it starts, installs an update, and restarts.
fn stand_in() {
    let _ = program_path();
    install_update(Path::new("update")).expect("the install");
    println!("after the install current_exe() is {}", own_name());
    let session = std::env::var(SESSION).unwrap();
    // SAFETY: this process has a single thread.
    unsafe { std::env::set_var(ROLE, "started") };
    if std::env::args().any(|arg| arg == WINDOW) {
        open_session_window(&session);
    } else {
        let mut restart = session_command(&session).expect("the program's path");
        assert!(restart.status().unwrap().success());
    }
}

fn the_new_file_starts() {
    let app = format!("app{}", std::env::consts::EXE_SUFFIX);
    let own = std::env::current_exe().unwrap();
    let mut wrong = Vec::new();
    for (how, session, args) in [
        ("restart", "default", "[]"),
        ("restart", "work", r#"["--session", "work"]"#), // a named session comes back
        (WINDOW, "work", r#"["--session", "work"]"#),
    ] {
        // On the disk of the build, not in the system's temp folder.
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        std::fs::copy(&own, dir.path().join(&app)).unwrap();
        std::fs::copy(&own, dir.path().join("update")).unwrap();
        let output = Command::new(dir.path().join(&app))
            .current_dir(dir.path())
            .arg(how)
            .env(ROLE, "running")
            .env(SESSION, session)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        print!("{how}, session {session}:\n{said}");
        let expected = format!("started {app} {args}");
        if !output.status.success() || said.lines().last() != Some(expected.as_str()) {
            let error = String::from_utf8_lossy(&output.stderr);
            wrong.push(format!("{how}, expected: {expected}\ngot: {said}{error}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The path is right only until an install: `main` must ask for it first.
fn main_remembers_the_program_first() {
    let source = include_str!("../src/main.rs");
    let main = source.split("\nfn main() {").nth(1).expect("fn main");
    let first = main.lines().map(str::trim).find(|line| {
        !line.is_empty() && !line.starts_with("//") // the first statement
    });
    assert_eq!(first, Some("let _ = program_path();"));
}

/// Everything but the updater takes `program_path()`: on Linux
/// `current_exe()` is the old file after an install.
fn nothing_else_asks_the_system() {
    let mut callers = Vec::new();
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("updater.rs") {
                let source = std::fs::read_to_string(&path).unwrap();
                // The tests start this very program: they come last.
                let end = ["mod tests {", "mod main_thread_checks {"]
                    .iter()
                    .filter_map(|tests| source.find(tests))
                    .min();
                if source[..end.unwrap_or(source.len())].contains("current_exe") {
                    callers.push(path);
                }
            }
        }
    }
    assert!(callers.is_empty(), "use program_path(): {callers:?}");
}
