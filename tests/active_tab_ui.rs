//! T0269: when a split or diff tab closes, by whatever way, the tab of the
//! document in front is drawn as the active one. T0270: a review that ends
//! after another view took its place leaves that view alone.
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

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

// `dispatch.rs` finds them at the root of its crate, as in `main.rs`.
use ferris_pad::{app, ui};

use app::domain::messages::Message;
use app::domain::settings::{AppSettings, TreePanelPosition};
use app::mcp::tools;
use app::plugins::widgets::{SplitDisplayMode, SplitPane, SplitViewRequest};
use app::services::shortcut_registry::ShortcutRegistry;
use app::services::window_geometry::ScreenRect;
use app::state::AppState;
use fltk::prelude::*;
use serde_json::json;
use support::pixels::Pixels;
use support::ui_layout::display_available;
use ui::main_window::{LayoutWidgets, build_main_window};

const TEXT: &str = "one\ntwo\n";
/// The split panel's height, the divider's, and the tabs, with b.txt in front
/// of a.txt and no split view.
type Layout = (i32, i32, Vec<bool>);
const CLOSED: fn() -> Layout = || (0, 0, vec![OFF, ON]);
/// Accept puts the view's right-hand text in the document.
const PLUGIN: &str = r#"
local M = { name = "test", version = "1.0.0", description = "accepts" }
function M.on_widget_action(api, widget_type, action, session_id, data)
  return { modified_content = data.right_content }
end
return M
"#;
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

    // T0270: a review that ends after another view took its place.
    for mode in [SplitDisplayMode::Tab, SplitDisplayMode::Panel] {
        rig.ends_late(dir, mode, "reload_file", |rig, _| {
            rig.call("reload_file", json!({"path": dir.join("b.txt")}));
        });
        rig.ends_late(dir, mode, "Reject", |rig, review| {
            rig.send(Message::SplitViewReject(review));
        });
        rig.ends_late(dir, mode, "Accept", |rig, review| {
            rig.send(Message::SplitViewAccept(review));
        });
    }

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
    rig.check("a document opened behind a review", &[OFF, OFF, OFF, OFF]);
    rig.send(Message::SplitViewReject(rig.session));
    rig.check("a document opened behind a review, closed", &[OFF, OFF, ON]);

    rig.review(dir);
    rig.send(Message::TabCloseActive);
    rig.check("its document closed", &[OFF, OFF, OFF]);
    rig.send(Message::SplitViewReject(rig.session));
    rig.check("its document closed, then the review", &[OFF, ON]);

    // T0270: an Accept that comes after another view took the place: the
    // plugin is not given that view's text, and the view stays.
    let mut text = rig.state.active_buffer();
    text.set_text("mine\n");
    rig.plugin_view(SplitDisplayMode::Tab);
    let first = rig.session;
    rig.review(dir);
    let before = rig.layout();
    rig.send(Message::SplitViewAccept(first));
    rig.check_layout("a plugin's view behind a review, Accept", &before);
    rig.check_text("a plugin's view behind a review, Accept", "mine\n");
    rig.send(Message::SplitViewReject(rig.session));
    // The view that is shown: the plugin gets its text.
    rig.plugin_view(SplitDisplayMode::Tab);
    rig.send(Message::SplitViewAccept(rig.session));
    rig.check_text("a plugin's view, Accept", TEXT);

    // T0270: Accept closes the view of a plugin that was turned off.
    for mode in [SplitDisplayMode::Panel, SplitDisplayMode::Tab] {
        rig.plugin_view(mode);
        let sessions = &mut rig.state.widget.widget_manager;
        sessions.clear_plugin_sessions("test");
        rig.send(Message::SplitViewAccept(rig.session));
        rig.check_layout(&format!("no plugin ({mode:?}), Accept"), &CLOSED());
    }

    assert!(rig.wrong.is_empty(), "\n{}", rig.wrong.join("\n"));
}

struct Rig {
    state: AppState,
    lw: LayoutWidgets,
    receiver: fltk::app::Receiver<Message>,
    /// The split view shown last.
    session: u32,
    wrong: Vec<String>,
}

impl Rig {
    fn new() -> Self {
        let settings = AppSettings {
            tabs_enabled: true,
            plugins_enabled: true,
            ..AppSettings::default()
        };
        fltk::app::set_visible_focus(false);
        let (sender, receiver) = fltk::app::channel::<Message>();
        let mut w = build_main_window(
            true,
            &sender,
            TreePanelPosition::default(),
            ScreenRect::new(0, 0, 1000, 700),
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
        let mut rig = Self {
            state,
            lw,
            receiver,
            session: 0,
            wrong: Vec::new(),
        };
        // The empty document of the launch.
        if let Some(id) = rig.state.tab_manager.lone_empty_untitled() {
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
                Message::DeferredOpenCliFile(_) => dispatch::handle_deferred(msg, state, lw, true),
                Message::TabSwitch(_) | Message::TabCloseActive => {
                    dispatch::handle_tab(msg, state, lw);
                }
                Message::SplitViewShow { session_id, .. } => {
                    self.session = session_id;
                    dispatch::handle_split_view(msg, state, lw);
                }
                Message::SplitViewAccept(_)
                | Message::SplitViewReject(_)
                | Message::SplitViewToggleMode(_) => dispatch::handle_split_view(msg, state, lw),
                _ => {}
            }
            dispatch::sync_start_page(state, lw);
            keyboard.after(state, lw);
            next = self.receiver.recv();
        }
    }

    /// Calls an MCP tool, as a client does.
    fn call(&mut self, tool: &str, arguments: serde_json::Value) {
        let params = json!({"name": tool, "arguments": arguments});
        let reply = tools::handle_call(&json!(1), &params, &mut self.state);
        assert!(!reply.contains("\"error\""), "{tool}: {reply}");
        while let Some(msg) = self.receiver.recv() {
            self.send(msg);
        }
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
        let sessions = &mut self.state.widget.widget_manager;
        let session_id = sessions.create_split_view_session("test");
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

    /// A review of b.txt, a plugin's view in its place, then the review's
    /// `end`: the view stays as it was, and so does the way out of it.
    fn ends_late(
        &mut self,
        dir: &Path,
        mode: SplitDisplayMode,
        how: &str,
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

        self.lw.split_panel.take_focus();
        let document = self.state.tab_manager.active_id().unwrap();
        self.send(Message::TabSwitch(document));
        if !self.state.editor.has_focus() {
            let wrong = "the editor does not take the keyboard after a click on its tab";
            self.wrong.push(format!("{what}: {wrong}"));
        }
        self.send(Message::SplitViewReject(view));
        self.check_layout(&format!("{what}, then the view"), &CLOSED());
    }

    fn layout(&mut self) -> Layout {
        // A hidden widget keeps its old height.
        let height = |shown: bool, h: i32| if shown { h } else { 0 };
        let panel = self.lw.split_panel.widget();
        let panel = height(panel.visible(), panel.h());
        let divider = self.lw.split_panel.divider.as_ref().unwrap();
        let divider = height(divider.visible(), divider.h());
        (panel, divider, self.tabs())
    }

    fn check_layout(&mut self, what: &str, expected: &Layout) {
        let now = self.layout();
        if now != *expected {
            self.wrong.push(format!(
                "{what}: panel, divider and tabs are {now:?}, not {expected:?}"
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
        let all = Pixels::of_window(&mut self.lw.wind);
        let bar = &self.state.tab_bar.as_ref().unwrap().widget;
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
