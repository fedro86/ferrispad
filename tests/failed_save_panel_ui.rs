//! T0271: why a plugin's save hook failed shows in the diagnostics panel of
//! the tab it is about, until the next save of that tab goes well, and next
//! to what a lint plugin found.
//!
//! The real main window, the app's own Messages and two plugins. Needs a
//! display, as `tests/zoom_wheel.rs`; Linux only, as the other tests with
//! `dispatch.rs`. One test function on purpose: fltk-rs pins its "UI thread"
//! to the first thread that creates a window.

#![cfg(target_os = "linux")]

#[allow(dead_code)] // the handlers of the messages this test never sends
#[path = "../src/dispatch.rs"]
mod dispatch;
mod support;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

// `dispatch.rs` finds them at the root of its crate, as in `main.rs`.
use ferris_pad::{app, ui};

use app::domain::document::{DocumentId, FileText};
use app::domain::messages::Message;
use app::domain::settings::{AppSettings, TreePanelPosition};
use app::services::disk_state::DiskState;
use app::services::window_geometry::ScreenRect;
use app::state::AppState;
use fltk::app::Receiver;
use fltk::browser::HoldBrowser;
use fltk::button::Button;
use fltk::frame::Frame;
use fltk::group::Group;
use fltk::prelude::*;
use support::ui_layout::display_available;
use ui::main_window::{LayoutWidgets, build_main_window};

/// The words of the tab's text say what each does at a save.
const BROKEN: &str = r#"
local M = { name = "demo-broken", version = "0.1.0", description = "test" }
function M.on_document_save(_, _, content)
  if content:find("fail") then error("no luck") end
end
return M
"#;
const LINT: &str = r#"
local M = { name = "lint", version = "0.1.0", description = "test" }
function M.on_document_lint(_, _, content)
  if content:find("found") then
    return { diagnostics = { { line = 1, message = "unused", level = "warning" } } }
  end
  if content:find("passed") then return { diagnostics = {} } end
end
return M
"#;

// The folder is not the plugin's name; line 4 of the file calls `error`.
const FAILED: &str = "Line 1: broken/init.lua:4: no luck [demo-broken]";
const FOUND: &str = "Line 1: unused [lint]";

struct Rig {
    state: AppState,
    lw: LayoutWidgets,
    messages: Receiver<Message>,
    dir: std::path::PathBuf,
    wrong: Vec<String>,
}

#[test]
fn a_failed_save_hook_shows_on_its_own_tab() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function. Keeps
    // AppState away from the user's real folders.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    for (folder, source) in [("broken", BROKEN), ("lint", LINT)] {
        let plugin = root.path().join("config/ferrispad/plugins").join(folder);
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(plugin.join("init.lua"), source).unwrap();
    }
    if !display_available() {
        return;
    }
    let mut rig = rig(root.path());

    // A tab closed with Save, in front and behind another one.
    for front in [true, false] {
        let [a, b, c] = ["a.txt", "b.txt", "c.txt"].map(|name| rig.open(name));
        rig.send(Message::TabSwitch(a));
        rig.edit("fail");
        if !front {
            rig.send(Message::TabSwitch(c));
        }
        rig.close_with_save(a);
        for tab in [b, c, b] {
            rig.send(Message::TabSwitch(tab));
            rig.check(&format!("another tab, in front: {front}"), &[]);
        }
        rig.send(Message::TabClose(b));
        rig.send(Message::TabClose(c));
    }

    // The last tab: with what its save says, and with what was there.
    for text in ["fail", "found"] {
        let a = rig.open("a.txt");
        rig.edit(text);
        rig.close_with_save(a);
        rig.check(&format!("the start page, after {text:?}"), &[]);
        let a = rig.open("a.txt");
        rig.save(text);
        rig.send(Message::TabClose(a));
        rig.check(&format!("the start page, {text:?} saved before"), &[]);
    }

    // The next save of the same tab. Nothing is said of a lint that did not
    // run, and what one found stays.
    for (texts, rows) in [
        (&["fail"][..], &[FAILED][..]),
        (&["fail", "good"], &[]),
        (&["passed", "fail", "good"], &[]),
        (&["fail", "passed"], &["All checks passed"]),
        (&["fail", "fail found"], &[FAILED, FOUND]),
        (&["found", "fail"], &[FAILED, FOUND]),
        (&["found", "fail", "good"], &[FOUND]),
        (&["fail found", "good"], &[FOUND]),
        (&["found", "good"], &[FOUND]),
    ] {
        let a = rig.open("a.txt");
        for text in texts {
            rig.save(text);
        }
        rig.check(&format!("saves of {texts:?}"), rows);
        if !rows.contains(&"All checks passed") {
            let b = rig.open("b.txt");
            rig.check("the tab next to it", &[]);
            rig.send(Message::TabSwitch(a));
            if texts != ["passed", "fail", "good"] {
                rig.check(&format!("back, after saves of {texts:?}"), rows);
            }
            rig.send(Message::TabClose(b));
        }
        rig.send(Message::TabClose(a));
    }

    // Another text in the same tab, or another session.
    let a = rig.open("a.txt");
    rig.save("fail found");
    rig.send(Message::FileReload);
    rig.check("a reload", &[]);
    rig.save("fail found");
    rig.state.switch_session("other");
    rig.handle_messages();
    rig.check("another session", &[]);
    assert!(rig.state.tab_manager.doc_by_id(a).is_none());

    // What draws the same text again shows nothing that was hidden.
    rig.open("b.txt");
    rig.save("passed");
    rig.send(Message::DiagnosticsClear);
    for _ in 0..2 {
        rig.state.toggle_highlighting();
        rig.handle_messages();
        rig.check("the green bar gone, then another look", &[]);
    }

    // With tabs off the one document takes the next text.
    rig.state.tabs_enabled = false;
    rig.state.settings.borrow_mut().large_file_warning_mb = 1;
    // Over 1 MB; its last 10,000 lines are not.
    let large = rig.dir.join("large.txt");
    std::fs::write(&large, format!("{:099}\n", 0).repeat(12_000)).unwrap();
    let small = rig.dir.join("small.txt");
    std::fs::write(&small, "text\n").unwrap();
    let open = |path: &Path| Message::DeferredOpenFile(path.to_string_lossy().into_owned());
    for (what, message, max_mb, answer) in [
        ("New", Message::FileNew, 100, None),
        ("a file", open(&small), 100, None),
        ("a large file", open(&large), 100, Some("Open")),
        (
            "a part of a file",
            open(&large),
            1,
            Some("Open Tail (last 10,000 lines, editable)"),
        ),
    ] {
        rig.state.settings.borrow_mut().max_editable_size_mb = max_mb;
        // The document opened last has the large text, or a part.
        rig.send(open(&small));
        rig.save("fail found");
        rig.check("tabs off", &[FAILED, FOUND]);
        match answer {
            Some(answer) => rig.send_and_answer(message, answer),
            None => rig.send(message),
        }
        let text = rig.state.tab_manager.active_doc().unwrap().buffer.length();
        assert_eq!(text > 900_000, answer.is_some(), "{what}: {text} bytes");
        rig.check(&format!("tabs off, {what}"), &[]);
    }
    assert!(rig.wrong.is_empty(), "\n{}", rig.wrong.join("\n"));
}

fn rig(root: &Path) -> Rig {
    let (sender, messages) = fltk::app::channel::<Message>();
    let mut w = build_main_window(
        true,
        &sender,
        TreePanelPosition::default(),
        ScreenRect::new(0, 0, 1000, 700),
    );
    let settings = AppSettings {
        tabs_enabled: true,
        plugins_enabled: true,
        ..AppSettings::default()
    };
    let mut state = AppState::new(
        w.editor_container,
        w.wind.clone(),
        w.menu.clone(),
        w.flex.clone(),
        w.update_banner_frame.clone(),
        sender,
        Rc::new(RefCell::new(settings)),
        false,
        false,
        false,
        true,
        w.tab_bar,
        "default".to_string(),
    );
    state.tab_manager.clear();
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
    let dir = root.join("files");
    std::fs::create_dir_all(&dir).unwrap();
    Rig {
        state,
        lw,
        messages,
        dir,
        wrong: Vec::new(),
    }
}

/// The button of `group` that reads `label`.
fn button(group: &Group, label: &str) -> Option<Button> {
    (0..group.children())
        .filter_map(|i| group.child(i))
        .find_map(|w| match w.as_group() {
            Some(sub) => button(&sub, label),
            None => Button::from_dyn_widget(&w).filter(|b| b.label() == label),
        })
}

impl Rig {
    fn open(&mut self, name: &str) -> DocumentId {
        let path = self.dir.join(name);
        std::fs::write(&path, "text\n").unwrap();
        let id = self.state.tab_manager.add_from_file(
            path.to_string_lossy().into_owned(),
            &FileText::from_file("text\n".to_string()),
        );
        let doc = self.state.tab_manager.doc_by_id_mut(id).unwrap();
        doc.set_disk(DiskState::stat(&path));
        self.state.switch_to_document(id);
        self.handle_messages();
        id
    }

    fn edit(&mut self, text: &str) {
        let doc = self.state.tab_manager.active_doc().unwrap();
        doc.buffer.clone().set_text(text);
        assert!(doc.is_dirty());
    }

    fn save(&mut self, text: &str) {
        self.edit(text);
        self.state.file_save();
        assert!(!self.state.tab_manager.active_doc().unwrap().is_dirty());
        self.handle_messages();
    }

    /// The tab's close button, and Save in the question that follows.
    fn close_with_save(&mut self, id: DocumentId) {
        self.send_and_answer(Message::TabClose(id), "Save");
        assert!(self.state.tab_manager.doc_by_id(id).is_none());
    }

    /// Handles `message`, and presses `answer` in the dialog it opens.
    fn send_and_answer(&mut self, message: Message, answer: &'static str) {
        let asked = Rc::new(RefCell::new(0));
        let seen = asked.clone();
        let watch = fltk::app::add_timeout3(0.05, move |timeout| {
            // The window that shows the progress of a load has no answer.
            if let Some(mut window) = fltk::app::modal()
                && window.label() != "Loading File"
            {
                *seen.borrow_mut() += 1;
                match button(&window.as_group().unwrap(), answer) {
                    Some(mut button) => button.do_callback(),
                    None => window.hide(),
                }
            }
            fltk::app::repeat_timeout3(0.05, timeout);
        });
        self.send(message);
        fltk::app::remove_timeout3(watch);
        assert_eq!(*asked.borrow(), 1, "the question");
    }

    /// Handles `message` and every one that follows, as the app's loop does.
    fn send(&mut self, message: Message) {
        self.handle(message);
        self.handle_messages();
    }

    fn handle_messages(&mut self) {
        while let Some(message) = self.messages.recv() {
            self.handle(message);
        }
    }

    fn handle(&mut self, message: Message) {
        let (state, lw) = (&mut self.state, &mut self.lw);
        match message {
            Message::TabSwitch(_) | Message::TabClose(_) => {
                dispatch::handle_tab(message, state, lw);
            }
            Message::DiagnosticsUpdate | Message::DiagnosticsClear => {
                dispatch::handle_diagnostic(message, state, lw);
            }
            Message::FileNew | Message::FileReload => {
                dispatch::handle_file(message, state);
            }
            Message::DeferredOpenFile(_) => {
                let tabs_enabled = state.tabs_enabled;
                dispatch::handle_deferred(message, state, lw, tabs_enabled);
            }
            _ => {}
        }
        dispatch::sync_start_page(state, lw);
    }

    /// The panel shows `rows`, or is hidden when there are none.
    fn check(&mut self, when: &str, rows: &[&str]) {
        let panel = self.lw.diagnostic_panel.widget();
        let header = Frame::from_dyn_widget(&panel.child(0).unwrap()).unwrap();
        let browser = HoldBrowser::from_dyn_widget(&panel.child(1).unwrap()).unwrap();
        let shown: Vec<String> = if !panel.visible() {
            Vec::new()
        } else if browser.size() == 0 {
            vec![header.label()]
        } else {
            (1..=browser.size())
                .filter_map(|row| browser.text(row))
                .collect()
        };
        let same = shown.len() == rows.len()
            && shown
                .iter()
                .zip(rows)
                .all(|(shown, row)| shown.ends_with(row));
        if !same {
            self.wrong
                .push(format!("{when}:\n  shown: {shown:?}\n  right: {rows:?}"));
        }
    }
}
