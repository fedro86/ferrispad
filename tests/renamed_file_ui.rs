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

use ferris_pad::app::domain::document::{Document, DocumentId, FileText, PartialFileInfo};
use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::infrastructure::buffer::buffer_text_no_leak;
use ferris_pad::app::plugins::{PluginHook, WidgetActionData};
use ferris_pad::app::services::disk_state::DiskState;
use ferris_pad::app::services::file_size::{PartKind, read_part};
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::build_menu;
use fltk::prelude::*;
use support::ui_layout::display_available;

/// `rename` as the file explorer calls it; `fail` renames, then raises an
/// error; saving `on-save.txt` renames it in the save hook.
const PLUGIN: &str = r#"
local M = { name = "mover", version = "0.1.0", description = "test" }
function M.on_widget_action(api, _, action, _, data)
  local old, new = data.input_text:match("^(.*)|(.*)$")
  local ok, err = api:rename(old, new)
  if action == "fail" then error("after the rename") end
  return { status_message = { level = "info", text = ok and "ok" or err } }
end
function M.on_document_save(api, path)
  if path:match("on%-save%.txt$") then
    api:rename(path, (path:gsub("on%-save", "saved")))
  end
end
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
    let checks: [(&str, Check); 10] = [
        ("a file", a_file),
        ("the folder above", the_folder_above),
        ("a move to another folder", a_move),
        ("a part", a_part),
        ("a path through a link", through_a_link),
        ("the language", the_language),
        ("a refused rename", a_refused_rename),
        ("a rename and an error", a_rename_and_an_error),
        ("a rename in the save hook", in_the_save_hook),
        ("the lists", the_lists),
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

    /// File > Save, which asks nothing here (T0236) and shows no error: a
    /// popup is closed, so that it cannot stop the test, and fails it.
    fn save(&mut self) {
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
        assert_eq!(popup.take(), None, "a popup");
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

fn in_the_save_hook(app: &mut App) {
    let id = app.open("on-save.txt", "one\n");
    app.type_text("x");
    app.save();
    app.check_files(&[("saved.txt", "xone\n")]);
    assert_eq!(app.path(id), app.at("saved.txt"));
}

fn the_lists(app: &mut App) {
    app.state.recent_files.clear();
    app.open("src/a.txt", "one\n");
    app.open("other.txt", "two\n");
    let review = (app.at("src/a.txt"), None);
    app.state.pending_diff_reviews.insert(7, review);
    app.rename("src", "lib");
    let recent = [app.at("other.txt"), app.at("lib/a.txt")];
    assert_eq!(app.state.recent_files, recent, "the recent files, in order");
    assert_eq!(app.state.pending_diff_reviews[&7].0, app.at("lib/a.txt"));
}
