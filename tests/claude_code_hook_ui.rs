//! T0263: the hooks that the Claude Code plugin writes in a project show an
//! edit before it is made, and load the file again after it.
//!
//! The commands are the plugin's own, from a copy of the settings file it
//! writes (`tests/fixtures/claude_code_plugin/`). They run in a shell, as
//! Claude Code runs them, with the event on stdin, against this process: the
//! real server, `AppState` and tools. Meanwhile the bridge that Claude Code
//! starts for the MCP tools stays connected, as it does in a session.
//!
//! Needs a display: skipped without one unless `FERRISPAD_REQUIRE_UI_TESTS=1`
//! (the gates and CI). One test function on purpose: fltk-rs pins its "UI
//! thread" to the first thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

use ferris_pad::app::domain::document::FileText;
use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::infrastructure::buffer::buffer_text_no_leak;
use ferris_pad::app::mcp::{self, McpResponses, protocol, tools};
use ferris_pad::app::plugins::widgets::split_view::SplitViewRequest;
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::build_menu;
use fltk::app::Receiver;
use fltk::prelude::*;
use serde_json::{Value, json};
use support::ui_layout::display_available;

const FERRISPAD: &str = env!("CARGO_BIN_EXE_FerrisPad");
const SETTINGS: &str = include_str!("fixtures/claude_code_plugin/settings.local.json");

#[test]
fn plugin_hooks_show_an_edit_and_load_it() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function. Keeps
    // this process and the hooks it runs away from the user's real dirs.
    unsafe {
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_CONFIG_HOME", root.path().join(".config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if display_available() {
        run(root.path());
    }
}

struct App {
    state: AppState,
    messages: Receiver<Message>,
    responses: McpResponses,
    diffs: Vec<SplitViewRequest>,
}

fn app() -> App {
    let settings = AppSettings {
        tabs_enabled: true,
        ..AppSettings::default()
    };
    let (sender, messages) = fltk::app::channel::<Message>();
    let mut w = build_main_window(
        true,
        &sender,
        TreePanelPosition::default(),
        ScreenRect::new(0, 0, 800, 600),
    );
    let registry = ShortcutRegistry::from_settings(&settings.shortcut_overrides);
    build_menu(&mut w.menu, &sender, &settings, false, true, &registry);
    let (_, responses) = mcp::start_tcp_server(sender).expect("the MCP server");
    let mut state = AppState::new(
        w.editor_container,
        w.wind.clone(),
        w.menu.clone(),
        w.flex.clone(),
        w.update_banner_frame.clone(),
        sender,
        Rc::new(RefCell::new(settings.clone())),
        false,
        settings.line_numbers_enabled,
        settings.word_wrap_enabled,
        true,
        w.tab_bar,
        "default".to_string(),
    );
    state.bind_active_buffer();
    state.apply_settings(settings, false);
    w.wind.end();
    w.wind.show();
    App {
        state,
        messages,
        responses,
        diffs: Vec::new(),
    }
}

impl App {
    /// Answers the requests that have come in, as the main loop does.
    fn serve(&mut self) {
        while let Some(message) = self.messages.recv() {
            match message {
                Message::McpRequest {
                    request_id,
                    json_rpc_id: id,
                    method,
                    params,
                } => {
                    let answer = match method.as_str() {
                        "tools/list" => tools::handle_list(&id),
                        "tools/call" => tools::handle_call(&id, &params, &mut self.state),
                        _ => protocol::json_rpc_error(&id, -32601, "Method not found"),
                    };
                    let waiting = self.responses.lock().unwrap().remove(&request_id);
                    if let Some(waiting) = waiting {
                        let _ = waiting.send(answer);
                    }
                }
                Message::SplitViewShow { request, .. } => self.diffs.push(request),
                _ => {}
            }
        }
    }

    /// Runs the plugin's hook for `event`, as Claude Code does: a shell, the
    /// event on stdin. It must end soon, well, and without a word.
    fn hook(&mut self, project: &Path, event: &Value) {
        let started = Instant::now();
        let mut hook = Command::new("sh")
            .arg("-c")
            .arg(hook_command(event["hook_event_name"].as_str().unwrap()))
            .current_dir(project)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run the hook");
        let mut stdin = hook.stdin.take().unwrap();
        let text = event.to_string();
        std::thread::spawn(move || stdin.write_all(text.as_bytes()));
        self.serve_until_it_ends(&mut hook);
        let out = hook.wait_with_output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
        eprintln!("{} hook: {:?}", event["hook_event_name"], started.elapsed());
        self.serve();
    }

    fn serve_until_it_ends(&mut self, child: &mut Child) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline, "the hook does not end");
            self.serve();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The bridge Claude Code starts from `.mcp.json`, once it has listed
    /// the tools: it stays connected until the session ends.
    fn claude_code_bridge(&mut self) -> Child {
        let mut bridge = Command::new(FERRISPAD)
            .arg("--mcp-server")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("run the bridge");
        let mut line = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string();
        line.push('\n');
        let stdin = bridge.stdin.as_mut().unwrap();
        stdin.write_all(line.as_bytes()).unwrap();
        let stdout = bridge.stdout.take().unwrap();
        let answer = std::thread::spawn(move || {
            let mut answer = String::new();
            BufReader::new(stdout).read_line(&mut answer).unwrap();
            answer
        });
        let deadline = Instant::now() + Duration::from_secs(20);
        while !answer.is_finished() {
            assert!(Instant::now() < deadline, "the bridge has no answer");
            self.serve();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(answer.join().unwrap().contains("preview_edit"));
        bridge
    }
}

/// The command of the plugin's hook for `event`, for this FerrisPad.
fn hook_command(event: &str) -> String {
    let settings: Value = serde_json::from_str(SETTINGS).unwrap();
    let command = &settings["hooks"][event][0]["hooks"][0]["command"];
    command
        .as_str()
        .unwrap()
        .replace("/path/to/FerrisPad", FERRISPAD)
}

/// The event Claude Code gives to an `Edit` hook, with the fields its
/// documentation lists (code.claude.com/docs/en/hooks, 2026-12-31).
fn edit_event(name: &str, project: &Path, file: &Path, old: &str, new: &str) -> Value {
    json!({
        "session_id": "abc123",
        "transcript_path": "/tmp/transcript.jsonl",
        "cwd": project,
        "permission_mode": "default",
        "hook_event_name": name,
        "tool_name": "Edit",
        "tool_input": {
            "file_path": file,
            "old_string": old,
            "new_string": new,
            "replace_all": file.ends_with(EVERY)
        },
        "tool_use_id": "toolu_01ABC123"
    })
}

/// The file whose edit replaces every occurrence.
const EVERY: &str = "every.txt";

/// Names and texts that a shell, or a JSON string built by hand, would trip
/// on. Each text is one the file holds once, but in [`EVERY`].
const CASES: [(&str, &str, &str); 6] = [
    ("plain.txt", "two\n", "2\n"),
    ("in the line.txt", "wo", "WO"),
    (
        "a 'b' \"c\" $(touch ran) `touch ran`.txt",
        "two",
        "$(touch ran)",
    ),
    (
        "citt\u{e0} \u{645}\u{644}\u{641}.txt",
        "two\nthree",
        "`touch ran`\n\"3\" \\n '; touch ran; '",
    ),
    (EVERY, "o", "0"),
    ("back\\slash\nnewline.txt", "two", "\u{e8} \u{1f980} %s \\"),
];

fn run(root: &Path) {
    let project = root.join("my project");
    std::fs::create_dir(&project).unwrap();
    let mut app = app();
    let mut bridge = app.claude_code_bridge();

    for (name, old, new) in CASES {
        let file = project.join(name);
        let before = "one\ntwo\nthree\n";
        let after = if name == EVERY {
            before.replace(old, new)
        } else {
            before.replacen(old, new, 1)
        };
        std::fs::write(&file, before).unwrap();
        let path = file.to_string_lossy().into_owned();
        let id = app
            .state
            .tab_manager
            .add_from_file(path, &FileText::from_file(before.to_string()));
        app.state.switch_to_document(id);

        app.diffs.clear();
        app.hook(
            &project,
            &edit_event("PreToolUse", &project, &file, old, new),
        );
        assert_eq!(
            app.diffs.len(),
            1,
            "{name:?}: previews shown before the edit"
        );
        assert_eq!(app.diffs[0].left.label, "Current");
        assert_eq!(app.diffs[0].right.label, "Proposed");
        for line in after.lines() {
            assert!(
                app.diffs[0].right.content.contains(line),
                "{name:?}: {line:?}"
            );
        }

        std::fs::write(&file, &after).unwrap();
        app.hook(
            &project,
            &edit_event("PostToolUse", &project, &file, old, new),
        );
        let doc = app.state.tab_manager.doc_by_id(id).unwrap();
        assert_eq!(
            buffer_text_no_leak(&doc.buffer),
            after,
            "{name:?}: the tab after the edit"
        );
    }
    assert!(
        !project.join("ran").exists(),
        "a part of the event ran as a command"
    );
    let _ = bridge.kill();
    let _ = bridge.wait();
}
