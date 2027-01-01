//! T0259: the keyboard follows what the main window shows. A split or diff tab
//! that opens or is chosen has it in a pane, a document's tab in its editor, and
//! a panel or a dialog where the user types keeps it. No typed letter goes into
//! a document that is hidden.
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

use app::domain::document::{DocumentId, FileText};
use app::domain::messages::Message;
use app::domain::settings::{AppSettings, TreePanelPosition};
use app::mcp::tools;
use app::plugins::widgets::split_view::{HighlightColor, LineHighlight};
use app::plugins::widgets::{
    SplitDisplayMode, SplitPane, SplitViewRequest, TerminalViewRequest, TreeNode, TreeViewRequest,
};
use app::services::shortcut_registry::ShortcutRegistry;
use app::services::window_geometry::ScreenRect;
use app::state::AppState;
use fltk::prelude::*;
use serde_json::json;
use support::ui_layout::display_available;
use support::x11::{self, CONTROL_MASK, SHIFT_MASK};
use ui::dialogs::DialogTheme;
use ui::dialogs::goto_line::build_goto_line_dialog;
use ui::main_window::{LayoutWidgets, build_main_window};

/// The split view's session.
const SPLIT: u32 = 7;
/// The tree's.
const TREE: u32 = 8;
/// The terminal's.
const TERMINAL: u32 = 9;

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
            Message::TabSwitch(_) | Message::TabClose(_) | Message::TabNext => {
                dispatch::handle_tab(msg, state, lw);
            }
            Message::EditUndo
            | Message::EditRedo
            | Message::EditCut
            | Message::EditCopy
            | Message::EditPaste
            | Message::SelectAll => dispatch::handle_edit(msg, state, &lw.split_panel),
            Message::SplitViewShow { .. }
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
            | Message::DeferredPluginHooks { .. }
            | Message::DeferredTreeRefresh { .. } => {
                dispatch::handle_deferred(msg, state, lw, true);
            }
            Message::BufferModified { .. }
            | Message::DoRehighlight
            | Message::ContinueHighlight
            | Message::DoTextChangeHook => dispatch::handle_highlight(msg, state),
            Message::DirtyChanged(_) => dispatch::refresh_dirty_markers(state),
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
    if !display_available() {
        return;
    }
    let mut rig = rig();
    let _ = rig.state.editor.take_focus();
    let id = rig.state.tab_manager.active_id().unwrap();

    split_tab(&mut rig, id);
    read_only_and_docked(&mut rig, id);
    tree_and_split_tab(&mut rig, id);
    panels_and_dialogs(&mut rig, &root.path().join("notes.txt"));
    split_tab_in_front(&mut rig, root.path());
    missing_recent_file(&mut rig, root.path());
    cursor_at_the_first_change(&mut rig);
    documents_and_start_page(&mut rig, root.path());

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
                rig.doc(new),
                &text,
            );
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
