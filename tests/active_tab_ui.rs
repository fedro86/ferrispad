//! T0269: when a split or diff tab closes, by whatever way, the tab of the
//! document in front is drawn as the active one. T0270: a review that ends
//! after another view took its place leaves that view alone. T0273: the last
//! document closes, and a split tab stays alone in the window. T0274: a plugin's
//! view is about the document that it was opened for, whichever is active.
//!
//! The real main window, the app's own Messages, handled by the code of
//! `main.rs`'s loop (`src/dispatch.rs`), and the real MCP tools. What is
//! checked is the tab bar's pixels. Needs a display: skipped without one
//! unless `FERRISPAD_REQUIRE_UI_TESTS=1` (the gates and CI). One test
//! function on purpose: fltk-rs pins its "UI thread" to the first thread that
//! creates a window.

#![cfg(target_os = "linux")]

#[allow(dead_code)] // the handlers of the messages this test never sends
#[path = "../src/dispatch.rs"]
mod dispatch;
mod support;

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

// `dispatch.rs` finds them at the root of its crate, as in `main.rs`.
use ferris_pad::{app, ui};

use app::domain::document::{Document, DocumentId};
use app::domain::messages::Message;
use app::domain::reading_order::ReadingOrder;
use app::domain::settings::{AppSettings, TreePanelPosition};
use app::mcp::tools;
use app::plugins::widgets::{SplitDisplayMode, SplitPane, SplitViewRequest};
use app::services::file_size::{FilePart, PartKind};
use app::services::session::{SessionRestore, load_session};
use app::services::shortcut_registry::ShortcutRegistry;
use app::services::window_geometry::ScreenRect;
use app::state::{AppState, window_title};
use fltk::prelude::*;
use serde_json::json;
use support::pixels::Pixels;
use support::ui_layout::display_available;
use ui::main_window::{LayoutWidgets, build_main_window};
use ui::toast::{Toast, ToastLevel};

const TEXT: &str = "one\ntwo\n";
/// The heights of the editor, the split panel and the divider, and the tabs.
type Layout = (i32, i32, i32, Vec<bool>);
/// Accept puts the view's right-hand text in the document. With the file
/// both.txt or two.txt it opens another one, and the plugin below a view.
const PLUGIN: &str = r#"
local M = { name = "test", version = "1.0.0", description = "accepts" }
function M.on_document_open(api, path)
  if path and (path:match("both%.txt$") or path:match("two%.txt$")) then return { open_file = "beside.txt" } end
end
function M.on_widget_action(api, widget_type, action, session_id, data)
  return { modified_content = data.right_content }
end
return M
"#;
/// Its view opens from its menu item, alone or with a file, with the file
/// hook.txt, with a file for own.txt and two.txt, and at a save of lint.txt, which opens no
/// file. Accept puts in the document what the
/// plugin reads of it with its name, or the same text, or nothing. What it was told
/// last is in a notice.
const ABOUT: &str = r#"
local M = { name = "about", version = "1.0.0", description = "a view of a document" }
local told, returns = "nothing", "changed"
local split = { title = "about", display_mode = "tab",
  left = { content = "old\n" }, right = { content = "new\n" } }
function M.on_document_open(api, path)
  if path and (path:match("hook%.txt$") or path:match("both%.txt$")) then return { split_view = split } end
  if path and path:match("two%.txt$") then return { split_view = split, open_file = "opened.txt" } end
  if path and path:match("own%.txt$") then return { split_view = split, open_file = "beside.txt" } end
end
function M.on_document_lint(api, path)
  if path:match("lint%.txt$") then return { split_view = split, open_file = "opened.txt" } end
end
function M.on_menu_action(api, action)
  local file = action:match("^open (.+)$")
  if file or action == "view" then return { split_view = split, open_file = file } end
  local what = action:match("^return (.+)$")
  if what then returns = what return end
  return { status_message = { level = "info", text = told } }
end
function M.on_widget_action(api, widget_type, action, session_id, data)
  local path = api:get_file_path()
  local name = path and path:match("[^/]+$") or "no path"
  local text = api:get_text()
  told = action .. " " .. name .. ", "
    .. (text or action == "reject" and data.right_content or "no text"):gsub("\n", "|")
  if returns == "nothing" then return end
  if returns == "same" then return { modified_content = text } end
  return { modified_content = name .. "\n" .. (text or "no text") }
end
return M
"#;
/// Why an Accept changed nothing: there is no document for it.
const NO_DOCUMENT: &str = "Not changed: no document for this view";
/// A tab drawn as active, and one that is not.
const ON: bool = true;
const OFF: bool = false;

#[test]
fn the_document_in_front_has_the_active_tab() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function. Keeps
    // AppState away from the user's real folders.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if !display_available() {
        return;
    }
    let plugin = root.path().join("config/ferrispad/plugins/test");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(plugin.join("init.lua"), PLUGIN).unwrap();
    let about = root.path().join("config/ferrispad/plugins/about");
    std::fs::create_dir_all(&about).unwrap();
    std::fs::write(about.join("init.lua"), ABOUT).unwrap();
    let mut rig = Rig::new();
    let dir = root.path();
    rig.open_file(dir, "a.txt");
    rig.open_file(dir, "b.txt");
    rig.check("two documents", &[OFF, ON]);

    // A review by an MCP client, closed in each way there is.
    rig.review(dir);
    rig.check("a review", &[OFF, OFF, OFF]);
    rig.call("reload_file", json!({"path": dir.join("b.txt")}));
    rig.check("a review, reload_file", &[OFF, ON]);

    rig.review(dir);
    rig.send(Message::SplitViewReject(rig.session));
    rig.check("a review, its close button or Reject", &[OFF, ON]);

    rig.review(dir);
    rig.send(Message::SplitViewAccept(rig.session));
    rig.check("a review, Accept", &[OFF, ON]);

    // A plugin's view.
    rig.plugin_view(SplitDisplayMode::Tab);
    rig.check("a plugin's tab", &[OFF, OFF, OFF]);
    rig.send(Message::SplitViewReject(rig.session));
    rig.check("a plugin's tab, Reject", &[OFF, ON]);

    rig.plugin_view(SplitDisplayMode::Tab);
    rig.send(Message::SplitViewAccept(rig.session));
    rig.check("a plugin's tab, Accept", &[OFF, ON]);

    rig.plugin_view(SplitDisplayMode::Tab);
    rig.send(Message::SplitViewToggleMode(rig.session));
    rig.check("a plugin's tab, Panel Mode", &[OFF, ON]);
    rig.send(Message::SplitViewToggleMode(rig.session));
    rig.check("a plugin's tab, Tab Mode", &[OFF, OFF, OFF]);

    rig.plugin_view(SplitDisplayMode::Panel);
    rig.check("a docked view in the tab's place", &[OFF, ON]);
    rig.send(Message::SplitViewReject(rig.session));
    rig.check("a docked view, closed", &[OFF, ON]);

    rig.views_end(dir);

    // Behind the tab of another document when it closes.
    rig.review(dir);
    let first = rig.state.tab_manager.documents()[0].id;
    rig.send(Message::TabSwitch(first));
    rig.check("a review behind a document", &[ON, OFF, OFF]);
    rig.send(Message::SplitViewReject(rig.session));
    rig.check("a review behind a document, closed", &[ON, OFF]);

    // The document in front changes while the tab covers it.
    rig.review(dir);
    rig.open_file(dir, "c.txt");
    rig.check("a document opened over a review", &[OFF, OFF, ON, OFF]);
    rig.send(Message::SplitViewReject(rig.session));
    rig.check("a document opened over a review, closed", &[OFF, OFF, ON]);

    rig.review(dir);
    rig.send(Message::TabCloseActive);
    rig.check("a review, Close Tab", &[OFF, OFF, ON]);

    rig.review(dir);
    let active = rig.state.tab_manager.active_id().unwrap();
    rig.send(Message::TabClose(active));
    rig.check("its document closed", &[OFF, OFF, OFF]);
    rig.send(Message::SplitViewReject(rig.session));
    rig.check("its document closed, then the review", &[OFF, ON]);

    rig.views_of_documents(dir);
    rig.last_document_closes(dir);

    rig.lw.wind.hide();
    let mut start = Rig::new();
    start.views_at_the_start(dir);
    rig.wrong.append(&mut start.wrong);
    start.lw.wind.hide();

    // T0270, with tabs off.
    let mut no_tabs = Rig::with_tabs(false);
    no_tabs.open_file(dir, "b.txt");
    no_tabs.views_end(dir);
    no_tabs.view_of_a_replaced_document(dir);
    let wrong = no_tabs
        .wrong
        .iter()
        .map(|wrong| format!("tabs off: {wrong}"));
    rig.wrong.extend(wrong);

    assert!(rig.wrong.is_empty(), "\n{}", rig.wrong.join("\n"));
}

struct Rig {
    state: AppState,
    lw: LayoutWidgets,
    receiver: fltk::app::Receiver<Message>,
    /// The split view shown last.
    session: u32,
    notices: Vec<String>,
    wrong: Vec<String>,
}

impl Rig {
    fn new() -> Self {
        Self::with_tabs(true)
    }

    fn with_tabs(tabs_enabled: bool) -> Self {
        let settings = AppSettings {
            tabs_enabled,
            plugins_enabled: true,
            ..AppSettings::default()
        };
        fltk::app::set_visible_focus(false);
        let (sender, receiver) = fltk::app::channel::<Message>();
        let mut w = build_main_window(
            tabs_enabled,
            &sender,
            TreePanelPosition::default(),
            ScreenRect::new(0, 0, 1000, 700),
        );
        let registry = ShortcutRegistry::from_settings(&settings.shortcut_overrides);
        ui::menu::build_menu(
            &mut w.menu,
            &sender,
            &settings,
            false,
            tabs_enabled,
            &registry,
        );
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
            tabs_enabled,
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
        let mut rig = Self {
            state,
            lw,
            receiver,
            session: 0,
            notices: Vec::new(),
            wrong: Vec::new(),
        };
        // The empty document of the launch. With tabs off the file replaces it.
        if tabs_enabled && let Some(id) = rig.state.tab_manager.lone_empty_untitled() {
            rig.state.tab_manager.remove(id);
        }
        dispatch::retheme_panels(&mut rig.state, &mut rig.lw);
        rig
    }

    fn open_file(&mut self, dir: &Path, name: &str) {
        let path = dir.join(name);
        std::fs::write(&path, TEXT).unwrap();
        self.send(Message::DeferredOpenCliFile(path.display().to_string()));
    }

    /// Handles `msg` and the messages it leads to, as the main loop does.
    fn send(&mut self, msg: Message) {
        let mut next = Some(msg);
        while let Some(msg) = next {
            let (state, lw) = (&mut self.state, &mut self.lw);
            let keyboard = dispatch::Keyboard::before(&msg, state, lw);
            match msg {
                Message::DeferredOpenCliFile(_)
                | Message::DeferredOpenFile(_)
                | Message::DeferredSessionRestore
                | Message::DeferredPluginHooks { .. } => {
                    dispatch::handle_deferred(msg, state, lw, true);
                }
                Message::FileNew => {
                    dispatch::handle_file(msg, state);
                }
                Message::TabSwitch(_)
                | Message::TabClose(_)
                | Message::TabCloseActive
                | Message::TabGroupCreate(_)
                | Message::TabGroupClose(_) => {
                    dispatch::handle_tab(msg, state, lw);
                }
                Message::SessionSwitchTo(_) => dispatch::handle_session(msg, state, lw),
                Message::DiagnosticsUpdate => dispatch::handle_diagnostic(msg, state, lw),
                Message::McpRequest { .. } => dispatch::handle_mcp(msg, state),
                Message::SplitViewShow { session_id, .. } => {
                    self.session = session_id;
                    dispatch::handle_split_view(msg, state, lw);
                }
                Message::SplitViewAccept(_)
                | Message::SplitViewReject(_)
                | Message::SplitViewToggleMode(_)
                | Message::DiffTabActivate(_) => dispatch::handle_split_view(msg, state, lw),
                Message::ToastShow(_, text) => self.notices.push(text),
                _ => {}
            }
            dispatch::sync_start_page(&mut self.state, &mut self.lw);
            keyboard.after(&mut self.state, &mut self.lw);
            dispatch::sync_min_window_size(&mut self.state, &mut self.lw);
            next = self.receiver.recv();
        }
    }

    /// Handles the messages that are waiting.
    fn receive(&mut self) {
        while let Some(msg) = self.receiver.recv() {
            self.send(msg);
        }
    }

    /// Calls an MCP tool, as a client does.
    fn call(&mut self, tool: &str, arguments: serde_json::Value) {
        let params = json!({"name": tool, "arguments": arguments});
        let reply = tools::handle_call(&json!(1), &params, &mut self.state);
        assert!(!reply.contains("\"error\""), "{tool}: {reply}");
        self.receive();
    }

    /// An MCP client proposes an edit of b.txt.
    fn review(&mut self, dir: &Path) {
        let edit = json!({"path": dir.join("b.txt"), "old_string": "two", "new_string": "2"});
        self.call("preview_edit", edit);
    }

    fn plugin_view(&mut self, display_mode: SplitDisplayMode) {
        let side = |label: &str| SplitPane {
            content: TEXT.to_string(),
            label: label.to_string(),
            line_numbers: true,
            read_only: true,
            highlights: Vec::new(),
        };
        let active = self.state.tab_manager.active_doc();
        let document = active.map(Document::viewed);
        let sessions = &mut self.state.widget.widget_manager;
        let session_id = sessions.create_split_view_session("test", document);
        self.send(Message::SplitViewShow {
            session_id,
            plugin_name: "test".to_string(),
            request: SplitViewRequest {
                title: "a view".to_string(),
                left: side("before"),
                right: side("after"),
                actions: Vec::new(),
                display_mode,
            },
        });
    }

    /// T0274: each view is about hook.txt, mine.txt or another one, and a
    /// document that it is not about is active, or nothing is left of its own.
    fn views_of_documents(&mut self, dir: &Path) {
        self.open_file(dir, "other.txt");
        let other = self.state.tab_manager.active_id().unwrap();
        self.state.active_buffer().set_text("unsaved\n");
        self.open_file(dir, "mine.txt");
        let mine = self.state.tab_manager.active_id().unwrap();
        self.open_file(dir, "hook.txt");
        let hook = self.state.tab_manager.active_id().unwrap();
        self.send(Message::SplitViewReject(self.session));

        // The ticket's case.
        self.view_of(mine);
        self.accept_over(other);
        self.check_doc("Accept", mine, "mine.txt\none\ntwo\n");
        self.check_doc("Accept, the active one", other, "unsaved\n");
        self.check_active("Accept", mine);
        let tabs = self.tabs();
        let front = tabs.iter().position(|&on| on) == Some(tabs.len() - 2);
        if !front || tabs[tabs.len() - 1] {
            self.wrong.push(format!("Accept: the tabs are {tabs:?}"));
        }
        // It has unsaved changes, and one Undo takes them back.
        let doc = self.state.tab_manager.doc_by_id(mine).unwrap();
        let (dirty, mut buffer) = (doc.is_dirty(), doc.buffer.clone());
        if !dirty {
            self.wrong.push("Accept: no unsaved changes".to_string());
        }
        let _ = buffer.undo();
        self.check_doc("Accept, Undo", mine, TEXT);

        // A text that it has already changes nothing, the front included.
        buffer.set_text("mine.txt\none\ntwo\n");
        self.view_of(mine);
        self.menu("return same");
        self.accept_over(other);
        self.menu("return changed");
        self.check_active("Accept of the same text", other);

        // A hook of a document behind the active one opens the view.
        self.send(Message::TabSwitch(other));
        self.send(Message::DeferredPluginHooks {
            path: dir.join("hook.txt").display().to_string(),
            content: TEXT.to_string(),
        });
        self.accept_over(other);
        self.check_doc("a hook's view, Accept", hook, "hook.txt\none\ntwo\n");
        self.check_doc("a hook's view, Accept, the active one", other, "unsaved\n");

        // Reject tells the plugin the document but no text, and changes none.
        self.view_of(mine);
        self.send(Message::TabSwitch(other));
        self.send(Message::SplitViewReject(self.session));
        self.check_doc("Reject", mine, "mine.txt\none\ntwo\n");
        self.check_doc("Reject, the active one", other, "unsaved\n");
        self.check_active("Reject", other);
        self.notices.clear();
        self.menu("told");
        self.check_notices(
            "Reject: the plugin knows",
            &["About: reject mine.txt, no text"],
        );

        // The plugin reads the text in the editor, not the file, which another
        // program wrote.
        std::fs::write(dir.join("mine.txt"), "disk\n").unwrap();
        self.state
            .tab_manager
            .doc_by_id(mine)
            .unwrap()
            .buffer
            .clone()
            .set_text("edited\n");
        self.view_of(mine);
        self.accept_over(other);
        self.check_doc("an unsaved edit, Accept", mine, "mine.txt\nedited\n");

        // Save As gives it another path, where no file is yet.
        self.view_of(mine);
        let doc = self.state.tab_manager.doc_by_id_mut(mine).unwrap();
        doc.set_path(dir.join("new name.txt").display().to_string());
        self.accept_over(other);
        self.check_doc("Save As, Accept", mine, "new name.txt\nmine.txt\nedited\n");

        // It is closed.
        self.view_of(mine);
        let doc = self.state.tab_manager.doc_by_id(mine).unwrap();
        doc.mark_clean();
        self.send(Message::TabClose(mine));
        self.notices.clear();
        self.accept_over(other);
        self.check_doc("its document closed, Accept", other, "unsaved\n");
        self.check_notices("its document closed, Accept", &[NO_DOCUMENT]);
        self.check_fits(NO_DOCUMENT);
        if self.lw.split_panel.is_visible() {
            self.wrong
                .push("its document closed: the view stays".into());
        }
        // Also when the plugin has nothing to say, as Git Diff.
        self.open_file(dir, "mine.txt");
        let mine = self.state.tab_manager.active_id().unwrap();
        self.view_of(mine);
        self.send(Message::TabClose(mine));
        self.menu("return nothing");
        self.notices.clear();
        self.accept_over(other);
        self.check_notices("closed, the plugin returns nothing, Accept", &[NO_DOCUMENT]);
        self.menu("return changed");

        self.views_with_a_file(dir, other);

        // A part of a file: the plugin reads what the tab has.
        self.open_file(dir, "part.txt");
        let part = FilePart::new(4, b"two\n", PartKind::Tail { lines: 1 });
        let doc = self.state.tab_manager.active_doc_mut().unwrap();
        doc.set_part(part);
        doc.buffer.set_text("two\n");
        doc.mark_clean();
        self.menu("view");
        self.send(Message::SplitViewAccept(self.session));
        self.check_text("a part, Accept", "two\n");
        self.notices.clear();
        self.menu("told");
        self.check_notices("a part", &["About: accept part.txt, two|"]);

        // A check at a save, which is about the document that is saved.
        self.open_file(dir, "lint.txt");
        self.state.file_save();
        self.receive();
        self.send(Message::SplitViewAccept(self.session));
        self.check_text("a check's view, Accept", "lint.txt\none\ntwo\n");

        // The panes have the order of the view's document, not of the active one.
        let doc = self.state.tab_manager.doc_by_id_mut(hook).unwrap();
        doc.reading_order = ReadingOrder::RightToLeft;
        self.send(Message::DeferredPluginHooks {
            path: dir.join("hook.txt").display().to_string(),
            content: TEXT.to_string(),
        });
        self.check_panes("a hook's view");
        self.send(Message::SplitViewReject(self.session));
    }

    /// One answer with a view and a file to open: the view is about that file.
    fn views_with_a_file(&mut self, dir: &Path, other: DocumentId) {
        std::fs::write(dir.join("opened.txt"), TEXT).unwrap();
        self.send(Message::TabSwitch(other));
        self.menu("open opened.txt");
        let opened = self.state.tab_manager.active_id().unwrap();
        self.accept_over(other);
        self.check_doc("with a file, Accept", opened, "opened.txt\none\ntwo\n");
        self.check_doc("with a file, Accept, the active one", other, "unsaved\n");

        // It is open already, and the panes get its order when it comes.
        let doc = self.state.tab_manager.doc_by_id_mut(opened).unwrap();
        doc.buffer.set_text("open\n");
        doc.reading_order = ReadingOrder::RightToLeft;
        self.send(Message::TabSwitch(other));
        self.menu("open opened.txt");
        self.send(Message::DiffTabActivate(self.session));
        self.check_panes("with a file");
        self.accept_over(other);
        self.check_doc("with an open file, Accept", opened, "opened.txt\nopen\n");

        // Another plugin opens the file, when both are told of an open: the view
        // is about the document that they were told of.
        std::fs::write(dir.join("beside.txt"), TEXT).unwrap();
        self.open_file(dir, "both.txt");
        let beside = self.state.tab_manager.active_id().unwrap();
        let path = dir.join("both.txt").display().to_string();
        let both = self.state.tab_manager.find_by_path(&path).unwrap();
        self.accept_over(beside);
        self.check_doc(
            "another plugin's file, Accept",
            both,
            "both.txt\none\ntwo\n",
        );
        self.check_doc("another plugin's file, Accept, that one", beside, TEXT);

        // One plugin asks for both at an open.
        self.open_file(dir, "own.txt");
        let path = dir.join("own.txt").display().to_string();
        let own = self.state.tab_manager.find_by_path(&path).unwrap();
        self.accept_over(own);
        self.check_doc("its own file, Accept", beside, "beside.txt\none\ntwo\n");
        self.check_doc("its own file, Accept, the one before", own, TEXT);

        // And another plugin's file opens in the place of its own.
        self.open_file(dir, "two.txt");
        self.notices.clear();
        self.send(Message::SplitViewAccept(self.session));
        self.check_doc("two files, Accept", beside, "beside.txt\none\ntwo\n");
        self.check_notices("two files, Accept", &[NO_DOCUMENT]);

        // It does not open.
        self.send(Message::TabSwitch(other));
        self.menu("open missing.txt");
        self.notices.clear();
        self.accept_over(other);
        self.check_doc("with a missing file, Accept", other, "unsaved\n");
        self.check_notices("with a missing file, Accept", &[NO_DOCUMENT]);
        self.menu("open missing.txt");
        self.menu("return nothing");
        self.notices.clear();
        self.accept_over(other);
        self.check_notices("a missing file, the plugin returns nothing", &[NO_DOCUMENT]);
        self.menu("return changed");
    }

    /// The panes are laid out from the right already.
    fn check_panes(&mut self, what: &str) {
        let before = Pixels::of_window(&mut self.lw.wind);
        let panel = &mut self.lw.split_panel;
        panel.set_reading_order(ReadingOrder::RightToLeft);
        if Pixels::of_window(&mut self.lw.wind) != before {
            self.wrong
                .push(format!("{what}: the panes read from the left"));
        }
    }

    /// A view that is opened for no document, and one that the restore of a
    /// session opens.
    fn views_at_the_start(&mut self, dir: &Path) {
        self.menu("view");
        self.notices.clear();
        self.send(Message::SplitViewAccept(self.session));
        self.check_notices("no document, Accept", &[NO_DOCUMENT]);

        self.open_file(dir, "hook.txt");
        self.send(Message::SplitViewReject(self.session));
        let state = &mut self.state;
        state.settings.borrow_mut().session_restore = SessionRestore::SavedFiles;
        let (tabs, settings) = (&mut state.tab_manager, &state.settings);
        state
            .session
            .force_save(tabs, &state.editor, settings, None);
        state.tab_manager.clear();
        self.send(Message::DeferredSessionRestore);
        self.send(Message::SplitViewAccept(self.session));
        self.check_text("a restored file's view, Accept", "hook.txt\none\ntwo\n");
        self.state.settings.borrow_mut().session_restore = SessionRestore::Off;
    }

    /// With tabs off an open puts the file in the one document: the view is
    /// not about that file.
    fn view_of_a_replaced_document(&mut self, dir: &Path) {
        self.menu("view");
        self.send(Message::SplitViewAccept(self.session));
        self.check_text("Accept", "b.txt\none\ntwo\n");

        self.menu("view");
        self.state.tab_manager.active_doc().unwrap().mark_clean();
        self.open_file(dir, "next.txt");
        self.notices.clear();
        self.send(Message::SplitViewAccept(self.session));
        self.check_text("another file opened, Accept", TEXT);
        self.check_notices("another file opened, Accept", &[NO_DOCUMENT]);

        // The view's file waits for an answer about the unsaved changes, which
        // is Cancel.
        std::fs::write(dir.join("opened.txt"), TEXT).unwrap();
        self.state.active_buffer().set_text("unsaved\n");
        let asked = Rc::new(Cell::new(false));
        let seen = Rc::clone(&asked);
        fltk::app::add_timeout3(0.1, move |_| {
            if let Some(mut question) = fltk::app::modal() {
                seen.set(true);
                question.hide();
            }
        });
        self.menu("open opened.txt");
        assert!(asked.get(), "no question about the unsaved changes");
        self.notices.clear();
        self.send(Message::SplitViewAccept(self.session));
        self.check_text("the open was cancelled, Accept", "unsaved\n");
        self.check_notices("the open was cancelled, Accept", &[NO_DOCUMENT]);
    }

    /// An item of the "about" plugin's menu.
    fn menu(&mut self, action: &str) {
        let state = &mut self.state;
        state.widget.handle_plugin_menu_action(
            "about",
            action,
            &mut state.plugins,
            &mut state.tab_manager,
            &mut state.view,
        );
        self.receive();
    }

    /// The plugin's view, opened with document `id` active.
    fn view_of(&mut self, id: DocumentId) {
        self.send(Message::TabSwitch(id));
        self.menu("view");
    }

    /// Document `id` is chosen, then the view's tab, then Accept.
    fn accept_over(&mut self, id: DocumentId) {
        self.send(Message::TabSwitch(id));
        self.send(Message::DiffTabActivate(self.session));
        self.send(Message::SplitViewAccept(self.session));
    }

    fn check_doc(&mut self, what: &str, id: DocumentId, expected: &str) {
        let doc = self.state.tab_manager.doc_by_id(id).unwrap();
        let (name, text) = (doc.display_name.clone(), doc.buffer.text());
        if text != expected {
            let wrong = format!("{what}: {name} is {text:?}, not {expected:?}");
            self.wrong.push(wrong);
        }
    }

    fn check_active(&mut self, what: &str, id: DocumentId) {
        let doc = self.state.tab_manager.active_doc().unwrap();
        if doc.id != id || self.lw.split_panel.covers_editor() {
            let wrong = format!("{what}: {} is the active document", doc.display_name);
            self.wrong.push(wrong);
        }
    }

    fn check_notices(&mut self, what: &str, expected: &[&str]) {
        let notices = std::mem::take(&mut self.notices);
        if notices != expected {
            let wrong = format!("{what}: the notices are {notices:?}, not {expected:?}");
            self.wrong.push(wrong);
        }
    }

    /// T0273: the last document closes, with a split tab in front of it or
    /// behind it, or a docked view beside it.
    fn last_document_closes(&mut self, dir: &Path) {
        self.close_documents();
        self.start_page("no split view");

        // In front of the document: a plugin's view, by each way to close both.
        self.open_file(dir, "b.txt");
        self.plugin_view(SplitDisplayMode::Tab);
        self.lw.split_panel.take_focus();
        let min = self.lw.editor_min_size;
        let closed = self.state.tab_manager.active_id().unwrap();
        self.lw.diagnostic_panel.update_diagnostics(Vec::new());
        self.close_documents();
        self.alone("a plugin's tab");
        if self.lw.diagnostic_panel.current_height() > 0 {
            let wrong = "a plugin's tab: the closed document's diagnostics are there";
            self.wrong.push(wrong.to_string());
        }
        // A click that waited while the document closed.
        self.send(Message::TabSwitch(closed));
        self.alone("a plugin's tab, a click on the closed tab");
        self.lw.wind.resize(0, 0, 1300, 900);
        self.send(Message::MallocTrim); // any: the next turn of the loop
        self.alone("a plugin's tab, another window size");
        self.smallest_window("a plugin's tab", min);
        self.lw.wind.resize(0, 0, 1000, 700);
        self.send(Message::SplitViewReject(self.session));
        self.start_page("a plugin's tab, its close button");

        self.open_file(dir, "b.txt");
        self.plugin_view(SplitDisplayMode::Tab);
        let id = self.state.tab_manager.active_id().unwrap();
        self.send(Message::TabGroupCreate(id));
        let group = self.state.tab_manager.groups().last().unwrap().id;
        self.send(Message::TabGroupClose(group));
        self.alone("Close Group");
        self.send(Message::TabCloseActive);
        self.start_page("Close Group, Close Tab");

        // Behind the document: its tab is the one that is left.
        self.open_file(dir, "b.txt");
        self.plugin_view(SplitDisplayMode::Tab);
        let id = self.state.tab_manager.active_id().unwrap();
        self.send(Message::TabSwitch(id));
        let _ = self.state.editor.take_focus();
        self.close_documents();
        self.alone("a plugin's tab behind the document");

        // Docked, the start page is beside it, and back.
        self.send(Message::SplitViewToggleMode(self.session));
        self.docked("Panel Mode");
        self.send(Message::SplitViewToggleMode(self.session));
        self.alone("Panel Mode, Tab Mode");
        self.send(Message::SplitViewReject(self.session));
        self.start_page("Panel Mode, Tab Mode, closed");

        // Shown from the start page.
        self.plugin_view(SplitDisplayMode::Tab);
        self.alone("a plugin's tab from the start page");
        self.smallest_window("a plugin's tab from the start page", min);
        self.find_commands("a split tab alone", true);
        self.send(Message::SplitViewReject(self.session));
        self.start_page("a plugin's tab from the start page, closed");
        self.find_commands("the start page", false);
        self.start_page("the start page, the Find commands");

        // A docked view.
        self.open_file(dir, "b.txt");
        self.plugin_view(SplitDisplayMode::Panel);
        self.close_documents();
        self.docked("a docked view");
        self.send(Message::SplitViewReject(self.session));
        self.start_page("a docked view, closed");

        // A review: the client gets its answer.
        for (answer, reply) in [
            (Message::SplitViewAccept as fn(u32) -> Message, "accept\n"),
            (Message::SplitViewReject, "reject\n"),
        ] {
            self.open_file(dir, "b.txt");
            let fifo = dir.join("reply");
            let edit = json!({"path": dir.join("b.txt"), "old_string": "two",
                "new_string": "2", "decision_fifo": fifo});
            self.call("preview_edit", edit);
            self.close_documents();
            self.alone("a review");
            self.send(answer(self.session));
            let got = std::fs::read_to_string(&fifo).unwrap_or_default();
            if got != reply {
                let wrong = format!("a review: the reply is {got:?}, not {reply:?}");
                self.wrong.push(wrong);
            }
            self.start_page(&format!("a review, {reply:?}"));
        }

        // A document opens over the split tab, which stays in the bar.
        for (what, message) in [
            ("New", Message::FileNew),
            (
                "a file",
                Message::DeferredOpenCliFile(dir.join("b.txt").display().to_string()),
            ),
            ("another session", Message::SessionSwitchTo("other".into())),
        ] {
            self.plugin_view(SplitDisplayMode::Tab);
            self.alone(what);
            self.send(message);
            self.check(&format!("{what} over a split tab alone"), &[ON, OFF]);
            if self.lw.start_page.visible() || !self.state.editor.has_focus() {
                let wrong = format!("{what} over a split tab alone: not in the editor");
                self.wrong.push(wrong);
            }
            self.send(Message::DiffTabActivate(self.session));
            self.check(&format!("{what}, back to the split tab"), &[OFF, OFF]);
            self.send(Message::SplitViewReject(self.session));
            self.check(&format!("{what}, the split tab closed"), &[ON]);
            self.close_documents();
            self.start_page(&format!("{what}, all closed"));
        }

        // What an MCP client opens stays behind it.
        self.plugin_view(SplitDisplayMode::Tab);
        self.send(Message::McpRequest {
            request_id: 1,
            json_rpc_id: json!(1),
            method: "tools/call".into(),
            params: json!({"name": "open_file", "arguments": {"path": dir.join("b.txt")}}),
        });
        self.check("a client's file behind a split tab alone", &[OFF, OFF]);
        let editor = self.state.editor.h();
        if editor > 0 || !self.lw.split_panel.covers_editor() {
            let wrong = format!("a client's file behind a split tab alone: {editor} px of it");
            self.wrong.push(wrong);
        }
        self.send(Message::SplitViewReject(self.session));
        self.check("a client's file, the split tab closed", &[ON]);
        self.close_documents();

        // A session saved with the split tab alone has no document.
        self.open_file(dir, "b.txt");
        self.plugin_view(SplitDisplayMode::Tab);
        for closed in [false, true] {
            if closed {
                self.close_documents();
            }
            let mode = SessionRestore::Full;
            self.state.settings.borrow_mut().session_restore = mode;
            let state = &mut self.state;
            state
                .session
                .force_save(&mut state.tab_manager, &state.editor, &state.settings, None);
            let name = state.session.current_session_name();
            let saved = load_session(mode, name).map_or(0, |s| s.documents.len());
            self.state.settings.borrow_mut().session_restore = SessionRestore::Off;
            if saved != usize::from(!closed) {
                let wrong = format!("a session, closed {closed}: {saved} documents saved");
                self.wrong.push(wrong);
            }
        }
        self.send(Message::SplitViewReject(self.session));
        self.start_page("a session saved");
        self.open_file(dir, "b.txt");
    }

    fn smallest_window(&mut self, what: &str, expected: Option<(i32, i32)>) {
        let now = self.lw.editor_min_size;
        if now != expected {
            let wrong = format!("{what}: the smallest window is {now:?}, not {expected:?}");
            self.wrong.push(wrong);
        }
    }

    /// Without a document: the notice of T0266 with a split tab in front,
    /// nothing on the start page.
    fn find_commands(&mut self, what: &str, notice: bool) {
        for (command, message) in [
            ("Find", Message::ShowFind),
            ("Replace", Message::ShowReplace),
            ("Go To Line", Message::ShowGoToLine),
        ] {
            dispatch::handle_find(message, &mut self.state, &self.lw.split_panel);
            let mut notices = Vec::new();
            while let Some(message) = self.receiver.recv() {
                if let Message::ToastShow(_, text) = message {
                    notices.push(text);
                }
            }
            let text = format!("{command}: not with a split view in front");
            let expected = if notice { vec![text] } else { Vec::new() };
            if notices != expected {
                let wrong = format!("{what}, {command}: the notices are {notices:?}");
                self.wrong.push(wrong);
            }
        }
    }

    fn close_documents(&mut self) {
        while let Some(doc) = self.state.tab_manager.active_doc_mut() {
            doc.mark_clean(); // or closing it asks
            let id = doc.id;
            self.send(Message::TabClose(id));
        }
    }

    /// The split tab fills the window under the tab bar, which has its tab
    /// only. Nothing of the start page is seen.
    fn alone(&mut self, what: &str) {
        let column = self.lw.right_col.as_ref().unwrap().clone();
        let bar = self.state.tab_bar.as_ref().unwrap();
        let (bar, active) = (bar.widget.clone(), bar.is_diff_tab_active());
        let panel = self.lw.split_panel.widget().clone();
        let mut wrong = Vec::new();
        if self.lw.start_page.visible() {
            let h = self.lw.start_page.widget().h();
            wrong.push(format!("the start page is shown, {h} px"));
        }
        if !bar.visible() {
            wrong.push("no tab bar".to_string());
        } else {
            let tabs = self.tabs();
            if tabs != [OFF] || !active {
                wrong.push(format!(
                    "the tabs are {tabs:?}, the split tab active: {active}"
                ));
            }
        }
        if !self.lw.split_panel.covers_editor()
            || panel.y() != column.y() + bar.h()
            || panel.y() + panel.h() != column.y() + column.h()
        {
            wrong.push(format!("the view is at {}, {} px", panel.y(), panel.h()));
        }
        self.no_document(what, wrong);
        if what.contains("a plugin's tab") && !what.contains("start page") {
            self.keyboard_in_the_view(what);
        }
    }

    fn keyboard_in_the_view(&mut self, what: &str) {
        if !self.lw.split_panel.has_focus() {
            let wrong = format!("{what}: the view does not have the keyboard");
            self.wrong.push(wrong);
        }
    }

    /// The start page fills the window, without a tab bar.
    fn start_page(&mut self, what: &str) {
        let column = self.lw.right_col.as_ref().unwrap().h();
        self.start_page_height(what, column);
        if self.lw.split_panel.widget().visible() {
            self.wrong.push(format!("{what}: the split view is there"));
        }
    }

    /// The start page is above a docked view, without a tab bar.
    fn docked(&mut self, what: &str) {
        let column = self.lw.right_col.as_ref().unwrap().h();
        let divider = self.lw.split_panel.divider.as_ref().unwrap().h();
        let panel = self.lw.split_panel.widget().h();
        self.start_page_height(what, column - panel - divider);
    }

    fn start_page_height(&mut self, what: &str, expected: i32) {
        let mut wrong = Vec::new();
        let h = self.lw.start_page.widget().h();
        if !self.lw.start_page.visible() || h != expected {
            wrong.push(format!("the start page has {h} px, not {expected}"));
        }
        if self.state.tab_bar.as_ref().unwrap().widget.visible() {
            wrong.push("a tab bar".to_string());
        }
        self.no_document(what, wrong);
    }

    fn no_document(&mut self, what: &str, mut wrong: Vec<String>) {
        let title = window_title(None, self.state.session.current_session_name());
        if self.lw.wind.label() != title {
            wrong.push(format!("the title is {:?}", self.lw.wind.label()));
        }
        if self.state.editor.visible() {
            wrong.push("an editor without a document".to_string());
        }
        let wrong = wrong.into_iter().map(|wrong| format!("{what}: {wrong}"));
        self.wrong.extend(wrong);
    }

    /// T0270: the end of a view concerns that view only. b.txt is in front.
    fn views_end(&mut self, dir: &Path) {
        let closed = self.layout();
        // A review that ends after another view took its place.
        for mode in [SplitDisplayMode::Tab, SplitDisplayMode::Panel] {
            self.ends_late(dir, mode, "reload_file", &closed, |rig, _| {
                rig.call("reload_file", json!({"path": dir.join("b.txt")}));
            });
            self.ends_late(dir, mode, "Reject", &closed, |rig, review| {
                rig.send(Message::SplitViewReject(review));
            });
            self.ends_late(dir, mode, "Accept", &closed, |rig, review| {
                rig.send(Message::SplitViewAccept(review));
            });
        }

        // An Accept after another view took the place: the plugin is not given
        // that view's text, and the view stays.
        self.state.active_buffer().set_text("mine\n");
        self.plugin_view(SplitDisplayMode::Tab);
        let first = self.session;
        self.review(dir);
        let (what, view) = ("a plugin's view behind a review, Accept", self.layout());
        self.accepts_nothing(
            what,
            first,
            &view,
            "Not changed: another view took its place",
        );
        self.send(Message::SplitViewReject(self.session));

        // The plugin was turned off: its view closes.
        for mode in [SplitDisplayMode::Panel, SplitDisplayMode::Tab] {
            self.plugin_view(mode);
            let sessions = &mut self.state.widget.widget_manager;
            sessions.clear_plugin_sessions("test");
            let what = format!("no plugin ({mode:?}), Accept");
            let why = "Not changed: plugin turned off or reloaded";
            self.accepts_nothing(&what, self.session, &closed, why);
        }

        // The view that is shown: the plugin gets its text.
        self.plugin_view(SplitDisplayMode::Tab);
        self.send(Message::SplitViewAccept(self.session));
        self.check_text("a plugin's view, Accept", TEXT);
        self.check_layout("a plugin's view, Accept", &closed);
    }

    /// An Accept that leaves the document as it is, and says why in a notice
    /// that fits the narrowest window.
    fn accepts_nothing(&mut self, what: &str, session: u32, expected: &Layout, why: &str) {
        let accept = Message::SplitViewAccept(session);
        dispatch::handle_split_view(accept, &mut self.state, &mut self.lw);
        let mut notices = Vec::new();
        while let Some(msg) = self.receiver.recv() {
            if let Message::ToastShow(_, text) = msg {
                notices.push(text);
            }
        }
        if notices != [why] {
            let wrong = format!("{what}: the notices are {notices:?}, not {why:?}");
            self.wrong.push(wrong);
        }
        self.check_text(what, "mine\n");
        self.check_layout(what, expected);
        self.check_fits(why);
    }

    /// The notice `why` fits the narrowest window, which is as wide as the
    /// menu bar.
    fn check_fits(&self, why: &str) {
        let mut toast = Toast::new(self.state.sender);
        toast.show(ToastLevel::Warning, why);
        let frame = toast.widget();
        fltk::draw::set_font(frame.label_font(), frame.label_size());
        let width = fltk::draw::measure(&frame.label(), false).0;
        let window = ui::menu::menu_bar_min_width(&self.state.menu);
        println!("{why:?}: {width} px of {window}");
        assert!(width <= window, "{why:?}: {width} px of {window}");
    }

    /// A review of b.txt, a plugin's view in its place, then the review's
    /// `end`: the view stays as it was, and so does the way out of it.
    fn ends_late(
        &mut self,
        dir: &Path,
        mode: SplitDisplayMode,
        how: &str,
        closed: &Layout,
        end: impl FnOnce(&mut Self, u32),
    ) {
        let what = format!("a review behind a plugin's view ({mode:?}), {how}");
        self.review(dir);
        let review = self.session;
        self.plugin_view(mode);
        let view = self.session;
        let before = self.layout();
        end(self, review);
        self.check_layout(&what, &before);

        if self.state.tab_bar.is_some() {
            self.lw.split_panel.take_focus();
            let document = self.state.tab_manager.active_id().unwrap();
            self.send(Message::TabSwitch(document));
            if !self.state.editor.has_focus() {
                let wrong = "the editor does not take the keyboard after a click on its tab";
                self.wrong.push(format!("{what}: {wrong}"));
            }
        }
        self.send(Message::SplitViewReject(view));
        self.check_layout(&format!("{what}, then the view"), closed);
    }

    fn layout(&mut self) -> Layout {
        // A hidden widget keeps its old height.
        let height = |shown: bool, h: i32| if shown { h } else { 0 };
        let panel = self.lw.split_panel.widget();
        let panel = height(panel.visible(), panel.h());
        let divider = self.lw.split_panel.divider.as_ref().unwrap();
        let divider = height(divider.visible(), divider.h());
        (self.state.editor.h(), panel, divider, self.tabs())
    }

    fn check_layout(&mut self, what: &str, expected: &Layout) {
        let now = self.layout();
        if now != *expected {
            self.wrong.push(format!(
                "{what}: editor, panel, divider and tabs are {now:?}, not {expected:?}"
            ));
        }
    }

    fn check_text(&mut self, what: &str, expected: &str) {
        let text = self.state.active_buffer().text();
        if text != expected {
            let wrong = format!("{what}: the document is {text:?}, not {expected:?}");
            self.wrong.push(wrong);
        }
    }

    /// The tabs drawn in the bar, left to right, the split tab last: whether
    /// each has the active document's background, which is the editor's.
    fn tabs(&mut self) -> Vec<bool> {
        let Some(bar) = self.state.tab_bar.as_ref().map(|bar| &bar.widget) else {
            return Vec::new();
        };
        let all = Pixels::of_window(&mut self.lw.wind);
        let (r, g, b) = self.state.highlight.highlighter().theme_background();
        // The bar's last row: below the titles, where only the tabs reach.
        let row: Vec<_> = (bar.x()..bar.x() + bar.w())
            .map(|x| all.at(x, bar.y() + bar.h() - 1))
            .collect();
        let empty = row[0];
        row.chunk_by(|a, b| a == b)
            .filter(|run| run[0] != empty && run.len() > 20)
            .map(|run| run[0] == [r, g, b])
            .collect()
    }

    fn check(&mut self, what: &str, expected: &[bool]) {
        let drawn = self.tabs();
        if drawn != expected {
            let names = |tabs: &[bool]| {
                let name = |&on| if on { "active" } else { "-" };
                tabs.iter().map(name).collect::<Vec<_>>().join(" ")
            };
            self.wrong.push(format!(
                "{what}: the tabs are [{}], not [{}]",
                names(&drawn),
                names(expected)
            ));
        }
    }
}
