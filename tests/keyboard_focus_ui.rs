//! T0259: the keyboard follows what the main window shows. A split or diff tab
//! that opens or is chosen has it in a pane, a document's tab in its editor, and
//! a panel or a dialog where the user types keeps it. No typed letter goes into
//! a document that is hidden.
//!
//! T0266: with a split tab in front, no command changes, moves or closes the
//! document behind it, and a document that a command opens or chooses comes to
//! the front.
//!
//! T0274: when a dialog closes, the widget that had the keyboard before has it
//! again, unless another program has it.
//!
//! Real X key events and the code of `main.rs`'s loop (`src/dispatch.rs`).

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

use app::controllers::hook_dispatch::{HookContext, dispatch_hook_result};
use app::domain::document::{DocumentId, FileText};
use app::domain::messages::Message;
use app::domain::reading_order::ReadingOrder;
use app::domain::settings::{AppSettings, TreePanelPosition};
use app::infrastructure::buffer::ChangeLimits;
use app::mcp::tools;
use app::plugins::widgets::split_view::{HighlightColor, LineHighlight};
use app::plugins::widgets::{
    SplitDisplayMode, SplitPane, SplitViewAction, SplitViewRequest, TerminalViewRequest, TreeNode,
    TreeViewRequest,
};
use app::plugins::{Diagnostic, DiagnosticLevel, HookResult};
use app::services::line_endings::LineEnding;
use app::services::shortcut_registry::ShortcutRegistry;
use app::services::window_geometry::ScreenRect;
use app::state::AppState;
use fltk::browser::HoldBrowser;
use fltk::button::Button;
use fltk::group::Group;
use fltk::input::Input;
use fltk::prelude::*;
use fltk::window::Window;
use serde_json::json;
use support::ui_layout::display_available;
use support::x11::{self, CONTROL_MASK, SHIFT_MASK};
use ui::dialogs::DialogTheme;
use ui::dialogs::goto_line::build_goto_line_dialog;
use ui::main_window::{LayoutWidgets, build_main_window};
use ui::menu::{line_ending_path, menu_bar_min_width};

/// The split view's session.
const SPLIT: u32 = 7;
/// The tree's.
const TREE: u32 = 8;
/// The terminal's.
const TERMINAL: u32 = 9;

/// A plugin that goes to a line when the file "line" opens.
const OPENER: &str = r#"
local M = { name = "opener", version = "0.1.0", description = "test" }
function M.on_document_open(_, path)
  if path == "line" then return { goto_line = 2 } end
end
return M
"#;

struct Rig {
    state: AppState,
    lw: LayoutWidgets,
    receiver: fltk::app::Receiver<Message>,
    failures: Vec<String>,
}

fn rig() -> Rig {
    let settings = AppSettings {
        tabs_enabled: true,
        ..AppSettings::default()
    };
    fltk::app::set_visible_focus(false); // as main.rs
    let (sender, receiver) = fltk::app::channel::<Message>();
    let mut w = build_main_window(
        true,
        &sender,
        TreePanelPosition::default(),
        ScreenRect::new(0, 0, 1100, 740),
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
    ui::layout_shortcut::install(sender, &w.wind, &state.editor, &w.split_panel);
    state.rebuild_tab_bar();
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
    let mut rig = Rig {
        state,
        lw,
        receiver,
        failures: Vec::new(),
    };
    for _ in 0..40 {
        fltk::app::wait_for(0.01).unwrap(); // until the window is drawn
    }
    rig.settle();
    rig
}

impl Rig {
    /// The part of `main.rs`'s loop for the messages of this test.
    fn dispatch(&mut self, msg: Message) {
        self.state.note_dequeued(&msg);
        let (state, lw) = (&mut self.state, &mut self.lw);
        let keyboard = dispatch::Keyboard::before(&msg, state, lw);
        match msg {
            Message::FileNew | Message::OpenRecentFile(_) => {
                dispatch::handle_file(msg, state);
            }
            Message::TabSwitch(_)
            | Message::TabClose(_)
            | Message::TabCloseActive
            | Message::TabNext
            | Message::TabPrevious => {
                dispatch::handle_tab(msg, state, lw);
            }
            Message::ShowFind
            | Message::ShowReplace
            | Message::ShowGoToLine
            | Message::SetLineEnding(_) => dispatch::handle_find(msg, state, &lw.split_panel),
            Message::SetReadingOrder(_) => dispatch::handle_view(msg, state, lw),
            Message::DiagnosticGoto(_) => dispatch::handle_diagnostic(msg, state, lw),
            Message::SessionSwitchTo(_) => dispatch::handle_session(msg, state, lw),
            Message::ToastShow(..) | Message::ToastHide => dispatch::handle_toast(msg, lw),
            Message::EditUndo
            | Message::EditRedo
            | Message::EditCut
            | Message::EditCopy
            | Message::EditPaste
            | Message::SelectAll => dispatch::handle_edit(msg, state, &lw.split_panel),
            Message::SplitViewShow { .. }
            | Message::SplitViewAccept(_)
            | Message::SplitViewReject(_)
            | Message::SplitViewToggleMode(_)
            | Message::DiffTabActivate(_) => dispatch::handle_split_view(msg, state, lw),
            Message::TerminalViewShow { .. }
            | Message::TerminalViewHide(_)
            | Message::TerminalOutput(_)
            | Message::TerminalExited => dispatch::handle_terminal_view(msg, state, lw),
            Message::TreeViewHide(0) => {} // the document has no tree: the test's stays
            Message::TreeViewShow { .. }
            | Message::TreeViewHide(_)
            | Message::TreeViewSearch { .. } => dispatch::handle_tree_view(msg, state, lw),
            Message::DeferredOpenCliFile(_)
            | Message::DeferredOpenFile(_)
            | Message::DeferredGotoLine(_)
            | Message::DeferredPluginHooks { .. }
            | Message::DeferredTreeRefresh { .. } => {
                dispatch::handle_deferred(msg, state, lw, true);
            }
            Message::BufferModified { .. }
            | Message::DoRehighlight
            | Message::ContinueHighlight
            | Message::DoTextChangeHook => dispatch::handle_highlight(msg, state),
            Message::DirtyChanged(_) => dispatch::refresh_dirty_markers(state),
            Message::McpRequest { .. } => dispatch::handle_mcp(msg, state),
            Message::DiagnosticsUpdate(_)
            | Message::DiagnosticsClear
            | Message::TreeViewLoading
            | Message::MallocTrim
            | Message::WindowFocusGained => {}
            other => panic!("a message this test does not expect: {other:?}"),
        }
        dispatch::sync_start_page(state, lw);
        keyboard.after(state, lw);
        dispatch::sync_min_window_size(state, lw);
    }

    /// Runs the loop until every event sent and every message is handled.
    fn settle(&mut self) {
        let mut idle = 0;
        while idle < 3 {
            x11::sync();
            fltk::app::check();
            idle += 1;
            while let Some(msg) = self.receiver.recv() {
                self.dispatch(msg);
                idle = 0;
            }
        }
    }

    fn send(&mut self, msg: Message) {
        self.dispatch(msg);
        self.settle();
    }

    fn window(&self) -> u64 {
        self.lw.wind.raw_handle() as u64
    }

    fn key(&mut self, keysym: u64, mask: u32) {
        x11::key(self.window(), keysym, mask);
        self.settle();
    }

    fn type_letter(&mut self, letter: char) {
        self.key(letter.into(), 0);
    }

    fn click(&mut self, x: i32, y: i32) {
        x11::pause();
        x11::button(self.window(), x, y, 1);
        self.settle();
    }

    fn click_first_tab(&mut self) {
        let bar = &self.state.tab_bar.as_ref().unwrap().widget;
        let (x, y) = (bar.x() + 30, bar.y() + bar.h() / 2);
        self.click(x, y);
    }

    /// The text of document `id`.
    fn doc(&self, id: DocumentId) -> String {
        let doc = self.state.tab_manager.doc_by_id(id).unwrap();
        doc.buffer.text()
    }

    fn set_doc(&mut self, id: DocumentId, text: &str, cursor: i32) {
        let doc = self.state.tab_manager.doc_by_id_mut(id).unwrap();
        doc.buffer.set_text(text);
        self.state.editor.set_insert_position(cursor);
        self.settle();
    }

    fn right(&self) -> String {
        self.lw.split_panel.panes().1.buffer().unwrap().text()
    }

    fn check(&mut self, what: &str, got: impl Into<String>, want: &str) {
        let got = got.into();
        if got != want {
            self.failures.push(format!("{what}: {got:?}, not {want:?}"));
        }
    }

    /// A plugin's split view.
    fn split(&mut self, display_mode: SplitDisplayMode, read_only: bool) {
        let pane = |read_only| SplitPane {
            content: "a pane\n".into(),
            read_only,
            ..SplitPane::default()
        };
        self.send(Message::SplitViewShow {
            session_id: SPLIT,
            plugin_name: "test".into(),
            request: SplitViewRequest {
                left: pane(true),
                right: pane(read_only),
                display_mode,
                ..SplitViewRequest::default()
            },
        });
    }

    fn open_tree(&mut self) {
        self.send(Message::TreeViewShow {
            session_id: TREE,
            plugin_name: "test".into(),
            request: TreeViewRequest {
                root: Some(TreeNode::new("root")),
                persistent: true,
                ..TreeViewRequest::default()
            },
        });
    }

    /// A click in the tree's filter field.
    fn click_filter(&mut self) {
        let row = self.lw.tree_panel.widget().child(1).unwrap();
        self.click(row.x() + 30, row.y() + row.h() / 2);
        assert!(self.in_tree(), "a click gives the filter the keyboard");
    }

    fn in_tree(&self) -> bool {
        fltk::app::focus().is_some_and(|w| w.inside(self.lw.tree_panel.widget()))
    }

    /// Opens the terminal and clicks in it.
    fn open_terminal(&mut self) {
        self.send(Message::TerminalViewShow {
            session_id: TERMINAL,
            plugin_name: "test".into(),
            request: TerminalViewRequest {
                title: "t".into(),
                command: Some("/bin/cat".into()),
                args: vec![],
                working_dir: None,
                persistent: false,
            },
        });
        let panel = self.lw.terminal_panel.widget().clone();
        self.click(panel.x() + 60, panel.y() + panel.h() / 2);
        assert!(
            self.in_terminal(),
            "a click gives the terminal the keyboard"
        );
    }

    fn in_terminal(&self) -> bool {
        fltk::app::focus().is_some_and(|w| w.inside(self.lw.terminal_panel.widget()))
    }

    /// A click in the left pane.
    fn click_left(&mut self) {
        let (left, _) = self.lw.split_panel.panes();
        self.click(left.x() + 60, left.y() + left.h() / 2);
        assert!(left.has_focus(), "a click gives the left pane the keyboard");
    }

    /// The Edit menu's six commands from a panel, by key and from the menu, with
    /// document `id` behind a split tab: its text and selection stay.
    fn edit_commands_behind_a_split_tab(&mut self, id: DocumentId, place: &str) {
        let commands = [
            ("Cut", 'x', CONTROL_MASK, Message::EditCut),
            ("Paste", 'v', CONTROL_MASK, Message::EditPaste),
            ("Undo", 'z', CONTROL_MASK, Message::EditUndo),
            ("Redo", 'z', CONTROL_MASK | SHIFT_MASK, Message::EditRedo),
            ("Copy", 'c', CONTROL_MASK, Message::EditCopy),
            ("Select All", 'a', CONTROL_MASK, Message::SelectAll),
        ];
        for (name, key, mask, message) in commands {
            for from_menu in [false, true] {
                let mut buffer = self.state.tab_manager.doc_by_id(id).unwrap().buffer.clone();
                // A step to undo and a step to redo.
                buffer.set_text("one");
                buffer.insert(3, " two");
                buffer.insert(0, "zero ");
                buffer.undo().unwrap();
                buffer.select(0, 3);
                self.settle();
                fltk::app::copy("clip");
                if from_menu {
                    self.send(message.clone());
                } else {
                    self.key(key.into(), mask);
                }
                let how = if from_menu { "menu" } else { "key" };
                let got = format!("{} | {}", buffer.text(), buffer.selection_text());
                self.check(
                    &format!("in the {place}, {name} by {how}: the document"),
                    got,
                    "one two | one",
                );
                self.check(
                    &format!("in the {place}, {name} by {how}: the clipboard"),
                    x11::clipboard(),
                    "clip",
                );
            }
        }
    }

    /// Another program adds a line to `file`, open as document `id`, and an MCP
    /// client calls `show_diff`, which reloads it too. Its session.
    fn mcp_diff(&mut self, file: &Path, id: DocumentId) -> u32 {
        std::fs::write(file, self.doc(id) + "more\n").unwrap();
        let params = json!({"name": "show_diff", "arguments": {"path": file}});
        let reply = tools::handle_call(&json!(1), &params, &mut self.state);
        assert!(!reply.contains("error"), "{reply}");
        self.settle();
        let session = self.lw.split_panel.session_id();
        session.unwrap_or_else(|| panic!("no diff: {reply}"))
    }
}

/// One test function: FLTK stays on one thread.
#[test]
fn the_keyboard_follows_what_is_shown() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: the other tests of this binary only read source text: no
    // other thread reads the environment. Keeps AppState away from the
    // user's real folders.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    let plugin = root.path().join("config/ferrispad/plugins/opener");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(plugin.join("init.lua"), OPENER).unwrap();
    if !display_available() {
        return;
    }
    let mut rig = rig();
    let _ = rig.state.editor.take_focus();
    let id = rig.state.tab_manager.active_id().unwrap();

    split_tab(&mut rig, id);
    read_only_and_docked(&mut rig, id);
    accept_and_its_question(&mut rig, id);
    tree_and_split_tab(&mut rig, id);
    panels_and_dialogs(&mut rig, &root.path().join("notes.txt"));
    split_tab_in_front(&mut rig, root.path());
    missing_recent_file(&mut rig, root.path());
    cursor_at_the_first_change(&mut rig);
    documents_and_start_page(&mut rig, root.path());
    commands_and_split_tab(&mut rig, root.path());

    let failures = rig.failures;
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// The ticket's case: a plugin's split view in a tab, editable.
fn split_tab(rig: &mut Rig, id: DocumentId) {
    rig.set_doc(id, "one two", 3);

    rig.split(SplitDisplayMode::Tab, false);
    rig.type_letter('q');
    rig.check("split tab, q: the document", rig.doc(id), "one two");
    rig.check("split tab, q: the pane", rig.right(), "qa pane\n");
    for (name, key, pane) in [
        ("Select All", 'a', "qa pane\n"),
        ("Cut", 'x', ""),
        ("Paste", 'v', "clip"),
        ("Undo", 'z', "qa pane\n"), // FLTK undoes a paste over a cut as one
    ] {
        if name == "Paste" {
            fltk::app::copy("clip");
        }
        rig.key(key.into(), CONTROL_MASK);
        rig.check(
            &format!("split tab, {name}: the document"),
            rig.doc(id),
            "one two",
        );
        rig.check(&format!("split tab, {name}: the pane"), rig.right(), pane);
    }

    rig.set_doc(id, "one two", 3);
    rig.click_first_tab();
    rig.type_letter('q');
    rig.check("back on the document's tab, q", rig.doc(id), "oneq two");
    let pane = rig.right();
    rig.send(Message::DiffTabActivate(SPLIT));
    rig.type_letter('w');
    rig.check(
        "the split tab chosen, w: the document",
        rig.doc(id),
        "oneq two",
    );
    rig.check(
        "the split tab chosen, w: the pane",
        rig.right().replacen('w', "", 1),
        &pane,
    );
    rig.check(
        "the split tab chosen, w: typed",
        rig.right().contains('w').to_string(),
        "true",
    );
    rig.send(Message::SplitViewReject(SPLIT));
    rig.type_letter('r');
    rig.check("the split tab closed, r", rig.doc(id), "oneqr two");
}

fn read_only_and_docked(rig: &mut Rig, id: DocumentId) {
    rig.set_doc(id, "one two", 3);
    rig.split(SplitDisplayMode::Tab, true);
    rig.type_letter('q');
    rig.check(
        "read-only split tab, q: the document",
        rig.doc(id),
        "one two",
    );
    rig.check("read-only split tab, q: the pane", rig.right(), "a pane\n");
    // It becomes a panel: the pane is in view, and keeps the keyboard.
    rig.send(Message::SplitViewToggleMode(SPLIT));
    rig.check(
        "tab to panel: in the pane",
        rig.lw.split_panel.has_focus().to_string(),
        "true",
    );
    rig.click_first_tab();
    rig.type_letter('q');
    rig.check("the tab clicked beside a panel, q", rig.doc(id), "oneq two");
    rig.send(Message::SplitViewToggleMode(SPLIT));
    rig.type_letter('w');
    rig.check("panel to tab, w: the document", rig.doc(id), "oneq two");
    rig.send(Message::SplitViewReject(SPLIT));

    rig.split(SplitDisplayMode::Panel, false);
    rig.type_letter('r');
    rig.check("a panel opens, r: the document", rig.doc(id), "oneqr two");
    rig.check("a panel opens, r: the pane", rig.right(), "a pane\n");
    rig.send(Message::SplitViewReject(SPLIT));
}

/// T0274: the button of a plugin's view asks first. Whatever the answer, the
/// keyboard is where it was, and in the document once the view is closed.
fn accept_and_its_question(rig: &mut Rig, id: DocumentId) {
    // At once, and after the window manager has made the window active again.
    for (mode, active) in [
        (SplitDisplayMode::Tab, false),
        (SplitDisplayMode::Tab, true),
        (SplitDisplayMode::Panel, false),
        (SplitDisplayMode::Panel, true),
    ] {
        for answer in ["Accept", "Cancel"] {
            let what = format!("{mode:?}, {answer}, active again {active}");
            rig.set_doc(id, "one two", 3);
            let _ = rig.state.editor.take_focus();
            rig.split_with_accept(mode);
            let before = fltk::app::focus().map(|w| w.as_widget_ptr());
            assert!(before.is_some(), "{what}: the keyboard is in a text");
            rig.answer(answer, false);
            if active {
                x11::focus(rig.window(), true);
                rig.settle();
            }
            if answer == "Cancel" {
                let after = fltk::app::focus().map(|w| w.as_widget_ptr());
                let same = (after == before).to_string();
                rig.check(&format!("{what}: where it was"), same, "true");
                rig.send(Message::SplitViewReject(SPLIT));
            }
            rig.type_letter('q');
            rig.check(&format!("{what}, q"), rig.doc(id), "oneq two");
        }
    }

    // Another program took the keyboard while the question was open: it stays
    // there. Back, the document has it.
    rig.set_doc(id, "one two", 3);
    rig.split_with_accept(SplitDisplayMode::Tab);
    rig.answer("Accept", true);
    let taken = fltk::app::focus().is_some().to_string();
    rig.check("the question: taken from another program", taken, "false");
    x11::focus(rig.window(), true);
    rig.settle();
    rig.type_letter('q');
    rig.check("the question, then the window, q", rig.doc(id), "oneq two");
    rig.send(Message::ToastHide);
}

/// With the tree open, FLTK has another widget to give the keyboard to.
fn tree_and_split_tab(rig: &mut Rig, id: DocumentId) {
    rig.open_tree();
    rig.click_filter();
    rig.split(SplitDisplayMode::Tab, true);
    rig.check(
        "a split tab: in the tree",
        rig.in_tree().to_string(),
        "true",
    );
    rig.edit_commands_behind_a_split_tab(id, "tree's filter");

    // The keyboard is in the pane, and the view that has it closes.
    rig.set_doc(id, "one two", 3);
    rig.send(Message::DiffTabActivate(SPLIT));
    rig.send(Message::SplitViewReject(SPLIT));
    rig.type_letter('q');
    rig.check("the pane closes beside a tree, q", rig.doc(id), "oneq two");

    // While a message is handled (a dialog runs the event loop) the user
    // clicks in the tree: the same view is shown, and the click counts.
    let keyboard = dispatch::Keyboard::before(&Message::ShowGoToLine, &rig.state, &rig.lw);
    rig.click_filter();
    keyboard.after(&mut rig.state, &mut rig.lw);
    rig.check("a click during a dialog", rig.in_tree().to_string(), "true");
    rig.send(Message::TreeViewHide(TREE));
    let _ = rig.state.editor.take_focus();
}

/// A diff from an MCP client, whatever the user does then.
fn panels_and_dialogs(rig: &mut Rig, file: &Path) {
    std::fs::write(file, "one two\n").unwrap();
    let text = FileText::from_file("one two\n".into());
    let id = rig
        .state
        .tab_manager
        .add_from_file(file.to_string_lossy().into_owned(), &text);
    rig.state.switch_to_document(id);
    rig.settle();

    // The user types in the document: the letters stop.
    let session = rig.mcp_diff(file, id);
    rig.type_letter('q');
    rig.check("MCP diff, q: the document", rig.doc(id), "one two\nmore\n");
    rig.send(Message::SplitViewReject(session));

    // In the terminal: it keeps the keyboard.
    rig.open_terminal();
    let session = rig.mcp_diff(file, id);
    rig.check(
        "MCP diff: in the terminal",
        rig.in_terminal().to_string(),
        "true",
    );
    let text = rig.doc(id);
    rig.edit_commands_behind_a_split_tab(id, "terminal");
    rig.set_doc(id, &text, 0);
    rig.send(Message::SplitViewReject(session));
    rig.check(
        "it closes: in the terminal",
        rig.in_terminal().to_string(),
        "true",
    );
    let session = rig.mcp_diff(file, id);
    rig.send(Message::DiffTabActivate(session));
    rig.check(
        "the diff tab chosen: in a pane",
        rig.lw.split_panel.has_focus().to_string(),
        "true",
    );
    rig.send(Message::TerminalViewHide(TERMINAL));
    rig.send(Message::SplitViewReject(session));
    let text = rig.doc(id);
    rig.type_letter('w');
    rig.check("it closes, w", rig.doc(id).replacen('w', "", 1), &text);

    // In a dialog: it keeps the keyboard. Back in the main window, a pane has it.
    let mut dialog = build_goto_line_dialog(&DialogTheme::from_theme_bg((40, 44, 52)));
    dialog.dialog_win.show();
    rig.settle();
    let _ = dialog.line_input.take_focus();
    let session = rig.mcp_diff(file, id);
    let in_dialog = dialog.line_input.has_focus();
    rig.check("MCP diff: in the dialog", in_dialog.to_string(), "true");
    dialog.dialog_win.hide();
    x11::focus(rig.window(), true);
    rig.settle();
    let text = rig.doc(id);
    rig.type_letter('q');
    rig.check("the dialog closes, q: the document", rig.doc(id), &text);
    rig.check(
        "the dialog closes: in a pane",
        rig.lw.split_panel.has_focus().to_string(),
        "true",
    );
    rig.send(Message::SplitViewReject(session));

    // In another program: FerrisPad does not take it. Back, a pane has it.
    x11::focus(rig.window(), false);
    rig.settle();
    assert!(fltk::app::focus().is_none(), "the window is not active");
    rig.send(Message::FileNew); // a launch sends it before the window is active
    let taken = fltk::app::focus().is_some();
    rig.check(
        "New: taken from another program",
        taken.to_string(),
        "false",
    );
    let new = rig.state.tab_manager.active_id().unwrap();
    rig.send(Message::TabClose(new));
    rig.send(Message::TabSwitch(id));
    let session = rig.mcp_diff(file, id);
    let taken = fltk::app::focus().is_some();
    rig.check(
        "MCP diff: taken from another program",
        taken.to_string(),
        "false",
    );
    x11::focus(rig.window(), true);
    rig.settle();
    let text = rig.doc(id);
    rig.type_letter('q');
    rig.check("the window is active, q: the document", rig.doc(id), &text);
    rig.check(
        "the window is active: in a pane",
        rig.lw.split_panel.has_focus().to_string(),
        "true",
    );
    rig.send(Message::SplitViewReject(session));
}

/// The messages that pick or open a tab, with a split tab in front already.
fn split_tab_in_front(rig: &mut Rig, dir: &Path) {
    let id = rig.state.tab_manager.active_id().unwrap();
    rig.split(SplitDisplayMode::Tab, false);
    rig.click_left();
    rig.send(Message::DiffTabActivate(SPLIT));
    rig.type_letter('q');
    rig.check(
        "left pane, its tab chosen again, q: the right pane",
        rig.right(),
        "a pane\n",
    );
    rig.send(Message::SplitViewReject(SPLIT));

    let file = dir.join("recent.txt");
    std::fs::write(&file, "recent").unwrap();
    let recent = Message::OpenRecentFile(file.to_string_lossy().into_owned());
    for (what, message) in [("New", Message::FileNew), ("a recent file", recent)] {
        for place in ["left pane", "tree's filter", "terminal"] {
            rig.split(SplitDisplayMode::Tab, false);
            match place {
                "left pane" => rig.click_left(),
                "terminal" => rig.open_terminal(),
                _ => {
                    rig.open_tree();
                    rig.click_filter();
                }
            }
            rig.send(message.clone());
            let new = rig.state.tab_manager.active_id().unwrap();
            assert_ne!(new, id, "{what} opens a tab");
            let text = rig.doc(new);
            rig.type_letter('q');
            rig.check(
                &format!("split tab, {what} from the {place}, q: the pane"),
                rig.right(),
                "a pane\n",
            );
            rig.check(
                &format!("split tab, {what} from the {place}, q: the document"),
                rig.doc(new).replacen('q', "", 1),
                &text,
            );
            rig.check(
                &format!("split tab, {what} from the {place}, q: typed"),
                rig.doc(new).contains('q').to_string(),
                "true",
            );
            let doc = rig.state.tab_manager.doc_by_id(new).unwrap();
            doc.mark_clean();
            rig.send(Message::TerminalViewHide(TERMINAL));
            rig.send(Message::TreeViewHide(TREE));
            rig.send(Message::SplitViewReject(SPLIT));
            rig.send(Message::TabClose(new));
            rig.send(Message::TabSwitch(id));
        }
    }
}

/// A recent file that is gone shows a message and opens nothing.
fn missing_recent_file(rig: &mut Rig, dir: &Path) {
    rig.open_terminal();
    let window = rig.window();
    // The message runs a loop of its own: closed from there, with the main
    // window active again, as a window manager does.
    let closed = Rc::new(Cell::new(false));
    let done = closed.clone();
    fltk::app::add_timeout3(0.05, move |timeout| {
        let Some(mut message) = fltk::app::modal() else {
            fltk::app::repeat_timeout3(0.05, timeout);
            return;
        };
        x11::focus(window, true);
        x11::sync();
        fltk::app::check();
        message.hide();
        done.set(true);
    });
    let gone = dir.join("gone.txt").to_string_lossy().into_owned();
    rig.send(Message::OpenRecentFile(gone));
    assert!(closed.get(), "it shows its message");
    rig.check(
        "a recent file that is gone: in the terminal",
        rig.in_terminal().to_string(),
        "true",
    );
    rig.send(Message::TerminalViewHide(TERMINAL));
}

/// A diff far down: the pane that gets the keyboard has its cursor at the
/// first change, so the first key does not scroll away from it.
fn cursor_at_the_first_change(rig: &mut Rig) {
    let content: String = (1..=400).map(|n| format!("line {n}\n")).collect();
    let mut request = SplitViewRequest {
        display_mode: SplitDisplayMode::Tab,
        ..SplitViewRequest::default()
    };
    request.left.content = content.clone();
    request.right.content = content.clone();
    request.right.read_only = false;
    request.right.highlights = vec![LineHighlight {
        line: 300,
        color: HighlightColor::Added,
        spans: Vec::new(),
    }];
    rig.send(Message::SplitViewShow {
        session_id: SPLIT,
        plugin_name: "test".into(),
        request,
    });
    let (_, right) = rig.lw.split_panel.panes();
    let row = right.scroll_row();
    rig.type_letter('q');
    let want = content.replace("line 300\n", "qline 300\n");
    let typed = rig.right() == want;
    rig.check(
        "a diff far down, q: at the change",
        typed.to_string(),
        "true",
    );
    let got = right.scroll_row().to_string();
    rig.check("a diff far down, q: the first row", got, &row.to_string());
    rig.send(Message::SplitViewReject(SPLIT));
}

/// Tabs that change and close, and the start page.
fn documents_and_start_page(rig: &mut Rig, dir: &Path) {
    let ids: Vec<_> = rig
        .state
        .tab_manager
        .documents()
        .iter()
        .map(|d| d.id)
        .collect();
    let [first, second] = ids[..] else {
        panic!("{} documents", ids.len());
    };
    rig.set_doc(second, "two", 3);
    rig.send(Message::TabNext);
    rig.set_doc(first, "one", 3);
    rig.type_letter('q');
    rig.check("Ctrl+Tab, q", rig.doc(first), "oneq");
    rig.check("Ctrl+Tab, q: the other", rig.doc(second), "two");
    for id in [first, second] {
        rig.state
            .tab_manager
            .doc_by_id_mut(id)
            .unwrap()
            .mark_clean();
    }
    rig.send(Message::TabClose(first));
    rig.type_letter('w');
    rig.check("a tab closes, w", rig.doc(second), "twow");
    rig.state
        .tab_manager
        .doc_by_id_mut(second)
        .unwrap()
        .mark_clean();
    rig.send(Message::TabClose(second));

    // From the start page, with and without a tree that takes the keyboard.
    let file = dir.join("again.txt");
    std::fs::write(&file, "one").unwrap();
    let path = file.to_string_lossy().into_owned();
    for (what, tree, message, before) in [
        ("New", false, Message::FileNew, ""),
        (
            "a file from another launch",
            false,
            Message::DeferredOpenCliFile(path.clone()),
            "one",
        ),
        ("New beside a tree", true, Message::FileNew, ""),
        (
            "a recent file beside a tree",
            true,
            Message::OpenRecentFile(path),
            "one",
        ),
    ] {
        assert!(rig.lw.start_page.visible(), "the start page");
        if tree {
            rig.open_tree();
            rig.click_filter();
        }
        rig.type_letter('q');
        rig.send(message);
        let id = rig.state.tab_manager.active_id().unwrap();
        rig.type_letter('w');
        let text = rig.doc(id).replacen('w', "", 1);
        rig.check(
            &format!("{what}, w: typed"),
            rig.doc(id).contains('w').to_string(),
            "true",
        );
        rig.check(&format!("{what}, w: the rest"), text, before);
        rig.state
            .tab_manager
            .doc_by_id_mut(id)
            .unwrap()
            .mark_clean();
        rig.send(Message::TabClose(id));
    }
}

/// T0266: the commands of the menus, from the document "one two one" behind a
/// split tab.
fn commands_and_split_tab(rig: &mut Rig, dir: &Path) {
    const TEXT: &str = "one two one\nend\n";
    let file = dir.join("front.txt");
    std::fs::write(&file, "front").unwrap();
    let path = file.to_string_lossy().into_owned();
    rig.send(Message::FileNew);
    let id = rig.state.tab_manager.active_id().unwrap();
    rig.set_doc(id, TEXT, 4);

    // They do not act on the document, and say so.
    rig.split(SplitDisplayMode::Tab, false);
    let opened = rig.replace_all_in_the_dialog(None);
    rig.check("split tab, Replace: opens", opened.to_string(), "false");
    rig.check("split tab, Replace All: the document", rig.doc(id), TEXT);
    rig.check_notice("Replace");
    for (name, title, message) in [
        ("Find", "Find", Message::ShowFind),
        ("Go To Line", "Go To Line", Message::ShowGoToLine),
    ] {
        let opened = rig.closes_a_dialog(title, message);
        rig.check(
            &format!("split tab, {name}: opens"),
            opened.to_string(),
            "false",
        );
        rig.check_notice(name);
    }
    rig.state.line_ending_status(); // the main loop's, for the menu's check
    let crlf = line_ending_path(LineEnding::Crlf);
    rig.state.menu.find_item(&crlf).unwrap().set(); // FLTK's, at the click
    rig.send(Message::SetLineEnding(LineEnding::Crlf));
    rig.check("split tab, Line Endings: the document", rig.doc(id), TEXT);
    rig.check_notice("Line Endings");
    rig.state.line_ending_status();
    let checked = rig.state.menu.find_item(&crlf).unwrap().value();
    rig.check(
        "split tab, Line Endings: checked",
        checked.to_string(),
        "false",
    );

    // Close Tab is the split tab's own close button, with its reply.
    let fifo = dir.join("reply");
    let review = (path.clone(), Some(fifo.to_string_lossy().into_owned()));
    rig.state.pending_diff_reviews.insert(SPLIT, review);
    // No question about unsaved changes, should it close instead.
    rig.state.tab_manager.doc_by_id(id).unwrap().mark_clean();
    rig.send(Message::TabCloseActive);
    let kept = rig.state.tab_manager.doc_by_id(id).is_some();
    rig.check("Close Tab: the document stays", kept.to_string(), "true");
    rig.check_front("Close Tab", id);
    let reply = std::fs::read_to_string(&fifo).unwrap_or_default();
    rig.check("Close Tab: the reply", reply, "reject\n");
    rig.state.pending_diff_reviews.clear();
    rig.send(Message::SplitViewReject(SPLIT));
    let id = if kept {
        id
    } else {
        rig.send(Message::FileNew);
        rig.state.tab_manager.active_id().unwrap()
    };

    // The next one closes the document in front, as before.
    rig.send(Message::FileNew);
    rig.send(Message::TabCloseActive);
    rig.check_front("Close Tab without a split tab", id);

    // The document that a command opens or chooses, one tab or two.
    let mut lone = true;
    for (what, message) in [
        ("Next Tab, one document", Message::TabNext),
        ("Previous Tab, one document", Message::TabPrevious),
        ("New", Message::FileNew),
        ("Next Tab", Message::TabNext),
        ("Previous Tab", Message::TabPrevious),
        ("a recent file", Message::OpenRecentFile(path.clone())),
        ("a recent file, open", Message::OpenRecentFile(path.clone())),
        ("a plugin's file", Message::DeferredOpenFile(path.clone())),
        ("another launch", Message::DeferredOpenCliFile(path.clone())),
    ] {
        rig.split(SplitDisplayMode::Tab, false);
        rig.send(message);
        let active = rig.state.tab_manager.active_id().unwrap();
        lone &= active == id;
        rig.check_front(what, active);
        rig.type_letter('q');
        rig.check(&format!("{what}, q: the pane"), rig.right(), "a pane\n");
        let typed = rig.doc(active).contains('q').to_string();
        rig.check(&format!("{what}, q: typed"), typed, "true");
        // The split tab is still there.
        rig.send(Message::DiffTabActivate(SPLIT));
        let back = rig.lw.split_panel.covers_editor().to_string();
        rig.check(&format!("{what}: the split tab chosen"), back, "true");
        rig.send(Message::SplitViewReject(SPLIT));
    }
    assert!(!lone, "New opens a tab");

    // What an MCP client opens stays behind the split tab, as before.
    rig.split(SplitDisplayMode::Tab, false);
    let client = dir.join("client.txt");
    std::fs::write(&client, "client").unwrap();
    let params = json!({"name": "open_file", "arguments": {"path": client}});
    let request = Message::McpRequest {
        request_id: 1,
        json_rpc_id: json!(1),
        method: "tools/call".into(),
        params,
    };
    rig.send(request);
    let covers = rig.lw.split_panel.covers_editor().to_string();
    rig.check(
        "an MCP client's file: the split tab in front",
        covers,
        "true",
    );
    rig.send(Message::SplitViewReject(SPLIT));

    // Nor does what a plugin answers later, when the file is open.
    rig.send(Message::TabSwitch(id));
    for refresh in [false, true] {
        rig.set_doc(id, TEXT, 0);
        rig.split(SplitDisplayMode::Tab, false);
        let (path, content) = ("line".to_string(), TEXT.to_string());
        rig.send(if refresh {
            let path = Some(path);
            Message::DeferredTreeRefresh { path, content }
        } else {
            Message::DeferredPluginHooks { path, content }
        });
        let what = format!("a plugin's line at an open, refresh {refresh}");
        let cursor = rig.state.editor.insert_position().to_string();
        rig.check(&format!("{what}: the cursor"), cursor, "12");
        let covers = rig.lw.split_panel.covers_editor().to_string();
        rig.check(&format!("{what}: the split tab in front"), covers, "true");
        rig.send(Message::SplitViewReject(SPLIT));
    }

    // --line of another launch: in the file that it opened. When that did not
    // open, the split tab is still in front, and nothing moves.
    rig.set_doc(id, TEXT, 0);
    rig.split(SplitDisplayMode::Tab, false);
    rig.send(Message::DeferredGotoLine(2));
    let cursor = rig.state.editor.insert_position().to_string();
    rig.check("--line behind a split tab: the cursor", cursor, "0");
    let lines = dir.join("lines.txt");
    std::fs::write(&lines, TEXT).unwrap();
    rig.send(Message::DeferredOpenCliFile(
        lines.to_string_lossy().into_owned(),
    ));
    rig.send(Message::DeferredGotoLine(2));
    let cursor = rig.state.editor.insert_position().to_string();
    rig.check("--line of a file that opened: the cursor", cursor, "12");
    rig.send(Message::SplitViewReject(SPLIT));

    // A line gets the keyboard, with a split tab over it or not; a text
    // leaves it where it is. An MCP client's line does not take it.
    rig.send(Message::TabSwitch(id));
    rig.open_tree();
    for covered in [false, true] {
        for (answer, in_tree) in [("line", "false"), ("text", "true")] {
            rig.set_doc(id, TEXT, 0);
            if covered {
                rig.split(SplitDisplayMode::Tab, false);
            }
            rig.click_filter();
            rig.plugin_result(HookResult {
                goto_line: (answer == "line").then_some(2),
                modified_content: (answer == "text").then(|| "tidy".into()),
                ..HookResult::default()
            });
            let what = format!("from the tree, a plugin's {answer}, split tab {covered}");
            rig.check_front(&what, id);
            let tree = rig.in_tree().to_string();
            rig.check(&format!("{what}: in the tree"), tree, in_tree);
            let editor = rig.state.editor.has_focus();
            let want = (answer == "line").to_string();
            rig.check(&format!("{what}: in the editor"), editor.to_string(), &want);
            rig.send(Message::SplitViewReject(SPLIT));
        }
    }
    rig.split(SplitDisplayMode::Tab, false);
    rig.click_filter();
    rig.send(Message::McpRequest {
        request_id: 2,
        json_rpc_id: json!(2),
        method: "tools/call".into(),
        params: json!({"name": "goto_line", "arguments": {"line": 2}}),
    });
    let tree = rig.in_tree().to_string();
    rig.check("an MCP client's line: in the tree", tree, "true");
    rig.send(Message::SplitViewReject(SPLIT));
    rig.send(Message::TreeViewHide(TREE));

    // A line far down is in view, though the editor had no height when it was
    // chosen: FLTK scrolls there when it draws the editor again.
    let long: String = (1..=400).map(|n| format!("line {n}\n")).collect();
    rig.set_doc(id, &long, 0);
    rig.split(SplitDisplayMode::Tab, false);
    rig.plugin_result(HookResult {
        goto_line: Some(300),
        ..HookResult::default()
    });
    let editor = &rig.state.editor;
    let (_, y) = editor.position_to_xy(editor.insert_position());
    let seen = y > editor.y() && y < editor.y() + editor.h();
    rig.check(
        "a plugin's line far down: in view",
        seen.to_string(),
        "true",
    );

    // A plugin's text that is refused changes nothing, the front included.
    rig.set_doc(id, TEXT, 0);
    rig.split(SplitDisplayMode::Tab, false);
    let too_long = HookResult {
        modified_content: Some("tidy".into()),
        ..HookResult::default()
    };
    let limits = ChangeLimits {
        text: 3,
        ..ChangeLimits::default()
    };
    rig.plugin_result_within(too_long, limits);
    rig.check("a plugin's text refused", rig.doc(id), TEXT);
    let covers = rig.lw.split_panel.covers_editor().to_string();
    rig.check("a plugin's text refused: the split tab", covers, "true");
    rig.send(Message::SplitViewReject(SPLIT));
    rig.send(Message::ToastHide);

    // A line that a click on a diagnostic or a plugin's command goes to.
    rig.send(Message::TabSwitch(id));
    rig.set_doc(id, TEXT, 0);
    rig.split(SplitDisplayMode::Tab, false);
    rig.plugin_result(HookResult {
        goto_line: Some(2),
        ..HookResult::default()
    });
    rig.check_front("a plugin's line", id);
    let cursor = rig.state.editor.insert_position().to_string();
    rig.check("a plugin's line: the cursor", cursor, "12");
    rig.set_doc(id, TEXT, 0);
    rig.split(SplitDisplayMode::Tab, false);
    let panel = &mut rig.lw.diagnostic_panel;
    panel.update_diagnostics(vec![Diagnostic {
        line: 2,
        column: None,
        message: "here".into(),
        level: DiagnosticLevel::Warning,
        source: "test".into(),
        fix_message: None,
        url: None,
    }]);
    let mut list = HoldBrowser::from_dyn_widget(&panel.widget().child(1).unwrap()).unwrap();
    list.select(1);
    rig.send(Message::DiagnosticGoto(0));
    rig.check_front("a diagnostic's line", id);
    let cursor = rig.state.editor.insert_position().to_string();
    rig.check("a diagnostic's line: the cursor", cursor, "12");
    rig.lw.diagnostic_panel.clear();
    rig.split(SplitDisplayMode::Tab, false);
    rig.plugin_result(HookResult {
        modified_content: Some("tidy".into()),
        ..HookResult::default()
    });
    rig.check_front("a plugin's text", id);
    rig.check("a plugin's text", rig.doc(id), "tidy");
    rig.send(Message::SplitViewReject(SPLIT));

    // A dialog that is open holds back the split tab: it never comes to the
    // front of a document that the dialog searches.
    rig.set_doc(id, TEXT, 0);
    let show = Message::SplitViewShow {
        session_id: SPLIT,
        plugin_name: "test".into(),
        request: SplitViewRequest {
            display_mode: SplitDisplayMode::Tab,
            ..SplitViewRequest::default()
        },
    };
    let opened = rig.replace_all_in_the_dialog(Some(show));
    rig.check(
        "the document in front, Replace: opens",
        opened.to_string(),
        "true",
    );
    rig.check("Replace All in front", rig.doc(id), "1 two 1\nend\n");
    let covers = rig.lw.split_panel.covers_editor().to_string();
    rig.check("the dialog closes: the split tab", covers, "true");
    rig.send(Message::SplitViewReject(SPLIT));

    // The reading order is that of the text in view, from the terminal too.
    // This split view shows a file that is not open.
    rig.split(SplitDisplayMode::Tab, false);
    rig.lw
        .split_panel
        .set_document(None, ReadingOrder::default());
    rig.open_terminal();
    rig.send(Message::SetReadingOrder(ReadingOrder::RightToLeft));
    let order = rig.state.reading_order_of(Some(id));
    let kept = (order == ReadingOrder::default()).to_string();
    rig.check("split tab, Reading Order: the document's", kept, "true");
    rig.send(Message::TerminalViewHide(TERMINAL));

    // Another session's document.
    rig.send(Message::SessionSwitchTo("other".into()));
    let active = rig.state.tab_manager.active_id().unwrap();
    rig.check_front("another session", active);
    rig.send(Message::SplitViewReject(SPLIT));

    // Tabs off: no tab leads back to the split view, so it becomes a panel.
    rig.state.tab_bar = None;
    rig.state.tabs_enabled = false;
    rig.split(SplitDisplayMode::Tab, false);
    rig.send(Message::FileNew);
    let docked = rig.lw.split_panel.is_visible() && !rig.lw.split_panel.is_tab_mode();
    rig.check("tabs off, New: a panel", docked.to_string(), "true");
    rig.check_front("tabs off, New", active);
}

impl Rig {
    /// Document `id` is in view, and the active one.
    fn check_front(&mut self, what: &str, id: DocumentId) {
        let front = !self.lw.split_panel.covers_editor() && self.state.editor.h() > 100;
        let active = self.state.tab_manager.active_id() == Some(id);
        self.check(
            &format!("{what}: the document in front"),
            (front && active).to_string(),
            "true",
        );
    }

    /// The notice says that `command` is not available, then goes away.
    fn check_notice(&mut self, command: &str) {
        let notice = self.lw.toast.widget().label().trim().to_string();
        let shown = self.lw.toast.current_height() > 0;
        self.check(
            &format!("split tab, {command}: the notice"),
            if shown { notice } else { String::new() },
            &format!("{command}: not with a split view in front"),
        );
        // The toast is one line that does not wrap: whole in the narrowest window.
        let frame = self.lw.toast.widget();
        fltk::draw::set_font(frame.label_font(), frame.label_size());
        let (width, _) = fltk::draw::measure(&frame.label(), false);
        let window = menu_bar_min_width(&self.state.menu);
        self.check(
            &format!("split tab, {command}: the notice, {width} px of {window}, fits"),
            (width + 6 <= window).to_string(), // FLTK's 3 px at each side
            "true",
        );
        self.send(Message::ToastHide);
    }

    /// What a plugin's menu item answers.
    fn plugin_result(&mut self, result: HookResult) {
        self.plugin_result_within(result, ChangeLimits::default());
    }

    fn plugin_result_within(&mut self, result: HookResult, limits: ChangeLimits) {
        let (state, lw) = (&mut self.state, &mut self.lw);
        let msg = Message::PluginsReloadAll; // any that does nothing here
        let keyboard = dispatch::Keyboard::before(&msg, state, lw);
        let mut context = HookContext {
            tab_manager: &mut state.tab_manager,
            view: &mut state.view,
            widget_manager: &mut state.widget.widget_manager,
            sender: state.sender,
            approved_commands: Vec::new(),
        };
        dispatch_hook_result(result, "test", &mut context, limits);
        keyboard.after(state, lw);
        self.settle();
    }

    /// Sends `message`; when it opens the dialog `title`, closes it. Whether
    /// it opened.
    fn closes_a_dialog(&mut self, title: &'static str, message: Message) -> bool {
        self.in_a_dialog(title, message, |dialog| dialog.hide())
    }

    /// Edit > Replace, "one" by "1", Replace All, Close. `meanwhile` is sent
    /// with the dialog open. Whether it opened.
    fn replace_all_in_the_dialog(&mut self, meanwhile: Option<Message>) -> bool {
        let sender = self.state.sender;
        let title = "Find & Replace";
        self.in_a_dialog(title, Message::ShowReplace, move |dialog| {
            if let Some(message) = &meanwhile {
                sender.send(message.clone());
            }
            let last = dialog.children() - 1; // Close, after Replace All
            let child = |i| dialog.child(i).unwrap();
            Input::from_dyn_widget(&child(1)).unwrap().set_value("one");
            Input::from_dyn_widget(&child(3)).unwrap().set_value("1");
            // The count is a message of its own.
            let mut dialog = dialog.clone();
            fltk::app::add_timeout3(0.05, move |timeout| match fltk::app::modal() {
                Some(mut message) => {
                    message.hide();
                    dialog.hide();
                }
                None => fltk::app::repeat_timeout3(0.05, timeout),
            });
            child(last - 1).do_callback();
        })
    }

    /// A split view whose one button asks before it accepts.
    fn split_with_accept(&mut self, display_mode: SplitDisplayMode) {
        self.send(Message::SplitViewShow {
            session_id: SPLIT,
            plugin_name: "test".into(),
            request: SplitViewRequest {
                actions: vec![SplitViewAction {
                    label: "Accept".into(),
                    action: "accept".into(),
                }],
                display_mode,
                ..SplitViewRequest::default()
            },
        });
    }

    /// The button, then `answer` in the question. `elsewhere`: another program
    /// gets the keyboard before the answer.
    fn answer(&mut self, answer: &'static str, elsewhere: bool) {
        let opened = self.in_a_dialog_of(
            "Accept",
            |rig| {
                let mut button = button(rig.lw.split_panel.widget(), "Accept").unwrap();
                button.do_callback();
                rig.settle();
            },
            move |dialog| {
                assert!(fltk::app::focus().is_some(), "the question has it");
                if elsewhere {
                    x11::focus(dialog.raw_handle() as u64, false);
                }
                // From the dialog's own event loop, a few rounds later.
                let mut button = button(dialog, answer).unwrap();
                fltk::app::add_timeout3(0.1, move |_| button.do_callback());
            },
        );
        assert!(opened, "it asks");
    }

    /// Sends `message` and runs `act` in the dialog `title`, if it opens.
    fn in_a_dialog(
        &mut self,
        title: &'static str,
        message: Message,
        act: impl FnMut(&mut Window) + 'static,
    ) -> bool {
        self.in_a_dialog_of(title, |rig| rig.send(message), act)
    }

    /// The same for the dialog that `open` opens.
    fn in_a_dialog_of(
        &mut self,
        title: &'static str,
        open: impl FnOnce(&mut Self),
        mut act: impl FnMut(&mut Window) + 'static,
    ) -> bool {
        let done = Rc::new(Cell::new(false));
        let opened = Rc::new(Cell::new(false));
        let (stop, seen) = (done.clone(), opened.clone());
        fltk::app::add_timeout3(0.05, move |timeout| {
            if stop.get() {
                return;
            }
            let windows = fltk::app::windows().unwrap_or_default();
            match windows.into_iter().find(|w| w.label() == title) {
                Some(dialog) => {
                    seen.set(true);
                    act(&mut Window::from_dyn_widget(&dialog).unwrap());
                }
                None => fltk::app::repeat_timeout3(0.05, timeout),
            }
        });
        open(self);
        done.set(true);
        opened.get()
    }
}

/// The button `label` in `group`.
fn button(group: &impl GroupExt, label: &str) -> Option<Button> {
    (0..group.children())
        .filter_map(|i| group.child(i))
        .find_map(|child| match Group::from_dyn_widget(&child) {
            Some(group) => button(&group, label),
            None if child.label() == label => Button::from_dyn_widget(&child),
            None => None,
        })
}
