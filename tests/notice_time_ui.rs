//! T0268: a notice at the top of the window, and the green "All checks
//! passed" bar, stay their whole time, whatever was shown before them, and
//! one timer at most runs for each.
//!
//! The real main window, the app's own Messages and the real 4 and 5
//! seconds. Only something hidden too early fails, so a busy machine cannot
//! make this red. Needs a display, as `tests/zoom_wheel.rs`; Linux only, as
//! the other tests with `dispatch.rs`. One test function on purpose: fltk-rs
//! pins its "UI thread" to the first thread that creates a window.

#![cfg(target_os = "linux")]

#[allow(dead_code)] // the handlers of the messages this test never sends
#[path = "../src/dispatch.rs"]
mod dispatch;
mod support;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

// `dispatch.rs` finds them at the root of its crate, as in `main.rs`.
use ferris_pad::{app, ui};

use app::domain::messages::Message;
use app::domain::settings::{AppSettings, TreePanelPosition};
use app::plugins::{Diagnostic, DiagnosticLevel};
use app::services::window_geometry::ScreenRect;
use app::state::AppState;
use fltk::prelude::*;
use support::ui_layout::display_available;
use ui::main_window::{LayoutWidgets, build_main_window};
use ui::toast::ToastLevel;

#[test]
fn a_notice_stays_its_whole_time() {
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
    let (sender, receiver) = fltk::app::channel::<Message>();
    let mut w = build_main_window(
        true,
        &sender,
        TreePanelPosition::default(),
        ScreenRect::new(0, 0, 1000, 700),
    );
    let mut state = AppState::new(
        w.editor_container,
        w.wind.clone(),
        w.menu.clone(),
        w.flex.clone(),
        w.update_banner_frame.clone(),
        sender,
        Rc::new(RefCell::new(AppSettings::default())),
        false,
        false,
        false,
        true,
        w.tab_bar,
        "default".to_string(),
    );
    w.wind.end();
    w.wind.show();
    let mut lw = LayoutWidgets {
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
    let notice = || Message::ToastShow(ToastLevel::Info, "Not reloaded".to_string());
    let doc = state.tab_manager.add_untitled();
    state.switch_to_document(doc);
    let lint = |state: &mut AppState, found, lw: &mut LayoutWidgets| {
        let doc = state.tab_manager.doc_by_id_mut(doc).unwrap();
        doc.set_diagnostics(found);
        dispatch::handle_diagnostic(Message::DiagnosticsUpdate, state, lw);
    };
    let handle = |message, state: &mut AppState, lw: &mut LayoutWidgets| match message {
        Message::ToastShow(..) | Message::ToastHide => dispatch::handle_toast(message, lw),
        Message::DiagnosticsUpdate
        | Message::DiagnosticsClear
        | Message::DiagnosticsAutoDismiss => dispatch::handle_diagnostic(message, state, lw),
        _ => {}
    };

    let mut wrong = Vec::new();

    // As the session restore does: shown, and hidden when it is done.
    lw.toast.show(ToastLevel::Info, "Restoring session...");
    lw.toast.hide();
    if lw.toast.hide_timer.running() {
        wrong.push("a timer runs after the notice is hidden".to_string());
    }
    // As a tab with a passed check, and then one with a problem.
    lint(&mut state, Vec::new(), &mut lw);
    let problem = Diagnostic {
        line: 1,
        column: None,
        message: "unused".to_string(),
        level: DiagnosticLevel::Warning,
        source: "lint".to_string(),
        fix_message: None,
        url: None,
    };
    lint(&mut state, vec![problem], &mut lw);
    if lw.diagnostic_panel.hide_timer.running() {
        wrong.push("a timer runs after a list took the bar's place".to_string());
    }
    // And then one without a check.
    lint(&mut state, Vec::new(), &mut lw);
    handle(Message::DiagnosticsClear, &mut state, &mut lw);
    if lw.diagnostic_panel.hide_timer.running() {
        wrong.push("a timer runs after the bar is hidden".to_string());
    }
    // Taken before the timers start: a pause of this process anywhere makes
    // the measured time longer, never shorter.
    let mut shown = Instant::now();
    for _ in 0..2 {
        std::thread::sleep(Duration::from_millis(400));
        shown = Instant::now();
        handle(notice(), &mut state, &mut lw);
        lint(&mut state, Vec::new(), &mut lw);
    }

    // The last ones, until each is hidden, and the timers that went off.
    let (mut notice_stayed, mut bar_stayed) = (None, None);
    let (mut notice_timers, mut bar_timers) = (0, 0);
    while notice_stayed.is_none() || bar_stayed.is_none() {
        assert!(shown.elapsed().as_secs() < 60, "one is never hidden");
        let _ = fltk::app::wait_for(0.1);
        while let Some(message) = receiver.recv() {
            notice_timers += usize::from(matches!(message, Message::ToastHide));
            bar_timers += usize::from(matches!(message, Message::DiagnosticsAutoDismiss));
            handle(message, &mut state, &mut lw);
        }
        let now = shown.elapsed().as_secs_f64();
        if lw.toast.current_height() == 0 {
            notice_stayed.get_or_insert(now);
        }
        if lw.diagnostic_panel.current_height() == 0 {
            bar_stayed.get_or_insert(now);
        }
    }

    // FLTK's clock is not `Instant`'s: a little room between the two.
    for (what, stayed, whole, timers) in [
        ("the notice", notice_stayed, 4.0, notice_timers),
        ("the green bar", bar_stayed, 5.0, bar_timers),
    ] {
        let stayed = stayed.unwrap();
        if stayed < whole - 0.1 {
            wrong.push(format!("{what} was hidden after {stayed:.1} s of {whole}"));
        }
        if timers != 1 {
            wrong.push(format!("{what}: {timers} timers went off, not 1"));
        }
    }

    // On a busy machine an earlier timer can go off just before something new
    // is shown, and its message is handled after that.
    handle(notice(), &mut state, &mut lw);
    handle(Message::ToastHide, &mut state, &mut lw);
    if lw.toast.current_height() == 0 {
        wrong.push("a late message of an earlier notice hid the new one".to_string());
    }
    lint(&mut state, Vec::new(), &mut lw);
    handle(Message::DiagnosticsAutoDismiss, &mut state, &mut lw);
    if lw.diagnostic_panel.current_height() == 0 {
        wrong.push("a late message of an earlier green bar hid the new one".to_string());
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
