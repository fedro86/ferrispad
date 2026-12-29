//! T0211: unsaved edits that come back unbound from their file are
//! announced. Builds the real main window and `AppState` (as `main.rs`
//! does), restores a session whose file was deleted, and reads the
//! Messages the restore sent. Like `tests/active_doc_menus.rs` it needs a
//! display: skipped without one unless `FERRISPAD_REQUIRE_UI_TESTS=1` (CI
//! and the gates run it under `xvfb-run`).
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

mod support;

use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::services::session::{
    DocumentSession, SessionData, SessionRestore, session_dir,
};
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::build_menu;
use ferris_pad::ui::toast::ToastLevel;
use support::ui_layout::display_available;

#[test]
fn unbound_edits_are_announced_by_a_toast() {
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

    // A session whose file had unsaved edits, and is gone since.
    let gone = root.path().join("files").join("notes.txt");
    let dir = session_dir("default");
    // Before touching anything: on a platform whose dirs ignore XDG_* this
    // would be the user's real session dir.
    assert!(dir.starts_with(root.path()), "session dir is the temp one");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("00000000000e0211.tmp"), "the edit never saved\n").unwrap();
    let session = SessionData {
        version: 1,
        active_index: 0,
        documents: vec![DocumentSession {
            file_path: Some(gone.to_string_lossy().into_owned()),
            display_name: "notes.txt".to_string(),
            cursor_position: 0,
            temp_file: Some("00000000000e0211.tmp".to_string()),
            was_dirty: true,
            group_index: None,
            owner: None,
            part: None,
            encoding: None,
            disk: None,
            reading_order: Default::default(),
        }],
        last_open_directory: None,
        groups: vec![],
        instance_id: None,
    };
    fs::write(
        dir.join("session.json"),
        serde_json::to_string_pretty(&session).unwrap(),
    )
    .unwrap();

    // Build the window and the state as main.rs does.
    let settings = AppSettings {
        tabs_enabled: true,
        session_restore: SessionRestore::Full,
        ..AppSettings::default()
    };
    let (sender, receiver) = fltk::app::channel::<Message>();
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
    while receiver.recv().is_some() {}

    state.restore_session();
    let active = state.tab_manager.active_doc().expect("a restored tab");
    assert_eq!(
        (active.file_path.clone(), active.is_dirty()),
        (None, true),
        "the edits are not in an unbound tab"
    );
    let mut toasts = Vec::new();
    while let Some(message) = receiver.recv() {
        if let Message::ToastShow(level, text) = message {
            toasts.push((level, text));
        }
    }
    assert_eq!(
        toasts,
        vec![(
            ToastLevel::Warning,
            "The unsaved edits of notes.txt are in Untitled: the file no longer exists".to_string()
        )],
        "the restore's notice is not shown as one warning toast"
    );
}
