//! T0238: no key, paste or menu changes the split view's read-only right
//! pane, and accepting hands on the text that was proposed. Moving,
//! selecting, copying, scrolling and the menu's shortcuts still work there,
//! and an editable pane is edited as before.
//!
//! Builds the real main window, menu and `AppState`, with a plugin whose
//! accept writes back the pane's text, and sends real X events to the
//! window (see `zoom_wheel.rs`: X11 only, one test function, a private
//! display).

#![cfg(target_os = "linux")]

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::plugins::widgets::{SplitDisplayMode, SplitPane, SplitViewRequest};
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::build_menu;
use ferris_pad::ui::split_panel::SplitPanel;
use fltk::prelude::*;
use fltk::text::TextEditor;
use support::ui_layout::display_available;
use support::x11::{self, ALT_MASK, CONTROL_MASK, SHIFT_MASK};

const PLUGIN: &str = r#"
local M = { name = "accept-demo", version = "0.1.0", description = "test" }
function M.on_widget_action(api, widget_type, action, session_id, data)
  return { modified_content = data.right_content }
end
return M
"#;

const RETURN: u64 = 0xff0d;
const KP_ENTER: u64 = 0xff8d;
const TAB: u64 = 0xff09;
const BACKSPACE: u64 = 0xff08;
const DELETE: u64 = 0xffff;
const INSERT: u64 = 0xff63;
const HOME: u64 = 0xff50;
const RIGHT: u64 = 0xff53;
const DOWN: u64 = 0xff54;

#[test]
fn a_read_only_pane_takes_no_edits() {
    let root = tempfile::tempdir().unwrap();
    let plugin = root.path().join("config/ferrispad/plugins/accept-demo");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(plugin.join("init.lua"), PLUGIN).unwrap();
    std::fs::write(
        plugin.join("plugin.toml"),
        "name = \"accept-demo\"\nversion = \"0.1.0\"\ndescription = \"test\"\n\n[permissions]\n",
    )
    .unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if display_available() {
        run();
    }
}

/// The right pane's widget: the last child of the panel's content row.
fn right_pane(panel: &SplitPanel) -> TextEditor {
    let rows = panel.widget();
    let row = rows.child(rows.children() - 1).unwrap();
    let row = row.as_group().unwrap();
    let pane = row.child(row.children() - 1).unwrap();
    // SAFETY: `SplitPanel::new` builds the right pane as a `TextEditor`.
    unsafe { TextEditor::from_widget_ptr(pane.as_widget_ptr()) }
}

fn run() {
    let settings = AppSettings {
        tabs_enabled: true,
        plugins_enabled: true,
        ..AppSettings::default()
    };
    let (sender, receiver) = fltk::app::channel::<Message>();
    let mut w = build_main_window(
        true,
        &sender,
        TreePanelPosition::default(),
        ScreenRect::new(0, 0, 900, 700),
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
    w.wind.end();
    w.wind.show();
    let mut parent = w.right_col.clone().unwrap_or_else(|| w.flex.clone());
    let xid = w.wind.raw_handle() as u64;

    let proposed: String = (1..=99).map(|i| format!("proposed line {i}\n")).collect();
    let show = |state: &mut AppState, panel: &mut SplitPanel, read_only: bool| {
        let side = |read_only| SplitPane {
            content: proposed.clone(),
            read_only,
            ..SplitPane::default()
        };
        let request = SplitViewRequest {
            left: side(true),
            right: side(read_only),
            display_mode: SplitDisplayMode::Panel,
            ..SplitViewRequest::default()
        };
        let session = state
            .widget
            .widget_manager
            .create_split_view_session("accept-demo");
        let settings = state.settings.borrow().clone();
        state.widget.show_split_view(
            session,
            "accept-demo",
            &request,
            panel,
            &mut state.highlight,
            &mut state.view,
            &state.tab_manager,
            &settings,
        );
        session
    };
    // Pump FLTK until the X events sent are read; the Messages they send.
    let pump = || {
        let mut messages = Vec::new();
        for _ in 0..12 {
            fltk::app::wait_for(0.02).unwrap();
            while let Some(message) = receiver.recv() {
                messages.push(message);
            }
        }
        messages
    };

    let session = show(&mut state, &mut w.split_panel, true);
    parent.fixed(w.split_panel.widget(), w.split_panel.current_height());
    parent.recalc();
    pump();
    let mut pane = right_pane(&w.split_panel);
    let mut buffer = pane.buffer().unwrap();
    let (x, y) = (pane.x() + pane.w() / 3, pane.y() + 30);

    x11::click_button(xid, x, y, 1);
    pump();
    assert!(pane.has_focus(), "a click puts the keyboard in the pane");
    let clipboard = || {
        fltk::app::copy("PASTED");
        fltk::app::copy2("PASTED");
    };

    // Every way in, each on a fresh text with a selection and without one.
    let ctrl_shift = CONTROL_MASK | SHIFT_MASK;
    let keys: &[(&str, u64, u32)] = &[
        ("a letter", 0x71, 0),
        ("a capital", 0x71, SHIFT_MASK),
        ("a digit", 0x37, 0),
        ("Space", 0x20, 0),
        ("Enter", RETURN, 0),
        ("Shift+Enter", RETURN, SHIFT_MASK),
        ("Ctrl+Enter", RETURN, CONTROL_MASK),
        ("keypad Enter", KP_ENTER, 0),
        ("Tab", TAB, 0),
        ("Backspace", BACKSPACE, 0),
        ("Ctrl+Backspace", BACKSPACE, CONTROL_MASK),
        ("Delete", DELETE, 0),
        ("Shift+Delete", DELETE, SHIFT_MASK),
        ("Ctrl+X", 0x78, CONTROL_MASK),
        ("Ctrl+V", 0x76, CONTROL_MASK),
        ("Shift+Insert", INSERT, SHIFT_MASK),
        ("Ctrl+Z", 0x7a, CONTROL_MASK),
        ("Ctrl+Shift+Z", 0x7a, ctrl_shift),
        ("Ctrl+/", 0x2f, CONTROL_MASK),
        ("Ctrl+Y", 0x79, CONTROL_MASK),
    ];
    let mut failures = Vec::new();
    let mut check = |what: &str, buffer: &mut fltk::text::TextBuffer, sent: Vec<Message>| {
        let text = buffer.text();
        if text != proposed {
            let line = text.lines().zip(proposed.lines()).find(|(a, b)| a != b);
            failures.push(format!("{what}: changed, first at {line:?}"));
        }
        // Nor does the menu's Undo, Cut or Paste run on the document instead.
        if !sent.is_empty() {
            failures.push(format!("{what}: {} message(s)", sent.len()));
        }
        buffer.set_text(&proposed);
    };
    for &(name, key, mask) in keys {
        for selected in [false, true] {
            // Something to undo, and to redo.
            buffer.set_text(&proposed[1..]);
            buffer.insert(0, "p");
            buffer.insert(0, "x");
            let _ = buffer.undo();
            clipboard();
            pane.set_insert_position(5);
            if selected {
                buffer.select(3, 9);
            }
            x11::key(xid, key, mask);
            let sent = pump();
            check(&format!("{name}, selected: {selected}"), &mut buffer, sent);
        }
    }
    clipboard();
    x11::click_button(xid, x, y, 2);
    let sent = pump();
    check("the middle button", &mut buffer, sent);
    // The right-click menu: Cut is its first item, Paste its third.
    for (name, downs) in [("menu Cut", 1), ("menu Paste", 3)] {
        clipboard();
        x11::click_button(xid, x, y, 3);
        for _ in 0..downs {
            x11::key(xid, DOWN, 0);
        }
        x11::key(xid, RETURN, 0);
        let sent = pump();
        check(name, &mut buffer, sent);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));

    // Moving, selecting and copying.
    pane.set_insert_position(5);
    x11::key(xid, HOME, 0);
    x11::key(xid, RIGHT, 0);
    x11::key(xid, DOWN, 0);
    pump();
    let second_line = proposed.find('\n').unwrap() as i32 + 1;
    assert_eq!(pane.insert_position(), second_line + 1, "the arrows");
    x11::key(xid, RIGHT, SHIFT_MASK);
    x11::key(xid, RIGHT, SHIFT_MASK);
    pump();
    assert_eq!(buffer.selection_text(), "ro", "Shift+Right selects");
    x11::key(xid, 0x63, CONTROL_MASK);
    pump();
    x11::key(xid, 0x61, CONTROL_MASK);
    pump();
    assert_eq!(buffer.selection_text(), proposed, "Ctrl+A selects all");
    buffer.unselect();

    // The wheel scrolls both panes to the same line, as in the left pane.
    let top = |panel: &SplitPanel| {
        let rows = panel.widget();
        let row = rows.child(rows.children() - 1).unwrap();
        let row = row.as_group().unwrap();
        [0, 1].map(|i| {
            let pane = row.child(row.children() - 2 + i).unwrap();
            // SAFETY: both panes are at least a `TextDisplay`.
            let pane = unsafe { fltk::text::TextDisplay::from_widget_ptr(pane.as_widget_ptr()) };
            pane.scroll_row()
        })
    };
    let mut steps = Vec::new();
    for px in [x, x - pane.w()] {
        pane.scroll(1, 0);
        x11::wheel(xid, px, y, false, 0);
        pump();
        steps.push(top(&w.split_panel));
        x11::wheel(xid, px, y, true, 0);
        x11::wheel(xid, px, y, true, 0);
        pump();
    }
    assert_eq!(steps[0][0], steps[0][1], "both panes: {steps:?}");
    assert_eq!(steps[0], steps[1], "the same step over either pane");
    assert!(steps[0][0] > 1, "scrolled: {steps:?}");

    // The menu's Find is reached.
    x11::click_button(xid, x, y, 1);
    pump();
    x11::key(xid, 0x66, CONTROL_MASK);
    let sent = pump();
    assert!(
        matches!(sent[..], [Message::ShowFind]),
        "Ctrl+F: {} message(s)",
        sent.len()
    );

    // Accepting hands on the proposed text.
    x11::key(xid, 0x71, 0);
    x11::key(xid, 0x71, ALT_MASK);
    pump();
    state.widget.handle_split_view_accept(
        session,
        &mut w.split_panel,
        &mut state.plugins,
        &state.tab_manager,
        &mut state.editor,
    );
    let accepted = state.editor.buffer().unwrap().text();
    assert_eq!(accepted, proposed, "what accepting wrote");
    assert!(!w.split_panel.is_visible());

    // An editable pane: typed text, Enter, undo and paste, and accepted.
    let session = show(&mut state, &mut w.split_panel, false);
    pump();
    x11::click_button(xid, x, y, 1);
    pump();
    pane.set_insert_position(0);
    x11::key(xid, 0x71, 0);
    x11::key(xid, RETURN, 0);
    pump();
    assert_eq!(buffer.text(), format!("q\n{proposed}"), "typed");
    x11::key(xid, BACKSPACE, 0);
    x11::key(xid, 0x76, CONTROL_MASK);
    pump();
    // "ro" was copied from the read-only pane.
    assert_eq!(buffer.text(), format!("qro{proposed}"), "pasted");
    state.widget.handle_split_view_accept(
        session,
        &mut w.split_panel,
        &mut state.plugins,
        &state.tab_manager,
        &mut state.editor,
    );
    let accepted = state.editor.buffer().unwrap().text();
    assert_eq!(accepted, format!("qro{proposed}"), "the reader's own text");

    // And read-only again.
    show(&mut state, &mut w.split_panel, true);
    pump();
    x11::click_button(xid, x, y, 1);
    x11::key(xid, 0x71, 0);
    pump();
    assert_eq!(buffer.text(), proposed, "read-only after an editable one");
}
