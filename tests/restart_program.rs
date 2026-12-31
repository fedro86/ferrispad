//! T0260: what starts after an update is the new file, on the same session.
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

use ferris_pad::app::services::updater::{install_update, program_path, restart_command};

const ROLE: &str = "FERRISPAD_TEST_STAND_IN";
const SESSION: &str = "FERRISPAD_TEST_SESSION";

fn main() {
    match std::env::var(ROLE).as_deref() {
        Ok("running") => stand_in(),
        Ok(_) => {
            let args: Vec<String> = std::env::args().skip(1).collect();
            println!("started {} {args:?}", own_name());
        }
        Err(_) => {
            the_restart_starts_the_new_file();
            main_remembers_the_program_first();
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
    let mut restart = restart_command(&session).expect("the program's path");
    assert!(restart.env(ROLE, "started").status().unwrap().success());
}

fn the_restart_starts_the_new_file() {
    let app = format!("app{}", std::env::consts::EXE_SUFFIX);
    let own = std::env::current_exe().unwrap();
    let mut wrong = Vec::new();
    for (session, args) in [
        ("default", "[]"),
        ("work", r#"["--session", "work"]"#), // a named session comes back
    ] {
        // On the disk of the build, not in the system's temp folder.
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        std::fs::copy(&own, dir.path().join(&app)).unwrap();
        std::fs::copy(&own, dir.path().join("update")).unwrap();
        let output = Command::new(dir.path().join(&app))
            .current_dir(dir.path())
            .env(ROLE, "running")
            .env(SESSION, session)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        print!("session {session}:\n{said}");
        let expected = format!("started {app} {args}");
        if !output.status.success() || said.lines().last() != Some(expected.as_str()) {
            let error = String::from_utf8_lossy(&output.stderr);
            wrong.push(format!("expected: {expected}\ngot: {said}{error}"));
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
