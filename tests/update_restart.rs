//! T0260: the restart after an update asks about unsaved changes, as closing
//! the window does, and starts nothing before the session is saved.
//!
//! The update window sends `RestartAfterUpdate` once the update is installed.
//! `main.rs` starts the new version only for `DispatchResult::Restart`, after
//! its loop: that result is what this test watches. Nothing is downloaded,
//! installed or started.
//!
//! Builds the real main window and `AppState`. Needs a display: like
//! `tests/tab_cursor.rs` it is skipped without one unless
//! `FERRISPAD_REQUIRE_UI_TESTS=1` (the gates and CI run it under `xvfb-run`,
//! on a private display).
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

#[allow(dead_code)] // the handlers of the messages this test never sends
#[path = "../src/dispatch.rs"]
mod dispatch;
mod support;

// `dispatch.rs` finds them at the root of its crate, as in `main.rs`.
use ferris_pad::{app, ui};

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use app::domain::messages::Message;
use app::domain::settings::{AppSettings, TreePanelPosition};
use app::services::session::{SessionRestore, load_session};
use app::services::shortcut_registry::ShortcutRegistry;
use app::services::updater::ReleaseInfo;
use app::services::window_geometry::ScreenRect;
use app::state::AppState;
use dispatch::{DispatchResult, handle_file, handle_update};
use fltk::prelude::*;
use fltk::{button::Button, group::Group, window::Window};
use support::ui_layout::{display_available, labels};
use ui::main_window::build_main_window;
use ui::menu::build_menu;

const ON_DISK: &str = "saved\n";
const EDITED: &str = "typed saved\n";

#[test]
fn the_restart_after_an_update_asks_as_a_quit_does() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary's other tests read only sources and
    // plain values, never the environment. Keeps AppState (themes, plugins, session, settings) away from the user's
    // real dirs.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if display_available() {
        run(root.path());
    }
}

fn app_state(tabs: bool) -> AppState {
    let settings = AppSettings {
        tabs_enabled: tabs,
        session_restore: SessionRestore::SavedFiles,
        ..AppSettings::default()
    };
    let (sender, _receiver) = fltk::app::channel::<Message>();
    let mut w = build_main_window(
        tabs,
        &sender,
        TreePanelPosition::default(),
        ScreenRect::new(0, 0, 800, 600),
    );
    let registry = ShortcutRegistry::from_settings(&settings.shortcut_overrides);
    build_menu(&mut w.menu, &sender, &settings, false, tabs, &registry);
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
        tabs,
        w.tab_bar,
        "default".to_string(),
    );
    state.bind_active_buffer();
    state.apply_settings(settings, false);
    w.wind.end();
    w.wind.show();
    for _ in 0..40 {
        fltk::app::wait_for(0.02).unwrap();
    }
    state
}

/// The button of `group` that reads `label`.
fn button(group: &Group, label: &str) -> Option<Button> {
    (0..group.children())
        .filter_map(|i| group.child(i))
        .find_map(|w| match w.as_group() {
            Some(sub) => button(&sub, label),
            None => Button::from_dyn_widget(&w).filter(|b| b.label() == label),
        })
}

/// Runs `act`, and presses `answer` in every dialog that opens over the main
/// window (or closes the dialog, if it has no such button). Returns what
/// `act` returned and every dialog's title and text.
fn answering<T>(answer: &'static str, act: impl FnOnce() -> T) -> (T, Vec<(String, String)>) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    let timer = fltk::app::add_timeout3(0.05, move |timer| {
        let dialog = fltk::app::windows()
            .unwrap_or_default()
            .into_iter()
            .find(|w| w.shown() && !w.label().ends_with("FerrisPad"));
        if let Some(mut dialog) = dialog {
            let shown = Window::from_dyn_widget(&dialog).expect("a window");
            let text = labels(&shown).into_iter().map(|(_, label)| label);
            let text = text.collect::<Vec<_>>().join(" | ").replace('\n', " ");
            log.borrow_mut().push((dialog.label(), text));
            match button(&dialog.as_group().expect("a group"), answer) {
                Some(mut button) => button.do_callback(),
                None => dialog.hide(),
            }
        }
        fltk::app::repeat_timeout3(0.05, timer);
    });
    let result = act();
    fltk::app::remove_timeout3(timer);
    (result, seen.take())
}

/// What the main loop does with the update window's message.
fn restart(state: &mut AppState, answer: &'static str) -> (bool, Vec<(String, String)>) {
    let (result, dialogs) = answering(answer, || handle_file(Message::RestartAfterUpdate, state));
    assert!(
        !matches!(result, DispatchResult::Quit),
        "a quit without the new version"
    );
    (matches!(result, DispatchResult::Restart), dialogs)
}

fn titles(dialogs: &[(String, String)]) -> Vec<&str> {
    dialogs.iter().map(|(title, _)| title.as_str()).collect()
}

fn run(root: &Path) {
    let mut wrong: Vec<String> = Vec::new();
    for tabs in [true, false] {
        // The buttons of the question an ordinary quit asks.
        let save = if tabs { "Save All" } else { "Save" };
        for (answer, restarts, on_disk) in [
            ("Cancel", false, ON_DISK),
            ("Quit Without Saving", true, ON_DISK),
            (save, true, EDITED),
        ] {
            let what = format!("tabs {tabs}, {answer}");
            let file = root.join("note.txt");
            std::fs::write(&file, ON_DISK).unwrap();
            let _ = std::fs::remove_dir_all(root.join("data"));
            let _ = std::fs::remove_dir_all(root.join("config"));

            let mut state = app_state(tabs);
            let path = file.to_str().unwrap().to_string();
            let actions = state.file.open_file(
                path.clone(),
                &mut state.tab_manager,
                &state.settings,
                (255, 255, 255),
                tabs,
            );
            state.dispatch_file_actions(actions);
            state.editor.buffer().unwrap().insert(0, "typed ");
            assert!(
                state.tab_manager.active_doc().unwrap().is_dirty(),
                "{what}: the edit"
            );

            let (starts, dialogs) = restart(&mut state, answer);
            let mut check = |name: &str, ok: bool| {
                if !ok {
                    wrong.push(format!("{what}: {name}; the dialogs: {dialogs:?}"));
                }
            };
            check(
                "asks about the unsaved changes first",
                titles(&dialogs).first() == Some(&"Unsaved Changes"),
            );
            check("starts the new version or not", starts == restarts);
            check(
                "the file on disk",
                std::fs::read_to_string(&file).unwrap() == on_disk,
            );
            let session = load_session(SessionRestore::SavedFiles, "default");
            let saved = session.is_some_and(|s| {
                s.documents
                    .iter()
                    .any(|d| d.file_path.as_deref() == Some(&path))
            });
            check("the session is saved before the start", saved == restarts);
            let settings =
                std::fs::read_to_string(AppSettings::get_config_path()).unwrap_or_default();
            check(
                "the window's place is saved before the start",
                settings.contains("\"window\"") == restarts,
            );

            if !restarts {
                check(
                    "says that the update runs at the next start",
                    dialogs.len() == 2 && dialogs[1].1.contains("next time you start"),
                );
                let doc = state.tab_manager.active_doc().unwrap();
                check(
                    "the document is as it was",
                    doc.is_dirty() && doc.buffer.text() == EDITED,
                );
                check("FerrisPad stays open", state.window.shown());
                // The banner of the same update says so too: this version is
                // still the old one, and would install it a second time.
                state.update.pending_update = Some(ReleaseInfo {
                    tag_name: "999.0.0".into(),
                    name: String::new(),
                    body: String::new(),
                    html_url: String::new(),
                    published_at: String::new(),
                    prerelease: false,
                    assets: Vec::new(),
                });
                let ((), dialogs) = answering("Close", || {
                    handle_update(Message::ShowBannerUpdate, &mut state)
                });
                if titles(&dialogs) != ["Update Installed"] {
                    wrong.push(format!("{what}: the banner afterwards: {dialogs:?}"));
                }
            }

            // An ordinary quit starts nothing, also after a Cancel.
            let (result, dialogs) = answering("Quit Without Saving", || {
                handle_file(Message::FileQuit, &mut state)
            });
            if !matches!(result, DispatchResult::Quit) {
                wrong.push(format!("{what}, then File > Quit: no Quit; {dialogs:?}"));
            }

            // Nothing unsaved: no question.
            if answer == save {
                let (starts, dialogs) = restart(&mut state, answer);
                if !starts || !dialogs.is_empty() {
                    wrong.push(format!("{what}, then nothing unsaved: {dialogs:?}"));
                }
            }
            state.window.hide();
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
