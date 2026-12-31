//! T0258: a tab follows its file when a plugin (the file explorer) renames
//! or moves it, or a folder above it: no Save brings the old name back.
//!
//! Builds the real main window and `AppState`, as `tests/tab_cursor.rs`
//! does, with a small plugin that renames as the file explorer does. Needs
//! a display: skipped without one unless `FERRISPAD_REQUIRE_UI_TESTS=1`
//! (the gates and CI).
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use ferris_pad::app::domain::document::{Document, DocumentId, FileText, PartialFileInfo};
use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::infrastructure::buffer::buffer_text_no_leak;
use ferris_pad::app::plugins::{PluginHook, WidgetActionData};
use ferris_pad::app::services::disk_state::DiskState;
use ferris_pad::app::services::file_size::{PartKind, read_part};
use ferris_pad::app::services::session::{SessionRestore, session_dir};
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::build_menu;
use fltk::prelude::*;
use support::pixels::Pixels;
use support::ui_layout::display_available;

/// `rename` as the file explorer calls it; `fail` renames, then raises an
/// error; `backup.txt` and `fresh.txt` are kept under another name when they
/// are saved, `src/folder.txt` gets its folder renamed first; the end of
/// FerrisPad renames `quit.txt`.
const PLUGIN: &str = r#"
local M = { name = "mover", version = "0.1.0", description = "test" }
function M.on_widget_action(api, _, action, _, data)
  local old, new = data.input_text:match("^(.*)|(.*)$")
  local ok, err = api:rename(old, new)
  if action == "fail" then error("after the rename") end
  return { status_message = { level = "info", text = ok and "ok" or err } }
end
function M.on_document_save(api, path)
  if path:match("backup%.txt$") then
    api:rename(path, path .. ".bak")
  elseif path:match("fresh%.txt$") then
    local old = api:read_file(path)
    api:rename(path, (path:gsub("txt$", "bak")))
    api:write_file(path, old)
  elseif path:match("folder%.txt$") then
    api:rename("src", "lib")
    api:rename("lib/folder.txt", "lib/folder.bak")
  end
end
function M.shutdown(api) api:rename("quit.txt", "ended.txt") end
return M
"#;

#[test]
fn an_open_tab_follows_a_rename() {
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
    let plugin = root.path().join("config/ferrispad/plugins/mover");
    fs::create_dir_all(&plugin).unwrap();
    fs::write(plugin.join("init.lua"), PLUGIN).unwrap();
    fs::write(
        plugin.join("plugin.toml"),
        "name = \"mover\"\nversion = \"0.1.0\"\ndescription = \"test\"\n\n[permissions]\n",
    )
    .unwrap();

    let mut app = app(root.path());
    let checks: [(&str, Check); 19] = [
        ("a file", a_file),
        ("the folder above", the_folder_above),
        ("a move to another folder", a_move),
        ("a part", a_part),
        ("a path through a link", through_a_link),
        ("the language", the_language),
        ("a refused rename", a_refused_rename),
        ("a rename and an error", a_rename_and_an_error),
        ("a backup in the save hook", a_backup_in_the_save_hook),
        ("a new file in the save hook", a_new_file_in_the_save_hook),
        ("a folder in the save hook", a_folder_in_the_save_hook),
        ("Save All", save_all),
        ("the lists", the_lists),
        ("what is on screen", what_is_on_screen),
        ("the same extension", the_same_extension),
        ("the session", the_session),
        ("changed after the rename", changed_after_the_rename),
        ("a relative path", a_relative_path),
        ("the end", the_end),
    ];
    let mut failed = Vec::new();
    for (name, check) in checks {
        app.reset();
        let run = std::panic::AssertUnwindSafe(|| check(&mut app));
        if std::panic::catch_unwind(run).is_err() {
            failed.push(name);
        }
    }
    assert!(failed.is_empty(), "failed: {failed:?}");
}

type Check = fn(&mut App);

struct App {
    state: AppState,
    /// The project folder, made anew for each check.
    dir: PathBuf,
}

fn app(root: &Path) -> App {
    let settings = AppSettings {
        tabs_enabled: true,
        plugins_enabled: true,
        session_restore: SessionRestore::Full,
        ..AppSettings::default()
    };
    let (sender, _) = fltk::app::channel::<Message>();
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
    for _ in 0..20 {
        fltk::app::wait_for(0.02).unwrap(); // until the window is drawn
    }
    App {
        state,
        dir: root.join("project"),
    }
}

impl App {
    fn reset(&mut self) {
        self.state.tab_manager.clear();
        let _ = fs::remove_dir_all(&self.dir);
        fs::create_dir_all(self.dir.join(".git")).unwrap();
        fs::create_dir_all(self.dir.join("src")).unwrap();
        std::env::set_current_dir(&self.dir).unwrap();
    }

    fn at(&self, name: &str) -> String {
        self.dir.join(name).to_string_lossy().into_owned()
    }

    /// A file of the project with `text`, opened as Open Recent does.
    fn open(&mut self, name: &str, text: &str) -> DocumentId {
        fs::write(self.dir.join(name), text).unwrap();
        self.state.open_recent(self.at(name));
        self.state.tab_manager.active_id().unwrap()
    }

    /// Types `text` at the start of the tab shown.
    fn type_text(&mut self, text: &str) {
        self.state.editor.set_insert_position(0);
        self.state.editor.insert(text);
    }

    /// Renames with the plugin, as the main loop runs a tree's action.
    fn call(&mut self, action: &str, old: &str, new: &str) -> String {
        let hook = PluginHook::OnWidgetAction {
            widget_type: "tree_view".to_string(),
            action: action.to_string(),
            session_id: 1,
            data: WidgetActionData {
                input_text: Some(format!("{}|{}", self.at(old), self.at(new))),
                ..Default::default()
            },
            path: Some(self.at("any.txt")),
        };
        let result = self.state.plugins.call_hook_on_plugin("mover", hook);
        self.end_of_message();
        let message = result.and_then(|r| r.status_message).expect("a message");
        message.text
    }

    fn rename(&mut self, old: &str, new: &str) {
        assert_eq!(self.call("rename", old, new), "ok", "{old} to {new}");
    }

    /// What the main loop does after each message.
    fn end_of_message(&mut self) {
        self.state.follow_moves();
    }

    fn doc(&self, id: DocumentId) -> &Document {
        self.state.tab_manager.doc_by_id(id).unwrap()
    }

    fn path(&self, id: DocumentId) -> String {
        self.doc(id).file_path.clone().unwrap()
    }

    /// File > Save, which asks nothing here (T0236) and shows no error.
    fn save(&mut self) {
        assert_eq!(self.save_cancelled(), None, "a popup");
    }

    /// File > Save. A popup is closed, so that it cannot stop the test: its
    /// title.
    fn save_cancelled(&mut self) -> Option<String> {
        let popup = Rc::new(RefCell::new(None));
        let seen = popup.clone();
        let watch = fltk::app::add_timeout3(0.1, move |timeout| {
            if let Some(mut window) = fltk::app::modal() {
                *seen.borrow_mut() = Some(window.label());
                window.hide();
            }
            fltk::app::repeat_timeout3(0.1, timeout);
        });
        self.state.file_save();
        fltk::app::remove_timeout3(watch);
        self.end_of_message();
        popup.take()
    }

    /// The session file, when the automatic save is due.
    fn saved_session(&mut self) -> String {
        let state = &mut self.state;
        state.session.last_auto_save -= Duration::from_secs(60);
        state.session.auto_save_if_needed(
            &mut state.tab_manager,
            &state.editor,
            &state.settings,
            state.file.last_open_directory.as_deref(),
        );
        fs::read_to_string(session_dir("default").join("session.json")).unwrap()
    }

    fn pixels(&mut self) -> Pixels {
        Pixels::of_window(&mut self.state.window)
    }

    /// The files of the project and their text.
    fn files(&self) -> Vec<(String, String)> {
        let mut found = Vec::new();
        let mut folders = vec![self.dir.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap().map(Result::unwrap) {
                let (path, kind) = (entry.path(), entry.file_type().unwrap());
                if kind.is_dir() {
                    folders.push(path);
                } else if kind.is_file() {
                    let name = path.strip_prefix(&self.dir).unwrap().to_string_lossy();
                    found.push((name.into_owned(), fs::read_to_string(&path).unwrap()));
                }
            }
        }
        found.sort();
        found
    }

    fn check_files(&self, expected: &[(&str, &str)]) {
        let files = self.files();
        let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (&**n, &**t)).collect();
        assert_eq!(files, expected);
    }
}

fn a_file(app: &mut App) {
    let id = app.open("a.txt", "one\n");
    app.type_text("x");
    app.state.editor.set_insert_position(3);
    app.rename("a.txt", "b.txt");

    assert!(app.doc(id).is_dirty(), "the edit is still unsaved");
    assert_eq!(app.state.editor.insert_position(), 3, "the cursor");
    app.save();
    app.check_files(&[("b.txt", "xone\n")]);
    assert_eq!(app.path(id), app.at("b.txt"));
    assert_eq!(app.doc(id).display_name, "b.txt");
    assert!(!app.doc(id).is_dirty());
    let title = app.state.window.label();
    assert!(title.contains("b.txt"), "the window title: {title}");

    app.state.editor.undo();
    assert_eq!(buffer_text_no_leak(&app.doc(id).buffer), "one\n", "Undo");
}

fn the_folder_above(app: &mut App) {
    let other = app.open("src/other.txt", "other\n");
    let id = app.open("src/a.txt", "one\n");
    // Its name only starts with the folder's.
    let beside = app.open("src.txt", "beside\n");
    app.state.switch_to_document(id);
    app.type_text("x");
    app.rename("src", "lib");
    app.save();
    app.check_files(&[
        ("lib/a.txt", "xone\n"),
        ("lib/other.txt", "other\n"),
        ("src.txt", "beside\n"),
    ]);
    assert_eq!(app.path(id), app.at("lib/a.txt"));
    assert_eq!(app.path(other), app.at("lib/other.txt"), "a tab not shown");
    assert_eq!(app.path(beside), app.at("src.txt"));
}

fn a_move(app: &mut App) {
    let id = app.open("a.txt", "one\n");
    app.type_text("x");
    app.rename("a.txt", "src/a.txt");
    // Again before any save.
    app.rename("src", "lib");
    app.save();
    app.check_files(&[("lib/a.txt", "xone\n")]);
    assert_eq!(app.path(id), app.at("lib/a.txt"));
}

fn a_part(app: &mut App) {
    let path = app.dir.join("app.log");
    fs::write(&path, "one\ntwo\nthree\n").unwrap();
    let id = app.open("app.log", "one\ntwo\nthree\n");
    let kind = PartKind::Tail { lines: 1 };
    let (text, part) = read_part(&path, kind, u64::MAX).unwrap();
    let doc = app.state.tab_manager.doc_by_id_mut(id).unwrap();
    doc.load_text(&FileText::from_range(text, false));
    doc.set_part(part);
    doc.set_disk(DiskState::stat(&path));
    app.type_text("x");
    app.rename("app.log", "old.log");
    app.save();
    app.check_files(&[("old.log", "one\ntwo\nxthree\n")]);
    let doc = app.doc(id);
    assert!(matches!(doc.partial_info, PartialFileInfo::Part(_)));
    assert_eq!(doc.display_name, "old.log (tail)");
}

fn through_a_link(app: &mut App) {
    fs::write(app.dir.join("src/a.txt"), "one\n").unwrap();
    std::os::unix::fs::symlink("src", app.dir.join("link")).unwrap();
    app.state.open_recent(app.at("link/a.txt"));
    let id = app.state.tab_manager.active_id().unwrap();
    app.type_text("x");
    app.rename("src/a.txt", "src/b.txt");
    app.save();
    app.check_files(&[("src/b.txt", "xone\n")]);
    assert_eq!(app.path(id), app.at("link/b.txt"), "the user's own way");
}

fn the_language(app: &mut App) {
    let id = app.open("a.rs", "fn main() {}\n");
    assert_eq!(app.doc(id).syntax_name.as_deref(), Some("Rust"));
    app.rename("a.rs", "a.py");
    assert_eq!(app.doc(id).syntax_name.as_deref(), Some("Python"));
}

fn a_refused_rename(app: &mut App) {
    let id = app.open("a.txt", "one\n");
    fs::write(app.dir.join("b.txt"), "two\n").unwrap();
    app.type_text("x");
    let answer = app.call("rename", "a.txt", "b.txt");
    assert_eq!(answer, "'b.txt' already exists");
    app.save();
    app.check_files(&[("a.txt", "xone\n"), ("b.txt", "two\n")]);
    assert_eq!(app.path(id), app.at("a.txt"));
}

fn a_rename_and_an_error(app: &mut App) {
    app.open("a.txt", "one\n");
    app.type_text("x");
    app.call("fail", "a.txt", "b.txt");
    app.save();
    app.check_files(&[("b.txt", "xone\n")]);
}

/// The file being saved is the one that keeps its name: what the hook set
/// aside is a backup.
fn a_backup_in_the_save_hook(app: &mut App) {
    let id = app.open("backup.txt", "one\n");
    app.type_text("x");
    app.save();
    app.check_files(&[("backup.txt", "xone\n"), ("backup.txt.bak", "one\n")]);
    assert_eq!(app.path(id), app.at("backup.txt"));
}

fn a_new_file_in_the_save_hook(app: &mut App) {
    let id = app.open("fresh.txt", "one\n");
    app.type_text("x");
    app.save();
    app.check_files(&[("fresh.bak", "one\n"), ("fresh.txt", "xone\n")]);
    assert_eq!(app.path(id), app.at("fresh.txt"));
}

fn a_folder_in_the_save_hook(app: &mut App) {
    let other = app.open("src/other.txt", "other\n");
    let id = app.open("src/folder.txt", "one\n");
    app.type_text("x");
    app.save();
    app.check_files(&[
        ("lib/folder.bak", "one\n"),
        ("lib/folder.txt", "xone\n"),
        ("lib/other.txt", "other\n"),
    ]);
    assert_eq!(app.path(id), app.at("lib/folder.txt"));
    assert_eq!(app.path(other), app.at("lib/other.txt"));
}

/// Save All at the end saves the tabs one after the other, in one message.
fn save_all(app: &mut App) {
    let other = app.open("src/other.txt", "other\n");
    app.type_text("x");
    let first = app.open("src/folder.txt", "one\n");
    app.type_text("x");
    app.state.file_save();
    app.state.switch_to_document(other);
    app.save();
    app.check_files(&[
        ("lib/folder.bak", "one\n"),
        ("lib/folder.txt", "xone\n"),
        ("lib/other.txt", "xother\n"),
    ]);
    assert_eq!(app.path(first), app.at("lib/folder.txt"));
    assert_eq!(app.path(other), app.at("lib/other.txt"));
}

fn the_lists(app: &mut App) {
    app.state.recent_files.clear();
    app.open("src/a.txt", "one\n");
    app.open("other.txt", "two\n");
    // Of a file that is gone: the rename takes its name.
    app.state.recent_files.push(app.at("lib/a.txt"));
    app.state.file.last_open_directory = Some(app.at("src"));
    let review = (app.at("src/a.txt"), None);
    app.state.pending_diff_reviews.insert(7, review);
    app.rename("src", "lib");
    let recent = [app.at("other.txt"), app.at("lib/a.txt")];
    assert_eq!(app.state.recent_files, recent, "the recent files, in order");
    assert_eq!(app.state.pending_diff_reviews[&7].0, app.at("lib/a.txt"));
    let folder = app.state.file.last_open_directory.take();
    assert_eq!(folder, Some(app.at("lib")), "the Open dialog's folder");
}

/// Right after the rename, before any Save.
fn what_is_on_screen(app: &mut App) {
    const PREVIEW: &str = "View/Preview in Browser";
    let preview = |app: &App| app.state.menu.find_item(PREVIEW).unwrap().active();
    let shown = app.open("a.txt", "fn main() { let a = 1; }\n");
    assert!(!preview(app));
    app.rename("a.txt", "a.md");
    assert!(preview(app), "the menus of a Markdown file");
    app.rename("a.md", "a.rs");
    let title = app.state.window.label();
    assert!(title.starts_with("a.rs"), "the window title: {title}");

    // Drawn anew, nothing changes: the tab bar and the colours are right.
    let after = app.pixels();
    app.state.rebuild_tab_bar();
    app.state.bind_active_buffer();
    assert!(after == app.pixels(), "the window is not up to date");

    // A tab that is not shown leaves the editor alone.
    app.open("b.txt", "two\n");
    app.state.switch_to_document(shown);
    app.rename("b.txt", "b.rs");
    let styles = app.state.editor.style_buffer().unwrap();
    assert!(
        styles == app.doc(shown).style_buffer,
        "another tab's colours"
    );
}

fn the_same_extension(app: &mut App) {
    let id = app.open("a.txt", "one\n");
    let doc = app.state.tab_manager.doc_by_id_mut(id).unwrap();
    doc.syntax_name = Some("kept".to_string());
    app.rename("a.txt", "b.txt");
    assert_eq!(app.doc(id).syntax_name.as_deref(), Some("kept"));
}

fn the_session(app: &mut App) {
    app.open("before.txt", "one\n");
    assert!(app.saved_session().contains(&app.at("before.txt")));
    app.rename("before.txt", "after.txt");
    let session = app.saved_session();
    assert!(session.contains(&app.at("after.txt")), "{session}");
    assert!(!session.contains(&app.at("before.txt")), "{session}");
}

fn changed_after_the_rename(app: &mut App) {
    let id = app.open("a.txt", "one\n");
    app.type_text("x");
    app.rename("a.txt", "b.txt");
    fs::write(app.dir.join("b.txt"), "theirs\n").unwrap();
    assert!(app.save_cancelled().is_some(), "Save asked nothing");
    app.check_files(&[("b.txt", "theirs\n")]);
    assert!(app.doc(id).is_dirty());
}

/// As from `FerrisPad a.txt` in a terminal.
fn a_relative_path(app: &mut App) {
    fs::write("a.txt", "one\n").unwrap();
    app.state.open_recent("a.txt".to_string());
    let id = app.state.tab_manager.active_id().unwrap();
    app.type_text("x");
    app.rename("a.txt", "b.txt");
    assert_eq!(app.path(id), "b.txt");
    app.rename("b.txt", "src/b.txt");
    assert_eq!(app.path(id), "src/b.txt");
    app.save();
    app.check_files(&[("src/b.txt", "xone\n")]);
}

/// A plugin renames when FerrisPad ends: the session has the new name.
fn the_end(app: &mut App) {
    app.open("quit.txt", "one\n");
    assert!(app.state.file_quit());
    app.check_files(&[("ended.txt", "one\n")]);
    let session = fs::read_to_string(session_dir("default").join("session.json")).unwrap();
    assert!(session.contains(&app.at("ended.txt")), "{session}");
}
