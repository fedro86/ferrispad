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

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

// `dispatch.rs` finds them at the root of its crate, as in `main.rs`.
use ferris_pad::{app, ui};

use app::domain::document::{DocumentId, FileText};
use app::domain::messages::Message;
use app::domain::settings::{AppSettings, TreePanelPosition};
use app::mcp::tools;
use app::plugins::widgets::split_view::{HighlightColor, LineHighlight};
use app::plugins::widgets::{SplitDisplayMode, SplitPane, SplitViewRequest, TerminalViewRequest};
use app::services::shortcut_registry::ShortcutRegistry;
use app::services::window_geometry::ScreenRect;
use app::state::AppState;
use fltk::prelude::*;
use serde_json::json;
use support::ui_layout::display_available;
use support::x11::{self, CONTROL_MASK};
use ui::dialogs::DialogTheme;
use ui::dialogs::goto_line::build_goto_line_dialog;
use ui::main_window::{LayoutWidgets, build_main_window};

/// The split view's session.
const SPLIT: u32 = 7;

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
            Message::FileNew => {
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
            Message::BufferModified { .. }
            | Message::DoRehighlight
            | Message::ContinueHighlight
            | Message::DoTextChangeHook => dispatch::handle_highlight(msg, state),
            Message::DirtyChanged(_) => dispatch::refresh_dirty_markers(state),
            Message::DiagnosticsUpdate(_)
            | Message::DiagnosticsClear
            | Message::TreeViewHide(_)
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
    panels_and_dialogs(&mut rig, &root.path().join("notes.txt"));
    cursor_at_the_first_change(&mut rig);
    documents_and_start_page(&mut rig);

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
    rig.send(Message::TerminalViewShow {
        session_id: 9,
        plugin_name: "test".into(),
        request: TerminalViewRequest {
            title: "t".into(),
            command: Some("/bin/cat".into()),
            args: vec![],
            working_dir: None,
            persistent: false,
        },
    });
    let panel = rig.lw.terminal_panel.widget().clone();
    rig.click(panel.x() + 60, panel.y() + panel.h() / 2);
    let in_terminal = || fltk::app::focus().is_some_and(|w| w.inside(&panel));
    assert!(in_terminal(), "a click gives the terminal the keyboard");
    let session = rig.mcp_diff(file, id);
    rig.check(
        "MCP diff: in the terminal",
        in_terminal().to_string(),
        "true",
    );
    rig.send(Message::SplitViewReject(session));
    rig.check(
        "it closes: in the terminal",
        in_terminal().to_string(),
        "true",
    );
    let session = rig.mcp_diff(file, id);
    rig.send(Message::DiffTabActivate(session));
    rig.check(
        "the diff tab chosen: in a pane",
        rig.lw.split_panel.has_focus().to_string(),
        "true",
    );
    rig.send(Message::TerminalViewHide(9));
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
fn documents_and_start_page(rig: &mut Rig) {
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
    assert!(rig.lw.start_page.visible(), "the start page");
    rig.type_letter('q');
    rig.send(Message::FileNew);
    let id = rig.state.tab_manager.active_id().unwrap();
    rig.type_letter('w');
    rig.check("New from the start page, w", rig.doc(id), "w");
}
