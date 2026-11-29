//! T0135: "Open files in the running window" takes effect when Settings is
//! saved, without a restart, in both directions. Builds the real main window
//! and `AppState` (as `main.rs` does), so it needs a display: like
//! `tests/active_doc_menus.rs` it is skipped without one unless
//! `FERRISPAD_REQUIRE_UI_TESTS=1` (CI and the gates run it under xvfb-run).
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.
#![cfg(unix)]

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use ferris_pad::app::controllers::single_instance::SingleInstanceController;
use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::single_instance::{
    Forward, OpenRequest, encode, endpoint_in, forward,
};
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::build_menu;
use support::ui_layout::display_available;

#[test]
fn single_instance_setting_switches_the_listener_without_a_restart() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function. Keeps
    // AppState (themes, plugins, session) away from the user's real dirs.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if !display_available() {
        return;
    }

    let settings = AppSettings {
        tabs_enabled: true,
        ..AppSettings::default()
    };
    let (sender, _receiver) = fltk::app::channel::<Message>();
    let mut w = build_main_window(
        true,
        &sender,
        TreePanelPosition::default(),
        ScreenRect::new(0, 0, 800, 600),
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

    // As main.rs does at startup, with the endpoint in a private temp dir.
    let path = endpoint_in(&root.path().join("run").join("ferrispad"), None).unwrap();
    state.single_instance = Some(SingleInstanceController::new(Some(path.clone()), || {
        Box::new(|_: OpenRequest| true)
    }));
    state.sync_single_instance();
    let files = vec!["a.txt".to_string()];
    let message = encode(std::path::Path::new("/w"), &files, None, false, None).unwrap();
    assert_eq!(forward(&path, &message), Forward::Sent, "on at startup");

    // Settings saved with the option off: the listener stops at once.
    let off = AppSettings {
        open_in_running_window: false,
        ..settings.clone()
    };
    state.settings_saved(off, false);
    assert!(!path.exists(), "the socket is removed");
    assert_eq!(forward(&path, &message), Forward::NoServer);

    // Saved with it on again: back, with no restart.
    state.settings_saved(settings, false);
    assert!(path.exists(), "the socket is back");
    assert_eq!(forward(&path, &message), Forward::Sent);

    if let Some(controller) = state.single_instance.as_mut() {
        controller.set_listening(false);
    }
}
