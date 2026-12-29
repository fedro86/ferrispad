//! T0231: Ctrl + Right Shift lays the document out right to left, Ctrl +
//! Left Shift goes back, each document keeps its own order, and the menu,
//! the status bar and the split view follow.
//!
//! Builds the real main window, menu and `AppState` and installs the real
//! dispatch hook (as `main.rs` does), then sends real X key events. Needs a
//! display: like `tests/line_endings_ui.rs` it is skipped without one unless
//! `FERRISPAD_REQUIRE_UI_TESTS=1` (the gates and CI run it under `xvfb-run`,
//! on a private display). X11 only.
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use ferris_pad::app::domain::document::{DocumentId, FileText};
use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::reading_order::ReadingOrder;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::{build_menu, reading_order_path};
use ferris_pad::ui::split_panel::SplitPanel;
use fltk::prelude::*;
use fltk::text::{TextDisplay, TextEditor, WrapMode};
use support::ui_layout::display_available;
use support::x11;

const SHIFT_L: u64 = 0xffe1;
const SHIFT_R: u64 = 0xffe2;
const CONTROL_L: u64 = 0xffe3;
const ALT_L: u64 = 0xffe9;
const CTRL_SHIFT: u32 = x11::CONTROL_MASK | x11::SHIFT_MASK;
const RTL: Option<&str> = Some("Right to Left");

#[test]
fn the_reading_order_follows_each_document() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function. Keeps
    // AppState (themes, plugins, session, settings) away from the user's
    // real dirs.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if !display_available() {
        return;
    }
    let mut app = App::new();
    the_shortcuts(&mut app);
    each_document_keeps_its_own(&mut app);
    the_menu(&mut app);
    a_long_line_scrolled_to_its_end(&mut app);
    the_cursor_comes_into_view(&mut app);
    the_cursors_row_is_out_of_view(&mut app);
    the_place_in_the_text_stays(&mut app);
    the_split_view(&mut app);
}

struct App {
    state: AppState,
    split: SplitPanel,
    receiver: fltk::app::Receiver<Message>,
    xid: u64,
}

impl App {
    fn new() -> Self {
        let settings = AppSettings {
            tabs_enabled: true,
            word_wrap_enabled: false,
            ..AppSettings::default()
        };
        let (sender, receiver) = fltk::app::channel::<Message>();
        let mut w = build_main_window(
            true,
            &sender,
            TreePanelPosition::default(),
            ScreenRect::new(0, 0, 900, 600),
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
        ferris_pad::ui::layout_shortcut::install(sender, &w.wind, &state.editor, &w.split_panel);
        w.wind.end();
        w.wind.show();
        let mut app = Self {
            state,
            split: w.split_panel,
            receiver,
            xid: 0,
        };
        app.pump();
        app.xid = w.wind.raw_handle() as u64;
        let _ = app.state.editor.take_focus();
        app
    }

    /// The main loop, for the reading order; the status bar's text for it.
    fn pump(&mut self) -> Option<&'static str> {
        let mut status = None;
        x11::sync();
        for _ in 0..15 {
            fltk::app::wait_for(0.02).unwrap();
            while let Some(msg) = self.receiver.recv() {
                if let Message::SetReadingOrder(order) = msg {
                    self.state.set_reading_order(order, &self.split);
                }
            }
            status = self.state.reading_order_status(&mut self.split);
        }
        // `wait_for` draws before it handles the events, and FLTK scrolls when
        // it draws.
        fltk::app::flush();
        status
    }

    fn open(&mut self, name: &str, text: &str) -> DocumentId {
        let id = self
            .state
            .tab_manager
            .add_from_file(name.to_string(), &FileText::from_file(text.to_string()));
        self.state.switch_to_document(id);
        self.pump();
        id
    }

    /// Ctrl held, `shift` down, `between` pressed, `shift` up.
    fn ctrl_shift(&mut self, shift: u64, between: &[u64]) -> Option<&'static str> {
        x11::key_event(self.xid, CONTROL_L, 0, true);
        x11::key_event(self.xid, shift, x11::CONTROL_MASK, true);
        for &key in between {
            x11::key(self.xid, key, CTRL_SHIFT);
        }
        x11::key_event(self.xid, shift, CTRL_SHIFT, false);
        x11::key_event(self.xid, CONTROL_L, x11::CONTROL_MASK, false);
        self.pump()
    }

    /// Whether the editor starts its first line at the right edge.
    fn editor_is_rtl(&self) -> bool {
        starts_right(&self.state.editor)
    }

    fn checked(&self) -> Vec<ReadingOrder> {
        ReadingOrder::ALL
            .into_iter()
            .filter(|&order| {
                self.state
                    .menu
                    .find_item(&reading_order_path(order))
                    .is_some_and(|item| item.value())
            })
            .collect()
    }
}

/// An empty first line starts at the edge its paragraph is laid out from.
fn starts_right<D: DisplayExt>(display: &D) -> bool {
    display.position_to_xy(0).0 > display.x() + display.w() / 2
}

fn the_shortcuts(app: &mut App) {
    app.open("/t0231/a.txt", "\nHello world\n");
    assert!(!app.editor_is_rtl());
    assert_eq!(app.checked(), [ReadingOrder::LeftToRight]);

    assert_eq!(app.ctrl_shift(SHIFT_R, &[]), RTL, "Ctrl + Right Shift");
    assert!(app.editor_is_rtl());
    assert_eq!(app.checked(), [ReadingOrder::RightToLeft]);
    assert!(
        !app.state.tab_manager.active_doc().unwrap().is_dirty(),
        "the text did not change"
    );
    assert_eq!(app.ctrl_shift(SHIFT_L, &[]), None, "Ctrl + Left Shift");
    assert!(!app.editor_is_rtl());
    assert_eq!(app.checked(), [ReadingOrder::LeftToRight]);

    // Other shortcuts with Ctrl and Shift: no change.
    for (key, what) in [
        (0x73, "S"),
        (0xff09, "Tab"),
        (0xff53, "Right"),
        (ALT_L, "Alt"),
    ] {
        assert_eq!(app.ctrl_shift(SHIFT_R, &[key]), None, "Ctrl+Shift+{what}");
    }
    // Shift alone, and with Alt.
    x11::key(app.xid, SHIFT_R, 0);
    x11::key(app.xid, SHIFT_R, x11::CONTROL_MASK | x11::ALT_MASK);
    assert_eq!(app.pump(), None);
    // Something else in between is not a Shift alone, also when Shift, still
    // held, repeats after it, as on Windows.
    let xid = app.xid;
    let in_between: [(&str, &dyn Fn()); 3] = [
        ("a click", &|| x11::click(xid, 300, 300, CTRL_SHIFT)),
        ("a wheel notch", &|| {
            x11::wheel(xid, 300, 300, true, CTRL_SHIFT)
        }),
        ("another window", &|| {
            x11::focus(xid, false);
            x11::focus(xid, true);
        }),
    ];
    for (what, happens) in in_between {
        x11::key_event(xid, CONTROL_L, 0, true);
        x11::key_event(xid, SHIFT_R, x11::CONTROL_MASK, true);
        happens();
        x11::key_event(xid, SHIFT_R, CTRL_SHIFT, true);
        x11::key_event(xid, SHIFT_R, CTRL_SHIFT, false);
        assert_eq!(app.pump(), None, "{what} in between");
    }
    // Shift came up in another window: the next press works all the same.
    x11::key_event(xid, SHIFT_R, x11::CONTROL_MASK, true);
    x11::focus(xid, false);
    x11::focus(xid, true);
    assert_eq!(app.ctrl_shift(SHIFT_R, &[]), RTL, "after a lost release");
    assert_eq!(app.ctrl_shift(SHIFT_L, &[]), None);
    // The keyboard is not in the text.
    fltk::app::set_focus(&app.state.menu);
    assert_eq!(app.ctrl_shift(SHIFT_R, &[]), None, "not in the text");
    let _ = app.state.editor.take_focus();
}

fn each_document_keeps_its_own(app: &mut App) {
    let first = app.open("/t0231/first.txt", "\nfirst\n");
    assert_eq!(app.ctrl_shift(SHIFT_R, &[]), RTL);
    let second = app.open("/t0231/second.txt", "\nsecond\n");
    assert_eq!(app.pump(), None, "a new tab has the default order");
    assert!(!app.editor_is_rtl());

    app.state.switch_to_document(first);
    assert!(app.editor_is_rtl(), "as soon as its tab shows");
    assert_eq!(app.pump(), RTL);
    assert_eq!(app.checked(), [ReadingOrder::RightToLeft]);
    app.state.switch_to_document(second);
    assert!(!app.editor_is_rtl());
    assert_eq!(app.pump(), None);
    assert_eq!(app.checked(), [ReadingOrder::LeftToRight]);

    // What a session restore does: another active document, then the bind.
    app.state.tab_manager.set_active(first);
    app.state.bind_active_buffer();
    assert!(app.editor_is_rtl(), "as soon as it is bound");
}

fn the_menu(app: &mut App) {
    app.open("/t0231/menu.txt", "\nmenu\n");
    let click = |app: &mut App, order| {
        let mut item = app
            .state
            .menu
            .find_item(&reading_order_path(order))
            .expect("the item");
        item.do_callback(&app.state.menu);
        app.pump()
    };
    assert_eq!(click(app, ReadingOrder::RightToLeft), RTL);
    assert!(app.editor_is_rtl());
    assert_eq!(app.checked(), [ReadingOrder::RightToLeft]);
    assert_eq!(click(app, ReadingOrder::LeftToRight), None);
    assert!(!app.editor_is_rtl());
    assert_eq!(app.checked(), [ReadingOrder::LeftToRight]);
}

/// Word wrap off, the view scrolled right to the end of a long line: the
/// short lines are still in view after a change of order.
fn a_long_line_scrolled_to_its_end(app: &mut App) {
    // No space at its end: right to left it would be left of the whole line.
    let long = "word ".repeat(400).trim_end().to_string();
    app.state.editor.wrap_mode(WrapMode::None, 0);
    app.open("/t0231/long.txt", &format!("\n{long}\n"));
    app.state.editor.set_insert_position(1 + long.len() as i32);
    app.state.editor.show_insert_position();
    app.pump();
    let editor = &app.state.editor;
    assert!(editor.position_to_xy(0).0 < editor.x(), "scrolled right");
    assert_eq!(app.ctrl_shift(SHIFT_R, &[]), RTL);
    let editor = &app.state.editor;
    let x = editor.position_to_xy(0).0;
    assert!(
        x > editor.x() + editor.w() / 2 && x <= editor.x() + editor.w(),
        "the empty line starts at the right edge, not at {x}"
    );

    // Back to the default: the cursor, at the line's end, is in view.
    assert_eq!(app.ctrl_shift(SHIFT_L, &[]), None);
    let cursor_x = |app: &App| {
        let editor = &app.state.editor;
        editor.position_to_xy(editor.insert_position()).0 - editor.x()
    };
    let x = cursor_x(app);
    assert!(
        x > 0 && x <= app.state.editor.w(),
        "the cursor is in view, not at {x}"
    );
    // The default chosen again does not scroll, wherever the view is.
    app.state.editor.scroll(1, 0);
    app.pump();
    let x = cursor_x(app);
    assert!(x > app.state.editor.w(), "scrolled away from the cursor");
    assert_eq!(app.ctrl_shift(SHIFT_L, &[]), None);
    assert_eq!(cursor_x(app), x, "no change, no scrolling");
}

/// Word wrap off, the cursor at either end of a long line, Latin or Arabic:
/// it is in view after each change of order.
fn the_cursor_comes_into_view(app: &mut App) {
    let mut wrong = Vec::new();
    for word in ["word ", "كلمة "] {
        let long = word.repeat(400);
        app.open("/t0231/ends.txt", &format!("{long}\n"));
        for at in [0, long.len() as i32] {
            app.state.editor.set_insert_position(at);
            app.state.editor.show_insert_position();
            for (shift, status) in [(SHIFT_R, RTL), (SHIFT_L, None)] {
                assert_eq!(app.ctrl_shift(shift, &[]), status);
                let editor = &app.state.editor;
                let left = editor.x() + editor.linenumber_width();
                let right = editor.x() + editor.w();
                let x = editor.position_to_xy(at).0;
                if !(left..=right).contains(&x) {
                    wrong.push(format!("{word}at {at}, {status:?}: {x}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "not in view: {wrong:#?}");
}

/// Word wrap off, the view scrolled sideways and the cursor on a row out of
/// view: a change of order goes to the lines' start, and stays on its rows.
fn the_cursors_row_is_out_of_view(app: &mut App) {
    let long = "word ".repeat(400);
    app.open(
        "/t0231/far.txt",
        &format!("\n{long}\n{}", "line\n".repeat(300)),
    );
    let end = app.state.editor.buffer().unwrap().length();
    app.state.editor.set_insert_position(end);
    for (shift, status) in [(SHIFT_R, RTL), (SHIFT_L, None)] {
        // The long line has to be on screen before the view can go along it.
        for sideways in [0, 3000] {
            app.state.editor.scroll(1, sideways);
            app.pump();
        }
        let editor = &app.state.editor;
        let width = editor.x()..=editor.x() + editor.w();
        let x = editor.position_to_xy(0).0;
        assert!(!width.contains(&x), "scrolled sideways: {x}");
        assert_eq!(app.ctrl_shift(shift, &[]), status);
        let editor = &app.state.editor;
        assert_eq!(editor.scroll_row(), 1, "{status:?}: not to the cursor");
        let x = editor.position_to_xy(0).0;
        assert!(width.contains(&x), "{status:?}: the empty line is at {x}");
    }
}

/// A change of order keeps the lines in view, and a tab shows its cursor's
/// line again whatever the order of the tab before it.
fn the_place_in_the_text_stays(app: &mut App) {
    let lines: String = (1..=300).map(|n| format!("line {n}\n")).collect();
    let at = lines.find("line 200\n").unwrap() as i32;
    let short = app.open("/t0231/short.txt", "\nshort\n");
    let long = app.open("/t0231/300-lines.txt", &lines);
    app.state.editor.set_insert_position(at);
    app.state.editor.show_insert_position();
    app.pump();
    let row = app.state.editor.scroll_row();
    assert!(row > 100, "{row}");
    assert_eq!(app.ctrl_shift(SHIFT_R, &[]), RTL);
    assert_eq!(app.state.editor.scroll_row(), row);
    app.state.switch_to_document(short);
    assert_eq!(app.pump(), None);
    app.state.switch_to_document(long);
    assert_eq!(app.pump(), RTL);
    let editor = &app.state.editor;
    let y = editor.position_to_xy(at).1;
    assert!(
        editor.scroll_row() > 100 && y > editor.y() && y < editor.y() + editor.h(),
        "line 200 in view"
    );
}

/// The split view's panes follow the document they show, not the active tab,
/// and the shortcut works in them.
fn the_split_view(app: &mut App) {
    let shown = app.open("/t0231/shown.txt", "\nshown\n");
    app.split
        .set_document(Some(shown), ReadingOrder::LeftToRight);
    app.split.show_existing();
    let mut parent = fltk::group::Flex::from_dyn_widget(&app.split.container.parent().unwrap())
        .expect("the column of the split view");
    parent.fixed(app.split.widget(), 250);
    parent.recalc();
    app.pump();
    let content = app.split.container.child(3).unwrap().as_group().unwrap();
    let left = TextDisplay::from_dyn_widget(&content.child(0).unwrap()).unwrap();
    let right = TextEditor::from_dyn_widget(&content.child(1).unwrap()).unwrap();
    let panes = || (starts_right(&left), starts_right(&right));
    assert_eq!(panes(), (false, false));

    // From the editor: the active document is the one the panes show.
    let _ = app.state.editor.take_focus();
    assert_eq!(app.ctrl_shift(SHIFT_R, &[]), RTL);
    assert_eq!(panes(), (true, true));

    // Another tab: the panes still show the first one.
    app.open("/t0231/other.txt", "\nother\n");
    assert_eq!(app.pump(), None);
    assert_eq!(panes(), (true, true));

    // From each pane: its document changes, the active one does not.
    for (x, y, pane) in [
        (left.x() + 100, left.y() + 60, "left"),
        (right.x() + 100, right.y() + 60, "right"),
    ] {
        x11::click(app.xid, x, y, 0);
        app.pump();
        assert!(app.split.has_focus(), "a click in the {pane} pane");
        assert_eq!(app.ctrl_shift(SHIFT_L, &[]), None);
        assert_eq!(panes(), (false, false), "in the {pane} pane");
        assert_eq!(app.ctrl_shift(SHIFT_R, &[]), None, "the active one's");
        assert_eq!(panes(), (true, true), "in the {pane} pane");
        assert!(!app.editor_is_rtl());
    }
    app.state.switch_to_document(shown);
    assert_eq!(app.pump(), RTL);
    the_panes_stay_side_by_side(app, shown, left, right);
}

/// The panes are read side by side: a change of order takes both to the lines'
/// start, wherever the cursor of one is, and a new request, which scrolls them
/// to its first change, is not taken back to the cursor.
fn the_panes_stay_side_by_side(
    app: &mut App,
    shown: DocumentId,
    mut left: TextDisplay,
    mut right: TextEditor,
) {
    let text = format!("\n{}\n{}", "كلمة ".repeat(200), "line\n".repeat(100));
    left.buffer().unwrap().set_text(&text);
    right.buffer().unwrap().set_text(&text);
    left.scroll(1, 0);
    right.scroll(1, 0);
    app.pump();
    x11::click(app.xid, right.x() + 100, right.y() + 30, 0);
    app.pump();
    for shift in [SHIFT_L, SHIFT_R] {
        left.scroll(1, 500);
        right.scroll(1, 500);
        app.pump();
        assert_eq!((left.scroll_col(), right.scroll_col()), (500, 500));
        app.ctrl_shift(shift, &[]);
        assert_eq!((left.scroll_col(), right.scroll_col()), (0, 0));
    }
    app.split
        .set_document(Some(shown), ReadingOrder::LeftToRight);
    left.scroll(50, 0);
    right.scroll(50, 0);
    app.state
        .tab_manager
        .doc_by_id_mut(shown)
        .unwrap()
        .reading_order = ReadingOrder::LeftToRight;
    app.pump();
    assert_eq!((left.scroll_row(), right.scroll_row()), (50, 50));
}
