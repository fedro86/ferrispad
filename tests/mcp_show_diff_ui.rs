//! T0254: MCP's `show_diff` with only a part of the file open (a tail, or
//! some lines) compares that part with the same part of the file now, or
//! says why it shows nothing. A whole file is compared as before. Tabs with
//! unsaved edits: `tests/mcp_unsaved_edits_ui.rs`.
//!
//! Builds the real main window and `AppState`, as `tests/tab_cursor.rs`
//! does, and calls the tool as an MCP client does. Needs a display: skipped
//! without one unless `FERRISPAD_REQUIRE_UI_TESTS=1` (the gates and CI).
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ferris_pad::app::domain::document::{FileText, PartialFileInfo};
use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::infrastructure::buffer::buffer_text_no_leak;
use ferris_pad::app::mcp::tools;
use ferris_pad::app::plugins::widgets::split_view::SplitViewRequest;
use ferris_pad::app::services::disk_state::DiskState;
use ferris_pad::app::services::file_size::{FilePart, PartKind, read_part};
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::build_menu;
use fltk::app::Receiver;
use fltk::prelude::*;
use serde_json::{Value, json};
use support::ui_layout::display_available;

#[test]
fn show_diff_compares_the_part_that_is_open() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function. Keeps
    // AppState (themes, plugins, session, settings) away from the user's
    // real dirs.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if display_available() {
        run(root.path());
    }
}

struct App {
    state: AppState,
    messages: Receiver<Message>,
    file: PathBuf,
}

fn app(root: &Path) -> App {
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
        file: root.join("app.log"),
    }
}

/// What `show_diff` did.
struct Shown {
    /// The tool's answer, or the JSON-RPC error's message.
    answer: Result<Value, String>,
    /// The diff's changed rows, `-` for the left side and `+` for the right.
    rows: Vec<String>,
    /// The two sides' labels.
    labels: Vec<String>,
}

impl Shown {
    /// Why nothing was shown.
    fn reason(&self) -> String {
        let answer = self.answer.as_ref().expect("an answer");
        assert_eq!(answer["shown"], json!(false), "{answer}");
        answer["reason"].as_str().unwrap().to_string()
    }
}

const TAIL: Option<PartKind> = Some(PartKind::Tail { lines: 10 });
const MIDDLE: Option<PartKind> = Some(PartKind::Lines {
    first: 41,
    last: 50,
});

impl App {
    /// Writes `text` to the file and opens it, or a part of it, in the one
    /// tab, as File > Open and the File Too Large dialog do.
    fn open(&mut self, text: &[u8], kind: Option<PartKind>) {
        std::fs::write(&self.file, text).unwrap();
        let path = self.file.to_string_lossy().into_owned();
        self.state.tab_manager.clear();
        let disk = DiskState::stat(&self.file);
        let (text, part) = match kind {
            Some(kind) => {
                let (text, part) = read_part(&self.file, kind, u64::MAX).unwrap();
                (FileText::from_range(text, part.start == 0), Some(part))
            }
            None => (
                FileText::from_file(String::from_utf8(text.to_vec()).unwrap()),
                None,
            ),
        };
        let id = self.state.tab_manager.add_from_file(path, &text);
        self.state.switch_to_document(id);
        let doc = self.state.tab_manager.doc_by_id_mut(id).unwrap();
        doc.set_disk(disk);
        if let Some(part) = part {
            doc.set_part(part);
        }
    }

    fn show_diff(&mut self) -> Shown {
        while self.messages.recv().is_some() {}
        let params = json!({"name": "show_diff", "arguments": {"path": self.file}});
        let reply = tools::handle_call(&json!(1), &params, &mut self.state);
        let reply: Value = serde_json::from_str(&reply).unwrap();
        let answer = match reply["error"]["message"].as_str() {
            Some(error) => Err(error.to_string()),
            None => {
                let text = reply["result"]["content"][0]["text"].as_str().unwrap();
                Ok(serde_json::from_str(text).unwrap())
            }
        };
        let (mut rows, mut labels) = (Vec::new(), Vec::new());
        while let Some(message) = self.messages.recv() {
            if let Message::SplitViewShow { request, .. } = message {
                rows = changed_rows(&request);
                labels = vec![request.left.label, request.right.label];
            }
        }
        Shown {
            answer,
            rows,
            labels,
        }
    }

    /// The tab's name, its text, and the part it says it holds.
    fn tab(&self) -> (String, String, Option<FilePart>) {
        let doc = self.state.tab_manager.active_doc().unwrap();
        let part = match &doc.partial_info {
            PartialFileInfo::Part(part) => Some(part.clone()),
            PartialFileInfo::Full => None,
        };
        (
            doc.display_name.clone(),
            buffer_text_no_leak(&doc.buffer),
            part,
        )
    }
}

fn changed_rows(request: &SplitViewRequest) -> Vec<String> {
    let mut rows = Vec::new();
    for (sign, side) in [('-', &request.left), ('+', &request.right)] {
        let lines: Vec<&str> = side.content.split('\n').collect();
        for h in &side.highlights {
            rows.push(format!("{sign}{}", lines[h.line as usize - 1]));
        }
    }
    rows
}

/// Lines `from..=to`, one per line, each `line NNN`.
fn lines(from: usize, to: usize) -> String {
    (from..=to).map(|n| format!("line {n:03}\n")).collect()
}

fn run(root: &Path) {
    let mut app = app(root);
    let hundred = lines(1, 100);

    // The ticket's test: the last line of the file changed on disk.
    app.open(hundred.as_bytes(), TAIL);
    std::fs::write(&app.file, hundred.replace("line 100", "line 100, changed")).unwrap();
    let shown = app.show_diff();
    assert_eq!(
        shown.rows,
        ["-line 100", "+line 100, changed"],
        "{} changed rows, answer {:?}",
        shown.rows.len(),
        shown.answer
    );
    assert_eq!(
        shown.answer,
        Ok(
            json!({"shown": true, "path": app.file, "reloaded": true, "part":
            {"kind": "tail", "lines": 10, "start_byte": 810, "end_byte": 909}})
        )
    );
    assert_eq!(shown.labels, ["Before (tail)", "After (tail)"]);
    // The tab holds the same part, as it is now, and saves it in its place.
    let (name, text, part) = app.tab();
    assert_eq!(name, "app.log (tail)");
    assert_eq!(text, lines(91, 99) + "line 100, changed\n");
    let part = part.expect("still a part");
    assert_eq!(
        part,
        FilePart::new(810, text.as_bytes(), PartKind::Tail { lines: 10 })
    );
    let on_disk = std::fs::read_to_string(&app.file).unwrap();
    assert_eq!(on_disk, hundred.replace("line 100", "line 100, changed"));
    assert_eq!(
        app.show_diff().reason(),
        "no changes in this part of the file"
    );

    // The tail of a log that grew: its new lines, and none is lost.
    app.open(hundred.as_bytes(), TAIL);
    std::fs::write(&app.file, hundred.clone() + "new\n").unwrap();
    let shown = app.show_diff();
    assert_eq!(shown.rows, ["+new"]);
    assert_eq!(app.tab().1, lines(91, 100) + "new\n");

    // A range from the middle, with a line added in it: its mark follows.
    app.open(hundred.as_bytes(), MIDDLE);
    let added = hundred.replace("line 045\n", "line 045\nadded\n");
    std::fs::write(&app.file, added).unwrap();
    let shown = app.show_diff();
    assert_eq!(shown.rows, ["+added"]);
    assert_eq!(
        shown.answer,
        Ok(
            json!({"shown": true, "path": app.file, "reloaded": true, "part":
            {"kind": "lines", "first_line": 41, "last_line": 51,
             "start_byte": 360, "end_byte": 456}})
        )
    );
    assert_eq!(
        shown.labels,
        ["Before (lines 41-50)", "After (lines 41-51)"]
    );
    let (name, text, part) = app.tab();
    assert_eq!(name, "app.log (lines 41-51)");
    assert_eq!(text, lines(41, 45) + "added\n" + &lines(46, 50));
    let kind = PartKind::Lines {
        first: 41,
        last: 51,
    };
    assert_eq!(part, Some(FilePart::new(360, text.as_bytes(), kind)));

    // Changes outside the part only: nothing to show.
    app.open(hundred.as_bytes(), MIDDLE);
    let after = hundred.replace("line 080", "changed") + "new\n";
    std::fs::write(&app.file, after).unwrap();
    assert_eq!(
        app.show_diff().reason(),
        "no changes in this part of the file"
    );

    // Lines added before the part, or a file cut before it: refused, and
    // the tab stays as it is.
    for (kind, name) in [(TAIL, "app.log (tail)"), (MIDDLE, "app.log (lines 41-50)")] {
        for now in ["line 000\n".to_string() + &hundred, lines(1, 20)] {
            app.open(hundred.as_bytes(), kind);
            let tab = app.tab();
            assert_eq!(tab.0, name);
            std::fs::write(&app.file, &now).unwrap();
            let shown = app.show_diff();
            assert!(shown.rows.is_empty(), "{:?}", shown.rows);
            let reason = shown.reason();
            assert!(reason.contains("cannot be told"), "{reason}");
            let part = tab.2.as_ref().unwrap();
            let answer = shown.answer.unwrap();
            assert_eq!(answer["part"]["start_byte"], json!(part.start));
            assert_eq!(answer["part"]["end_byte"], json!(part.end));
            assert_eq!(app.tab(), tab);
            assert_eq!(std::fs::read_to_string(&app.file).unwrap(), now);
        }
    }

    // Review of #530: the tail's first line is blank, and the line removed
    // before it leaves its start on a line end (lines of one length).
    let blank = |from, to| lines(from, to).replace("line 011", "");
    app.open(blank(1, 20).as_bytes(), TAIL);
    let tab = app.tab();
    std::fs::write(&app.file, blank(2, 20)).unwrap();
    let shown = app.show_diff();
    assert!(shown.rows.is_empty(), "{:?}", shown.rows);
    assert!(
        shown
            .reason()
            .ends_with("Use reload_file to load the part again")
    );
    assert_eq!(app.tab(), tab);
    // With unsaved edits, the answer says that reload_file keeps them.
    app.state.active_buffer().append("typed");
    let reason = app.show_diff().reason();
    assert!(reason.contains("unsaved edits"), "{reason}");
    assert!(reason.contains("reload_file does not replace"), "{reason}");
    assert_eq!(app.tab().1, tab.1 + "typed");

    // Lines that are not UTF-8, a folder in its place, a file that is gone:
    // an error, and the tab stays as it is.
    app.open(hundred.as_bytes(), TAIL);
    let tab = app.tab();
    let mut latin1 = lines(1, 99).into_bytes();
    latin1.extend(b"caf\xe9\n");
    std::fs::write(&app.file, latin1).unwrap();
    let not_utf8 = app.show_diff().answer.unwrap_err();
    std::fs::remove_file(&app.file).unwrap();
    let gone = app.show_diff().answer.unwrap_err();
    std::fs::create_dir(&app.file).unwrap();
    let folder = app.show_diff().answer.unwrap_err();
    std::fs::remove_dir(&app.file).unwrap();
    for error in [&not_utf8, &gone, &folder] {
        assert!(error.starts_with("Cannot read file: "), "{error}");
    }
    assert_eq!(app.tab(), tab);

    // A part from the file's start, with a byte order mark: not a change.
    let bom = "\u{FEFF}".to_string() + &hundred;
    app.open(bom.as_bytes(), Some(PartKind::Lines { first: 1, last: 2 }));
    assert_eq!(
        app.show_diff().reason(),
        "no changes in this part of the file"
    );
    std::fs::write(&app.file, bom.replace("line 001", "changed")).unwrap();
    assert_eq!(app.show_diff().rows, ["-line 001", "+changed"]);

    // A whole file: as before, with the answer as it was.
    app.open(hundred.as_bytes(), None);
    let shown = app.show_diff();
    assert_eq!(
        shown.answer,
        Ok(json!({"shown": false, "reason": "no changes"}))
    );
    std::fs::write(&app.file, "line 000\n".to_string() + &hundred).unwrap();
    let shown = app.show_diff();
    assert_eq!(shown.rows, ["+line 000"]);
    assert_eq!(
        shown.answer,
        Ok(json!({"shown": true, "path": app.file, "reloaded": true}))
    );
    assert_eq!(shown.labels, ["Before", "After"]);
    let whole = "line 000\n".to_string() + &hundred;
    assert_eq!(app.tab(), ("app.log".to_string(), whole, None));
}
