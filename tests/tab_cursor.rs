//! T0239: a tab keeps its cursor when another one is opened, or when the
//! tab beside it is closed, as it does on a switch between two tabs. So it
//! does when the session is switched and when FerrisPad quits. Every save of
//! the session keeps it, too (T0253). And `goto_line` puts it on the line asked
//! for, the last one too (T0272).
//!
//! Builds the real main window and `AppState` (as `main.rs` does) and opens
//! tabs through the functions the menu, the file tree, the command line,
//! plugins and MCP call. Needs a display: like `tests/zoom_wheel.rs` it is
//! skipped without one unless `FERRISPAD_REQUIRE_UI_TESTS=1` (the gates and
//! CI run it under `xvfb-run`, on a private display).
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use ferris_pad::app::controllers::file::FileAction;
use ferris_pad::app::domain::document::DocumentId;
use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::mcp::tools;
use ferris_pad::app::services::session::{SessionRestore, load_session};
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::build_menu;
use fltk::prelude::*;
use serde_json::json;
use support::ui_layout::display_available;

const THEME_BG: (u8, u8, u8) = (255, 255, 255);

#[test]
fn a_tab_keeps_its_cursor() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function. Keeps
    // AppState (themes, plugins, session, settings) away from the user's
    // real dirs.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    if display_available() {
        run(root.path());
    }
}

fn app_state() -> AppState {
    let settings = AppSettings {
        tabs_enabled: true,
        word_wrap_enabled: false, // a view that scrolls sideways too
        session_restore: SessionRestore::SavedFiles,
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
    state.bind_active_buffer();
    state.apply_settings(settings, false);
    w.wind.end();
    w.wind.show();
    for _ in 0..40 {
        fltk::app::wait_for(0.02).unwrap();
    }
    state
}

/// File > New File (Ctrl+T).
fn new_file(state: &mut AppState) {
    let actions = state.file.file_new(&mut state.tab_manager, true);
    state.dispatch_file_actions(actions);
}

/// What opening `path` returns: the dialog, the tree, a plugin.
fn open_actions(state: &mut AppState, path: &str) -> Vec<FileAction> {
    state.file.open_file(
        path.to_string(),
        &mut state.tab_manager,
        &state.settings,
        THEME_BG,
        true,
    )
}

fn active(state: &AppState) -> DocumentId {
    state.tab_manager.active_id().expect("an open tab")
}

/// The first line and the first pixel column shown.
fn view(state: &AppState) -> (i32, i32) {
    // FLTK scrolls to the cursor when it draws.
    for _ in 0..10 {
        fltk::app::wait_for(0.01).unwrap();
    }
    (state.editor.scroll_row(), state.editor.scroll_col())
}

fn run(root: &Path) {
    let file = |name: &str| {
        let path = root.join(name);
        std::fs::write(&path, format!("{name}\nsecond line\n")).unwrap();
        path.to_string_lossy().into_owned()
    };
    let mut state = app_state();
    // The first tab: 200 lines, the cursor far along a long one, so that
    // the view is scrolled down and to the right.
    let long = root.join("first.txt");
    let line = "0123456789".repeat(30);
    let above = "a line\n".repeat(149);
    let text = format!("{above}{line}\n{}", "a line\n".repeat(50));
    std::fs::write(&long, text).unwrap();
    let place = (above.len() + 250) as i32;
    let actions = open_actions(&mut state, &long.to_string_lossy());
    state.dispatch_file_actions(actions);
    let first = active(&state);

    type Open<'a> = Box<dyn Fn(&mut AppState) + 'a>;
    let ways: Vec<(&str, Open)> = vec![
        ("New File", Box::new(new_file)),
        (
            "a file (dialog, tree, plugin)",
            Box::new(|state| {
                let actions = open_actions(state, &file("one.txt"));
                state.dispatch_file_actions(actions);
            }),
        ),
        (
            // The dialog adds every chosen file before it shows the first.
            "two files at once (dialog)",
            Box::new(|state| {
                let mut actions = open_actions(state, &file("two.txt"));
                actions.extend(open_actions(state, &file("three.txt")));
                state.dispatch_file_actions(actions);
            }),
        ),
        (
            "Open Recent",
            Box::new(|state| state.open_recent(file("recent.txt"))),
        ),
        (
            "the command line, a file that does not exist yet",
            Box::new(|state| {
                let actions = state.file.open_cli_path(
                    root.join("missing.txt").to_string_lossy().into_owned(),
                    &mut state.tab_manager,
                    &state.settings,
                    THEME_BG,
                    true,
                );
                state.dispatch_file_actions(actions);
            }),
        ),
        (
            "MCP open_file",
            Box::new(|state| {
                let params = json!({"name": "open_file", "arguments": {"path": file("mcp.txt")}});
                let reply = tools::handle_call(&json!(1), &params, state);
                assert!(reply.contains("opened"), "{reply}");
            }),
        ),
    ];

    // The view a switch to another tab and back leaves: opening a tab
    // must leave the same one.
    new_file(&mut state);
    let other = active(&state);
    state.switch_to_document(first);
    state.editor.set_insert_position(place);
    state.editor.show_insert_position();
    println!("view before a switch (row, column): {:?}", view(&state));
    state.switch_to_document(other);
    view(&state);
    state.switch_to_document(first);
    let after_a_switch = view(&state);
    println!("cursor {place}, view after a switch (row, column): {after_a_switch:?}");
    assert!(after_a_switch.0 > 100 && after_a_switch.1 > 0);
    state.tab_manager.remove(other);

    // Every wrong cursor, not only the first one.
    let mut wrong = Vec::new();
    let mut check = |what: &str, got: i32, want: i32| {
        if got != want {
            wrong.push(format!("{what}: {got}, not {want}"));
        }
    };
    for (way, open) in &ways {
        state.switch_to_document(first);
        // The place stored last is another one, so that only this opening
        // can keep `place`.
        state
            .tab_manager
            .doc_by_id_mut(first)
            .unwrap()
            .cursor_position = 0;
        state.editor.set_insert_position(place);
        state.editor.show_insert_position();
        open(&mut state);
        assert_ne!(active(&state), first, "{way}: opened no tab");
        view(&state);
        check(
            &format!("{way}, the new tab"),
            state.editor.insert_position(),
            0,
        );
        state.switch_to_document(first);
        check(
            &format!("{way}, back in the first tab"),
            state.editor.insert_position(),
            place,
        );
        let (row, column) = view(&state);
        check(&format!("{way}, the view's row"), row, after_a_switch.0);
        check(
            &format!("{way}, the view's column"),
            column,
            after_a_switch.1,
        );
    }

    // Go to a line (T0272), as a diagnostic, a plugin's `goto_line` and MCP do.
    new_file(&mut state);
    let lines = active(&state);
    const BIG: u64 = u32::MAX as u64;
    for (text, number, want) in [
        ("a\nb\nc", 0, 0),
        ("a\nb\nc", 1, 0),
        ("a\nb\nc", 2, 2),
        ("a\nb\nc", 3, 4),
        ("a\nb\nc", 4, 4),
        ("a\nb\nc", BIG, 4),
        ("a\nb\nc", BIG + 2, 4),
        ("a\nb\nc\n", 0, 0),
        ("a\nb\nc\n", 1, 0),
        ("a\nb\nc\n", 2, 2),
        ("a\nb\nc\n", 3, 4),
        // The empty line after the last newline, which has a number too.
        ("a\nb\nc\n", 4, 6),
        ("a\nb\nc\n", 5, 6),
        ("", 1, 0),
        ("", 2, 0),
        ("città", 1, 0),
        ("città", 2, 0),
    ] {
        state.active_buffer().set_text(text);
        let mut go = |way: &str, goto: &dyn Fn(&mut AppState)| {
            state.editor.set_insert_position(1);
            goto(&mut state);
            let got = state.editor.insert_position();
            check(&format!("{way}, line {number} of {text:?}"), got, want);
        };
        if let Ok(number) = u32::try_from(number) {
            go("goto_line", &|state| state.goto_line(number));
        }
        go("MCP goto_line", &|state| {
            let params = json!({"name": "goto_line", "arguments": {"line": number}});
            tools::handle_call(&json!(1), &params, state);
        });
    }
    state.tab_manager.doc_by_id_mut(lines).unwrap().mark_clean();
    state.switch_to_document(first);
    state.close_tab(lines);

    // Closing the active tab shows its neighbour, at the neighbour's place.
    new_file(&mut state);
    let closing = active(&state);
    state.active_buffer().set_text("a text to close");
    state
        .tab_manager
        .doc_by_id_mut(closing)
        .unwrap()
        .mark_clean();
    state.switch_to_document(first);
    state.editor.set_insert_position(place);
    let last = state.tab_manager.count();
    state.tab_manager.move_tab(0, last);
    state.switch_to_document(closing);
    state.editor.set_insert_position(3);
    state.close_tab(closing);
    assert_eq!(active(&state), first, "the neighbour is active");
    check(
        "closing the tab beside it",
        state.editor.insert_position(),
        place,
    );

    // The cursor is at `place`, and the one stored last is another.
    let move_cursor = |state: &mut AppState| {
        let doc = state.tab_manager.active_doc_mut().unwrap();
        assert_eq!(doc.file_path.as_deref(), long.to_str(), "the first tab");
        doc.cursor_position = 0;
        state.editor.set_insert_position(place);
    };

    // Another session and back.
    move_cursor(&mut state);
    state.switch_session("other");
    assert_eq!(state.tab_manager.count(), 1, "the other session is empty");
    state.switch_session("default");
    check(
        "another session and back",
        state.editor.insert_position(),
        place,
    );

    let saved_cursor = |session: &str| {
        load_session(SessionRestore::SavedFiles, session)
            .expect("a saved session")
            .documents
            .iter()
            .find(|d| d.file_path.as_deref() == long.to_str())
            .expect("the first tab is saved")
            .cursor_position
    };

    // The save every 30 seconds (T0253): only after a change, and a cursor
    // that moved is not one.
    let auto_save = |state: &mut AppState| {
        state.session.last_auto_save = Instant::now()
            .checked_sub(Duration::from_secs(31))
            .expect("the machine is up for 31 s");
        state.session.auto_save_if_needed(
            &mut state.tab_manager,
            &state.editor,
            &state.settings,
            state.file.last_open_directory.as_deref(),
        );
    };
    state.session.mark_dirty();
    auto_save(&mut state);
    let session_file = root.join("data/ferrispad/session/default/session.json");
    std::fs::remove_file(&session_file).expect("the session was saved");
    move_cursor(&mut state);
    auto_save(&mut state);
    assert!(!session_file.exists(), "a cursor move alone saves nothing");
    state.session.mark_dirty();
    auto_save(&mut state);
    check("the 30 second save", saved_cursor("default"), place);

    // Quit saves the place for the next start.
    move_cursor(&mut state);
    assert!(
        !state.tab_manager.documents().iter().any(|d| d.is_dirty()),
        "Quit would ask"
    );
    assert!(state.file_quit());
    check("Quit, the saved cursor", saved_cursor("default"), place);

    // Save As, as `dispatch.rs` does it (T0253).
    move_cursor(&mut state);
    state.session.set_session_name("copy".to_string());
    state.session.force_save(
        &mut state.tab_manager,
        &state.editor,
        &state.settings,
        state.file.last_open_directory.as_deref(),
    );
    check("Save As", saved_cursor("copy"), place);

    // The save after an unclean quit, as `main.rs` does it: the windows are
    // hidden, the editor is still there (T0253).
    move_cursor(&mut state);
    fltk::app::quit();
    fltk::app::wait_for(0.01).unwrap();
    state
        .session
        .save_now(
            &mut state.tab_manager,
            &state.editor,
            SessionRestore::SavedFiles,
            state.file.last_open_directory.as_deref(),
        )
        .unwrap();
    check("the unclean quit", saved_cursor("copy"), place);

    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
