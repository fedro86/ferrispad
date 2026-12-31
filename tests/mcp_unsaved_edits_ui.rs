//! T0261: MCP's `show_diff` and `reload_file` leave a tab with unsaved
//! edits as it is, and their answer says what happened. Closing the diff
//! never marks a tab as up to date with a file it was not read from.
//!
//! The real main window, the tools called as an MCP client does, and the
//! app's own Messages, handled by the code of `main.rs`'s loop
//! (`src/dispatch.rs`), as in `tests/split_view_theme_ui.rs`. Needs a
//! display: skipped without one unless `FERRISPAD_REQUIRE_UI_TESTS=1` (the
//! gates and CI).
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

#[allow(dead_code)] // the handlers of the messages this test never sends
#[path = "../src/dispatch.rs"]
mod dispatch;
mod support;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

// `dispatch.rs` finds them at the root of its crate, as in `main.rs`.
use ferris_pad::{app, ui};

use app::controllers::file::FileController;
use app::domain::document::FileText;
use app::domain::messages::Message;
use app::domain::settings::{AppSettings, TreePanelPosition};
use app::infrastructure::buffer::buffer_text_no_leak;
use app::mcp::tools;
use app::services::disk_state::DiskState;
use app::services::file_size::{PartKind, read_part};
use app::services::shortcut_registry::ShortcutRegistry;
use app::services::window_geometry::ScreenRect;
use app::state::AppState;
use fltk::prelude::*;
use serde_json::{Value, json};
use support::ui_layout::display_available;
use ui::main_window::{LayoutWidgets, build_main_window};
use ui::toast::ToastLevel;

#[test]
fn mcp_tools_keep_unsaved_edits() {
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

const TEXT: &str = "one\ntwo\nthree\n";
const CHANGED: &str = "one\ntwo, changed\nthree\n";
const MINE: &str = "one\ntwo\nthree\nmine\n";
const UNSAVED: &str = "the tab has unsaved edits";

struct Rig {
    state: AppState,
    lw: LayoutWidgets,
    messages: fltk::app::Receiver<Message>,
    file: PathBuf,
    /// Every write is a second later than the last, for the tab's check of
    /// the file's time.
    writes: u64,
    /// The review shown last, and the names of its two sides.
    review: Option<(u32, [String; 2])>,
    toasts: Vec<String>,
    wrong: Vec<String>,
}

impl Rig {
    fn new(root: &Path) -> Self {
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
        ui::menu::build_menu(&mut w.menu, &sender, &settings, false, true, &registry);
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
        let lw = LayoutWidgets {
            wind: w.wind,
            flex: w.flex,
            split_panel: w.split_panel,
            diagnostic_panel: w.diagnostic_panel,
            tree_panel: w.tree_panel,
            terminal_panel: w.terminal_panel,
            toast: w.toast,
            status_bar: w.status_bar,
            content_row: w.content_row,
            right_col: w.right_col,
            tree_position: w.tree_position,
            start_page: w.start_page,
            editor_col: w.editor_col,
            editor_min_size: None,
            menu_width: Default::default(),
        };
        Self {
            state,
            lw,
            messages,
            file: root.join("notes.txt"),
            writes: 0,
            review: None,
            toasts: Vec::new(),
            wrong: Vec::new(),
        }
    }

    /// Writes the file, as another program does.
    fn write(&mut self, text: &str) {
        std::fs::write(&self.file, text).unwrap();
        self.writes += 1;
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + self.writes);
        let file = std::fs::File::options()
            .write(true)
            .open(&self.file)
            .unwrap();
        file.set_modified(time).unwrap();
    }

    /// The file with [`TEXT`], or its last two lines, in the one tab.
    fn open(&mut self, tail: bool) {
        self.write(TEXT);
        self.state.tab_manager.clear();
        let path = self.file.to_string_lossy().into_owned();
        let (text, part) = if tail {
            let kind = PartKind::Tail { lines: 2 };
            let (text, part) = read_part(&self.file, kind, u64::MAX).unwrap();
            (FileText::from_range(text, false), Some(part))
        } else {
            (FileText::from_file(TEXT.to_string()), None)
        };
        let id = self.state.tab_manager.add_from_file(path, &text);
        self.state.switch_to_document(id);
        let doc = self.state.tab_manager.doc_by_id_mut(id).unwrap();
        doc.set_disk(DiskState::now(&self.file));
        if let Some(part) = part {
            doc.set_part(part);
        }
    }

    fn type_line(&mut self) {
        self.state.active_buffer().append("mine\n");
    }

    /// The tab's text, and whether it has unsaved edits.
    fn tab(&self) -> (String, bool) {
        let doc = self.state.tab_manager.active_doc().unwrap();
        (buffer_text_no_leak(&doc.buffer), doc.is_dirty())
    }

    /// A client's call, and the messages it sent. A message box would hold
    /// the answer back until the user closes it: it is closed here, and
    /// counted as wrong.
    fn call(&mut self, tool: &str, more: Value) -> Value {
        let boxes = Rc::new(Cell::new(0));
        let (seen, main) = (boxes.clone(), self.lw.wind.clone());
        let watch = fltk::app::add_timeout3(0.3, move |watch| {
            if let Some(mut window) = fltk::app::first_window()
                && !window.is_same(&main)
            {
                seen.set(seen.get() + 1);
                window.hide();
            }
            fltk::app::repeat_timeout3(0.3, watch);
        });
        let mut arguments = json!({"path": self.file});
        for (name, value) in more.as_object().unwrap() {
            arguments[name] = value.clone();
        }
        let params = json!({"name": tool, "arguments": arguments});
        let reply = tools::handle_call(&json!(1), &params, &mut self.state);
        fltk::app::remove_timeout3(watch);
        if boxes.get() > 0 {
            self.wrong
                .push(format!("{tool} answered only after a message box closed"));
        }
        self.review = None;
        self.toasts.clear();
        while let Some(message) = self.messages.recv() {
            match message {
                Message::SplitViewShow {
                    session_id,
                    ref request,
                    ..
                } => {
                    let names = [request.left.label.clone(), request.right.label.clone()];
                    self.review = Some((session_id, names));
                    dispatch::handle_split_view(message, &mut self.state, &mut self.lw);
                }
                Message::SplitViewReject(_) => {
                    dispatch::handle_split_view(message, &mut self.state, &mut self.lw);
                }
                Message::ToastShow(_, text) => self.toasts.push(text),
                _ => {}
            }
        }
        let reply: Value = serde_json::from_str(&reply).unwrap();
        let text = reply["result"]["content"][0]["text"].as_str();
        serde_json::from_str(text.expect("an answer")).unwrap()
    }

    /// The user closes the diff.
    fn close(&mut self) {
        let (session, _) = self.review.take().expect("a diff is shown");
        let close = Message::SplitViewReject(session);
        dispatch::handle_split_view(close, &mut self.state, &mut self.lw);
    }

    /// Whether the next focus of the window finds the file changed: it then
    /// reloads the tab, or asks when it has unsaved edits.
    fn noticed(&mut self) -> bool {
        !FileController::check_external_modifications(&mut self.state.tab_manager).is_empty()
    }

    fn check<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, got: T, want: T) {
        if got != want {
            self.wrong
                .push(format!("{what}\n    got  {got:?}\n    want {want:?}"));
        }
    }

    /// `answer` says whether the tab was reloaded, and why not.
    fn check_answer(&mut self, what: &str, answer: &Value, reloaded: bool, reason: &str) {
        let said = answer["reason"].as_str().unwrap_or("");
        if answer["reloaded"] != json!(reloaded) || !said.contains(reason) {
            self.wrong.push(format!("{what}: the answer is {answer}"));
        }
    }
}

fn run(root: &Path) {
    let mut rig = Rig::new(root);
    let mine = (MINE.to_string(), true);
    let changed = (CHANGED.to_string(), false);

    // Unsaved edits, and the file changed on disk.
    for tool in ["show_diff", "reload_file"] {
        rig.open(false);
        rig.type_line();
        rig.write(CHANGED);
        let answer = rig.call(tool, json!({}));
        rig.check(
            &format!("{tool}, unsaved edits: the tab"),
            rig.tab(),
            mine.clone(),
        );
        rig.check_answer(&format!("{tool}, unsaved edits"), &answer, false, UNSAVED);
        if tool == "show_diff" {
            rig.check(
                "show_diff, unsaved edits: shown",
                &answer["shown"],
                &json!(true),
            );
            let names = rig.review.clone().map(|(_, names)| names);
            let want = ["Unsaved edits", "On disk"].map(String::from);
            rig.check("show_diff, unsaved edits: the two sides", names, Some(want));
            // Refused: the diff stays open.
            rig.call("reload_file", json!({}));
            let open = rig.state.pending_diff_reviews.len();
            rig.check("reload_file refused: the diffs open", open, 1);
        }
        let noticed = rig.noticed();
        rig.check(&format!("{tool}: the user is asked later"), noticed, true);
    }

    // The same after the diff is closed.
    rig.open(false);
    rig.type_line();
    rig.write(CHANGED);
    rig.call("show_diff", json!({}));
    rig.close();
    rig.check("the diff closed: the tab", rig.tab(), mine.clone());
    let noticed = rig.noticed();
    rig.check("the diff closed: the user is asked later", noticed, true);

    // A tail with unsaved edits, and a line added to the file.
    rig.open(true);
    rig.type_line();
    rig.write(&format!("{TEXT}four\n"));
    let answer = rig.call("show_diff", json!({}));
    let tail = ("two\nthree\nmine\n".to_string(), true);
    rig.check("show_diff, a tail: the tab", rig.tab(), tail.clone());
    rig.check("show_diff, a tail: shown", &answer["shown"], &json!(true));
    let names = rig.review.clone().map(|(_, names)| names);
    let want = ["Unsaved edits (tail)", "On disk (tail)"].map(String::from);
    rig.check("show_diff, a tail: the two sides", names, Some(want));
    rig.check_answer("show_diff, a tail", &answer, false, UNSAVED);
    let answer = rig.call("reload_file", json!({}));
    rig.check("reload_file, a tail: the tab", rig.tab(), tail);
    rig.check_answer("reload_file, a tail", &answer, false, UNSAVED);

    // No unsaved edits: loaded, as before.
    for tool in ["show_diff", "reload_file"] {
        rig.open(false);
        rig.write(CHANGED);
        let answer = rig.call(tool, json!({}));
        rig.check(
            &format!("{tool}, no edits: the tab"),
            rig.tab(),
            changed.clone(),
        );
        rig.check_answer(&format!("{tool}, no edits"), &answer, true, "");
    }

    // One that loads the tab closes the review of its file.
    rig.open(false);
    rig.write(CHANGED);
    rig.call("show_diff", json!({}));
    rig.call("reload_file", json!({}));
    let open = (
        rig.state.pending_diff_reviews.len(),
        rig.lw.split_panel.session_id(),
    );
    rig.check("reload_file: the diffs open", open, (0, None));

    // Two tabs: the edits of the file's own tab count, not the active one's.
    for tool in ["show_diff", "reload_file"] {
        for edited in [true, false] {
            rig.open(false);
            if edited {
                rig.type_line();
            }
            rig.write(CHANGED);
            let id = rig.state.tab_manager.active_id().unwrap();
            let other = root.join("other.txt").to_string_lossy().into_owned();
            let text = FileText::from_file("other\n".to_string());
            let active = rig.state.tab_manager.add_from_file(other, &text);
            rig.state.switch_to_document(active);
            if !edited {
                rig.type_line();
            }
            rig.call(tool, json!({}));
            let doc = rig.state.tab_manager.doc_by_id(id).unwrap();
            let text = buffer_text_no_leak(&doc.buffer);
            let want = if edited { MINE } else { CHANGED };
            let what = format!("{tool}, another tab active, its own edited: {edited}");
            rig.check(&what, text.as_str(), want);
        }
    }

    // The load fails after the diff was made: the tab keeps the left side.
    rig.open(false);
    rig.write(CHANGED);
    let limit = rig.state.settings.borrow().max_editable_size_mb;
    rig.state.settings.borrow_mut().max_editable_size_mb = 0;
    let answer = rig.call("show_diff", json!({}));
    rig.state.settings.borrow_mut().max_editable_size_mb = limit;
    rig.check_answer("show_diff, too large", &answer, false, "larger than");
    let names = rig.review.clone().map(|(_, names)| names);
    let want = ["In the tab", "On disk"].map(String::from);
    rig.check("show_diff, too large: the two sides", names, Some(want));

    // The file is gone: not reloaded, the answer says so at once, and the
    // user is told that the tab has the old text.
    rig.open(false);
    std::fs::remove_file(&rig.file).unwrap();
    let answer = rig.call("reload_file", json!({}));
    rig.check_answer(
        "reload_file, no file",
        &answer,
        false,
        "Error reloading file",
    );
    let old = (TEXT.to_string(), false);
    rig.check("reload_file, no file: the tab", rig.tab(), old);
    let toasts = rig.toasts.len();
    rig.check("reload_file, no file: the toasts", toasts, 1);

    // The notice fits the narrowest window, whatever the name.
    let short = std::mem::replace(&mut rig.file, root.join("x"));
    let names = ["W".repeat(200), "i".repeat(200), "ملاحظات".repeat(17)];
    for name in names.map(|name| name + ".txt") {
        rig.file = root.join(&name);
        rig.open(false);
        std::fs::remove_file(&rig.file).unwrap();
        rig.call("reload_file", json!({}));
        let notice = rig.toasts.pop().unwrap_or_default();
        let toast = Message::ToastShow(ToastLevel::Warning, notice.clone());
        dispatch::handle_toast(toast, &mut rig.lw);
        let label = rig.lw.toast.widget();
        fltk::draw::set_font(label.label_font(), label.label_size());
        let (width, _) = fltk::draw::measure(&label.label(), false);
        let narrowest = ui::menu::menu_bar_min_width(&rig.state.menu);
        if width > narrowest {
            rig.wrong.push(format!(
                "the notice is {width} px wide, the window {narrowest}: {notice}"
            ));
        }
        // The words first: the line runs from left to right for any name.
        let start = format!("Not reloaded: {}", name.chars().next().unwrap());
        if !notice.starts_with(&start) || !notice.contains('…') || !notice.ends_with(".txt") {
            rig.wrong.push(format!("the notice: {notice}"));
        }
    }
    rig.file = short;

    // Not open.
    rig.state.tab_manager.clear();
    let answer = rig.call("reload_file", json!({}));
    rig.check_answer("reload_file, not open", &answer, false, "file not open");

    // A tab without edits never keeps an old text without a word: the file
    // is written while a preview, or a diff, is open, then that is closed.
    rig.open(false);
    let edit = json!({"old_string": "two", "new_string": "two, changed", "decision_fifo": ""});
    rig.call("preview_edit", edit);
    rig.write(CHANGED);
    rig.close();
    let noticed = rig.noticed();
    rig.check("a preview closed: the change is noticed", noticed, true);
    rig.open(false);
    rig.write(CHANGED);
    rig.call("show_diff", json!({}));
    let noticed = rig.noticed();
    rig.check("show_diff: nothing more to notice", noticed, false);
    rig.write("one\n");
    rig.close();
    let noticed = rig.noticed();
    rig.check("a diff closed: the later change is noticed", noticed, true);

    // Nobody edited the tab; its file is deleted, which marks it as unsaved,
    // and comes back, as with a git checkout away and back.
    for (text, comes_back) in [(CHANGED, true), (TEXT, false)] {
        rig.open(false);
        std::fs::remove_file(&rig.file).unwrap();
        rig.state.check_and_reload_external_changes();
        let gone = (TEXT.to_string(), true);
        rig.check("deleted: the tab", rig.tab(), gone);
        let noticed = rig.noticed();
        rig.check("deleted: told once", noticed, false);
        rig.write(text);
        let answer = rig.call("reload_file", json!({}));
        rig.check_answer("back again", &answer, false, UNSAVED);
        let noticed = rig.noticed();
        let what = format!("back again, another text {comes_back}: noticed");
        rig.check(&what, noticed, comes_back);
        // "Keep Mine", as the question does.
        let now = DiskState::now(&rig.file);
        rig.state
            .tab_manager
            .active_doc_mut()
            .unwrap()
            .keep_mine(now);
        let noticed = rig.noticed();
        rig.check("back again: asked once", noticed, false);
        rig.write("one\n");
        let noticed = rig.noticed();
        rig.check("back again: a later change is noticed", noticed, true);
    }

    // A tab for a new file knows no file: one that is there now is not
    // reported. A save asks before it replaces it (T0236).
    rig.state.tab_manager.clear();
    rig.file = root.join("new.txt");
    let open = Message::DeferredOpenCliFile(rig.file.display().to_string());
    dispatch::handle_deferred(open, &mut rig.state, &mut rig.lw, true);
    let doc = rig.state.tab_manager.active_doc().unwrap();
    let knows = (doc.file_path.is_some(), doc.disk.clone());
    rig.check("a new file: the tab", knows, (true, DiskState::NoFile));
    rig.write(TEXT);
    let noticed = rig.noticed();
    rig.check("a new file, there now: noticed", noticed, false);

    assert!(rig.wrong.is_empty(), "\n  {}", rig.wrong.join("\n  "));
}
