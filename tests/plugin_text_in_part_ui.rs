//! T0262: a plugin's text for a tab that holds only a part of a file (its
//! end, or some lines). The Git Diff plugin as it is published sends the
//! whole file at HEAD for "Revert to HEAD": the tab gets its own part of it,
//! or stays as it is, so a Save never writes the whole file into the part.
//! T0267: nor does a Save write what a plugin's save hook makes of a part.
//! T0271: the save hooks of several plugins all count, and one that fails is
//! shown.
//!
//! Builds the real main window and `AppState` with that plugin and a real
//! git repository, as `tests/mcp_show_diff_ui.rs` does. Needs a display:
//! skipped without one unless `FERRISPAD_REQUIRE_UI_TESTS=1` (the gates and
//! CI).
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use ferris_pad::app::domain::document::FileText;
use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::infrastructure::buffer::buffer_text_no_leak;
use ferris_pad::app::plugins::SplitViewRequest;
use ferris_pad::app::services::disk_state::DiskState;
use ferris_pad::app::services::file_size::{PartKind, read_part};
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::{build_menu, menu_bar_min_width};
use ferris_pad::ui::split_panel::SplitPanel;
use ferris_pad::ui::toast::{Toast, ToastLevel};
use fltk::app::Receiver;
use fltk::prelude::*;
use support::ui_layout::display_available;

#[test]
fn a_plugins_whole_file_never_lands_in_a_part() {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary has a single test function. Keeps
    // AppState away from the user's real dirs, and git away from the
    // repository whose commit hook may be running this test.
    unsafe {
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GIT_") {
                std::env::remove_var(name);
            }
        }
        std::env::set_var("GIT_CONFIG_GLOBAL", "/dev/null");
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    }
    let plugin = root.path().join("config/ferrispad/plugins/git-diff");
    std::fs::create_dir_all(&plugin).unwrap();
    let published =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/official_plugins/git-diff");
    for name in ["init.lua", "plugin.toml"] {
        std::fs::copy(published.join(name), plugin.join(name)).unwrap();
    }
    // Twice, under two names: several plugins can have the same hook.
    for name in ["demo", "demo-two"] {
        let demo = root.path().join("config/ferrispad/plugins").join(name);
        std::fs::create_dir_all(&demo).unwrap();
        let source = DEMO.replace("\"demo\"", &format!("\"{name}\""));
        std::fs::write(demo.join("init.lua"), source).unwrap();
    }
    // Plugins are called in the order of their folders: between the two.
    let broken = root
        .path()
        .join("config/ferrispad/plugins/demo-broken/init.lua");
    std::fs::create_dir_all(broken.parent().unwrap()).unwrap();
    std::fs::write(broken, BROKEN).unwrap();
    if display_available() {
        run(root.path());
    }
}

struct App {
    state: AppState,
    panel: SplitPanel,
    messages: Receiver<Message>,
    file: PathBuf,
    /// The diagnostics panel's rows, as last sent: who, and what.
    rows: Vec<(String, String)>,
}

fn app(root: &Path) -> App {
    let settings = AppSettings {
        tabs_enabled: true,
        plugins_enabled: true,
        ..AppSettings::default()
    };
    let (sender, messages) = fltk::app::channel::<Message>();
    let mut w = build_main_window(
        true,
        &sender,
        TreePanelPosition::default(),
        ScreenRect::new(0, 0, 800, 600),
    );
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
    let registry = ShortcutRegistry::from_settings(&settings.shortcut_overrides);
    build_menu(&mut w.menu, &sender, &settings, false, true, &registry);
    for plugin in state.plugins.plugins_mut() {
        plugin.approved_commands = plugin.permissions.execute.clone();
    }
    w.wind.end();
    w.wind.show();
    App {
        state,
        panel: w.split_panel,
        messages,
        file: root.join("repo/app.log"),
        rows: Vec::new(),
    }
}

const TAIL: Option<PartKind> = Some(PartKind::Tail { lines: 10 });
const MIDDLE: Option<PartKind> = Some(PartKind::Lines {
    first: 41,
    last: 50,
});

fn git(dir: &Path, args: &[&str]) {
    let who = ["-c", "user.name=T", "-c", "user.email=t@example.com"];
    let done = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(who)
        .args(args)
        .output()
        .unwrap();
    assert!(done.status.success(), "git {args:?}: {done:?}");
}

impl App {
    /// Commits `head` as the file, writes `disk` over it, and opens `kind`'s
    /// part of it, or all of it, in the one tab.
    fn open(&mut self, head: &str, disk: &str, kind: Option<PartKind>) {
        let dir = self.file.parent().unwrap();
        std::fs::write(&self.file, head).unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "--allow-empty", "-m", "head"]);
        std::fs::write(&self.file, disk).unwrap();
        self.state.tab_manager.clear();
        let (text, part) = match kind {
            Some(kind) => {
                let (text, part) = read_part(&self.file, kind, u64::MAX).unwrap();
                (FileText::from_range(text, part.start == 0), Some(part))
            }
            None => (FileText::from_file(disk.to_string()), None),
        };
        let path = self.file.to_string_lossy().into_owned();
        let id = self.state.tab_manager.add_from_file(path, &text);
        self.state.switch_to_document(id);
        let doc = self.state.tab_manager.doc_by_id_mut(id).unwrap();
        doc.set_disk(DiskState::stat(&self.file));
        if let Some(part) = part {
            doc.set_part(part);
        }
    }

    fn tab(&self) -> String {
        buffer_text_no_leak(&self.state.tab_manager.active_doc().unwrap().buffer)
    }

    fn set_tab(&mut self, text: &str) {
        let mut buffer = self.state.tab_manager.active_doc().unwrap().buffer.clone();
        buffer.set_text(text);
    }

    /// The Toasts shown, and the split views asked for, since the last call.
    fn sent(&mut self) -> (Vec<String>, Vec<(u32, SplitViewRequest)>) {
        let (mut toasts, mut views) = (Vec::new(), Vec::new());
        while let Some(message) = self.messages.recv() {
            match message {
                Message::ToastShow(_, text) => toasts.push(text),
                Message::DiagnosticsUpdate => {
                    let all = self.state.get_active_diagnostics().unwrap_or_default();
                    self.rows = all.into_iter().map(|d| (d.source, d.message)).collect();
                }
                Message::SplitViewShow {
                    session_id,
                    request,
                    ..
                } => views.push((session_id, request)),
                _ => {}
            }
        }
        (toasts, views)
    }

    /// Plugins > Git Diff > Show Git Diff, then Revert to HEAD: the toasts.
    fn revert(&mut self) -> Vec<String> {
        self.sent();
        self.state.widget.handle_plugin_menu_action(
            "git-diff",
            "show_diff",
            &mut self.state.plugins,
            &mut self.state.tab_manager,
            &mut self.state.view,
        );
        let (toasts, views) = self.sent();
        let [(session, request)] = &views[..] else {
            panic!("no diff: {toasts:?}");
        };
        assert_eq!(request.actions[0].label, "Revert to HEAD");
        self.state.widget.handle_split_view_accept(
            *session,
            &mut self.panel,
            &mut self.state.plugins,
            &self.state.tab_manager,
            &mut self.state.editor,
        );
        self.sent().0
    }

    /// A menu action of the `demo` plugin below: the toasts.
    fn demo(&mut self, action: &str) -> Vec<String> {
        self.sent();
        self.state.widget.handle_plugin_menu_action(
            "demo",
            action,
            &mut self.state.plugins,
            &mut self.state.tab_manager,
            &mut self.state.view,
        );
        self.sent().0
    }

    /// The width the toast needs for `message`.
    fn toast_width(&self, message: &str) -> i32 {
        let mut toast = Toast::new(self.state.sender);
        toast.show(ToastLevel::Warning, message);
        let frame = toast.widget();
        fltk::draw::set_font(frame.label_font(), frame.label_size());
        fltk::draw::measure(&frame.label(), false).0
    }

    /// File > Save, and the file on disk after it.
    fn save(&mut self) -> String {
        self.state.file_save();
        std::fs::read_to_string(&self.file).unwrap()
    }
}

/// Lines `from..=to`, one per line, each `line NNN`.
fn lines(from: usize, to: usize) -> String {
    (from..=to).map(|n| format!("line {n:03}\n")).collect()
}

fn run(root: &Path) {
    let mut app = app(root);
    let repo = app.file.parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    let hundred = lines(1, 100);

    // The ticket's test: a line of the open end changed, Revert, Save.
    app.open(&hundred, &hundred, TAIL);
    app.set_tab(&lines(91, 100).replace("line 095", "mine"));
    let toasts = app.revert();
    let saved = app.save();
    assert_eq!(
        saved.lines().count(),
        100,
        "the file has line 001 {} times after Revert to HEAD and Save",
        saved.matches("line 001\n").count()
    );
    assert_eq!(saved, hundred);
    assert_eq!(app.tab(), lines(91, 100));
    assert_eq!(toasts, [""; 0]);

    // One Undo takes the revert back.
    app.set_tab(&lines(91, 100).replace("line 095", "mine"));
    app.revert();
    let mut buffer = app.state.tab_manager.active_doc().unwrap().buffer.clone();
    buffer.undo().unwrap();
    assert_eq!(app.tab(), lines(91, 100).replace("line 095", "mine"));

    // Lines from the middle, with one more line on disk than at HEAD.
    let more = hundred.replace("line 045\n", "line 045\nadded\n");
    app.open(&hundred, &more, MIDDLE);
    assert_eq!(app.revert(), [""; 0]);
    assert_eq!(app.save(), hundred);
    // The part is what it saved: again, with nothing wrong.
    app.set_tab("mine\n");
    assert_eq!(app.revert(), [""; 0]);
    assert_eq!(app.save(), hundred);

    // The file is not HEAD's outside the part, before it or after it, or
    // another program changed the part: nothing changes, and a message.
    let refused = ["Not changed: only a part of the file is open".to_string()];
    let before = hundred.replace("line 001", "new 001");
    let after = hundred.replace("line 100", "new 100");
    for (disk, kind) in [
        (&before, TAIL),
        (&(lines(1, 1) + &hundred), TAIL),
        (&before, MIDDLE),
        (&after, MIDDLE),
        (&(hundred.clone() + "more\n"), MIDDLE),
    ] {
        app.open(&hundred, disk, kind);
        let mine = app.tab().replacen("line", "mine", 1);
        app.set_tab(&mine);
        assert_eq!(app.revert(), refused);
        assert_eq!(app.tab(), mine);
    }
    app.open(&hundred, &hundred, TAIL);
    std::fs::write(&app.file, &after).unwrap();
    assert_eq!(app.revert(), refused);
    assert_eq!(app.tab(), lines(91, 100));
    assert_eq!(std::fs::read_to_string(&app.file).unwrap(), after);

    // The message shows whole in the narrowest window, which is as wide as
    // the menu bar needs.
    let [message] = &refused;
    let width = app.toast_width(message);
    let window = menu_bar_min_width(&app.state.menu);
    assert!(width <= window, "{message:?}: {width} px of {window}");

    // U+FEFF is a character of the text when the part is not the file's start.
    let inside = hundred.replace("line 041", "\u{feff}line 041");
    app.open(&inside, &inside, MIDDLE);
    app.set_tab("mine\n");
    assert_eq!(app.revert(), [""; 0]);
    assert_eq!(app.save(), inside);

    // A byte order mark: the tab does not show it, and it is there once.
    let marked = format!("\u{feff}{hundred}");
    let first = Some(PartKind::Lines { first: 1, last: 5 });
    app.open(&marked, &marked, first);
    app.set_tab("mine\n");
    assert_eq!(app.revert(), [""; 0]);
    assert_eq!(app.tab(), lines(1, 5));
    assert_eq!(app.save(), marked);
    // One that only HEAD has could not be saved back.
    app.open(&marked, &hundred, first);
    assert_eq!(app.revert(), refused);
    assert_eq!(app.tab(), lines(1, 5));

    // A whole file, as before.
    app.open(&hundred, &before, None);
    assert_eq!(app.revert(), [""; 0]);
    assert_eq!(app.tab(), hundred);
    assert_eq!(app.save(), hundred);

    // Any other plugin action goes through the same rule: here a menu action
    // that gives the text back itself. Its own message is not shown when its
    // text was refused.
    for (disk, tab, toasts) in [
        (&hundred, lines(91, 100), vec!["Demo: Done".to_string()]),
        (&before, "mine\n".to_string(), refused.to_vec()),
    ] {
        app.open(&hundred, disk, TAIL);
        app.set_tab("mine\n");
        assert_eq!(app.demo("whole"), toasts);
        assert_eq!(app.tab(), tab);
    }

    // The open text itself, given back as it is, is no change.
    assert_eq!(app.demo("same"), ["Demo: Done"]);
    assert_eq!(app.tab(), "mine\n");

    // What a plugin is told of the open part.
    for (kind, disk, expected) in [
        (None, &before, "Demo: 100 lines, nil"),
        (TAIL, &hundred, "Demo: 10 lines, tail"),
        (MIDDLE, &hundred, "Demo: 10 lines, lines 41-50"),
        (TAIL, &before, "Demo: nil, tail"),
    ] {
        app.open(&hundred, disk, kind);
        assert_eq!(app.demo("ask"), [expected]);
    }

    a_save_hooks_text_never_replaces_a_part(&mut app, &hundred);
    every_save_hook_counts(&mut app, &hundred);
}

/// T0267: what `on_document_save` returns for a part is not written, because
/// it can be the whole file; the tab's own text is, and one notice says so.
/// The first word of the text tells the `demo` plugins what to return.
fn a_save_hooks_text_never_replaces_a_part(app: &mut App, hundred: &str) {
    let (before, after) = (lines(1, 40), lines(51, 100));
    for (kind, before, after) in [(TAIL, lines(1, 90), String::new()), (MIDDLE, before, after)] {
        // The second save: the part is what the first one wrote.
        app.open(hundred, hundred, kind);
        for mine in ["whole\n", "whole again\n", "trim  \n"] {
            app.set_tab(mine);
            app.sent();
            let saved = app.save();
            assert_eq!(
                saved.matches("line 001\n").count(),
                1,
                "the file has {} lines after a save of {mine:?}",
                saved.lines().count()
            );
            assert_eq!(saved, format!("{before}{mine}{after}"));
            assert_eq!(app.tab(), mine);
            // Last: there is one toast, and the last one stays.
            assert_eq!(app.sent().0, ["Plugin: Linted", LEFT_OUT]);
        }
        // The text given back as it is, or no text: nothing was left out.
        for mine in ["same\n", "none\n"] {
            app.set_tab(mine);
            app.sent();
            assert_eq!(app.save(), format!("{before}{mine}{after}"));
            assert_eq!(app.sent().0, ["Plugin: Linted"]);
        }
    }

    // The notice shows whole in the narrowest window.
    let width = app.toast_width(LEFT_OUT);
    let window = menu_bar_min_width(&app.state.menu);
    println!("the notice: {width} px of {window}");
    assert!(width <= window, "{LEFT_OUT:?}: {width} px of {window}");

    // A whole file: the hook's text is written, as before.
    for (mine, written) in [("whole\n", hundred), ("trim  \n", "trim\n")] {
        app.open(hundred, hundred, None);
        app.set_tab(mine);
        app.sent();
        assert_eq!(app.save(), written);
        assert_eq!(app.sent().0, ["Plugin: Linted"]);
    }
}

/// T0271: each plugin gets the text as the one before it left it, and one
/// that fails changes nothing and is shown.
fn every_save_hook_counts(app: &mut App, hundred: &str) {
    const FAILED: &str = "Plugin: Plugin 'demo-broken' failed";
    let both = "demo\ndemo-two\n";
    let linted = ["Plugin: Linted"];

    let mut save = |disk: &str, kind, tab: &str| {
        app.open(hundred, disk, kind);
        app.set_tab(tab);
        app.sent();
        app.rows.clear();
        let saved = app.save();
        assert_eq!(app.tab(), tab);
        let toasts = app.sent().0;
        (saved, toasts, std::mem::take(&mut app.rows))
    };

    // A whole file, and one with a byte order mark, which the hooks get.
    let (saved, toasts, rows) = save(hundred, None, "sign\n");
    assert_eq!(saved, format!("sign\n{both}"));
    assert_eq!(toasts, linted);
    assert_eq!(rows, []);
    let marked = format!("\u{feff}{hundred}");
    let (saved, ..) = save(&marked, None, "sign\n");
    assert_eq!(saved, format!("\u{feff}sign\n{both}"));

    // The one between them fails, or returns what is not UTF-8.
    for (tab, why) in [
        ("sign error\n", "no luck"),
        ("sign bytes\n", "error converting Lua string"),
    ] {
        let (saved, toasts, rows) = save(hundred, None, tab);
        assert_eq!(saved, format!("{tab}{both}"));
        // Last: there is one toast, and the last one stays.
        assert_eq!(toasts, [linted[0], FAILED]);
        let [(source, message)] = &rows[..] else {
            panic!("{rows:?}");
        };
        assert_eq!(source, "demo-broken");
        assert!(message.contains(why), "{message:?}");
    }

    // The one between them returns an empty text, which counts.
    let (saved, toasts, _) = save(hundred, None, "sign empty\n");
    assert_eq!(
        (saved.as_str(), &toasts[..]),
        ("was empty\n", &linted.map(String::from)[..])
    );

    // With what a lint plugin found, in the one list.
    let (_, toasts, rows) = save(hundred, None, "sign error lint\n");
    assert_eq!(toasts, [FAILED]);
    let found: Vec<_> = rows.iter().map(|(source, _)| source.as_str()).collect();
    assert_eq!(found, ["demo-broken", "demo", "demo-two"]);

    // A part: the tab's own text. One notice for the changes, after the
    // failure, which the panel shows too.
    let first = lines(1, 90);
    let (saved, toasts, rows) = save(hundred, TAIL, "sign error\n");
    assert_eq!(saved, format!("{first}sign error\n"));
    assert_eq!(toasts, [linted[0], FAILED, LEFT_OUT]);
    assert_eq!(rows.len(), 1);
    // Only the first plugin changes it: the last gives back what it got.
    let (saved, toasts, _) = save(hundred, TAIL, "once\n");
    assert_eq!(saved, format!("{first}once\n"));
    assert_eq!(toasts, [linted[0], LEFT_OUT]);
    // The second takes the first's change back: nothing is left out.
    let (saved, toasts, _) = save(hundred, TAIL, "back\n");
    assert_eq!(saved, format!("{first}back\n"));
    assert_eq!(toasts, linted);

    // Two that fail: the notice names the last one, the panel both.
    let (saved, toasts, rows) = save(hundred, None, "sign error two\n");
    assert_eq!(saved, "sign error two\ndemo\n");
    assert_eq!(toasts, [linted[0], "Plugin: Plugin 'demo-two' failed"]);
    let found: Vec<_> = rows.iter().map(|(source, _)| source.as_str()).collect();
    assert_eq!(found, ["demo-broken", "demo-two"]);

    // A disabled plugin is not called: neither its text nor its failure.
    for (name, left) in [("demo", "demo-two\n"), ("demo-broken", both)] {
        set_enabled(app, name, false);
        app.open(hundred, hundred, None);
        app.set_tab("sign error\n");
        app.sent();
        app.rows.clear();
        assert_eq!(app.save(), format!("sign error\n{left}"));
        app.sent();
        assert_eq!(app.rows.len(), usize::from(name == "demo"));
        set_enabled(app, name, true);
    }
}

fn set_enabled(app: &mut App, name: &str, enabled: bool) {
    let mut plugins = app.state.plugins.plugins_mut().iter_mut();
    plugins.find(|p| p.name == name).unwrap().enabled = enabled;
}

const LEFT_OUT: &str = "Saved without a plugin's change: only a part is open";

/// Menu actions, with the hundred lines as the file's text: `whole` puts it
/// in the tab without a split view, `same` gives the open text back, and any
/// other says what `api:part_of` answers. At a save, the first word of the
/// text says what the hook returns.
const DEMO: &str = r#"
local M = { name = "demo", version = "0.1.0", description = "test" }
local text = ""
for n = 1, 100 do text = text .. string.format("line %03d\n", n) end
function M.on_menu_action(api, action, _, content)
  if action == "whole" or action == "same" then
    local new = action == "whole" and text or content
    return { modified_content = new, status_message = { level = "success", text = "Done" } }
  end
  local part, label = api:part_of(text)
  local count = part and select(2, part:gsub("\n", "")) .. " lines"
  return { status_message = { level = "info", text = tostring(count) .. ", " .. tostring(label) } }
end
function M.on_document_save(api, _, content)
  if content:find("^whole") then return text end
  if content == "" then return "was empty\n" end
  if content:find("^trim") then return (content:gsub(" +\n", "\n")) end
  if content:find("^same") then return content end
  if content:find("sign") then
    assert(api:get_text() == content, "two texts")
    if #M.name > 4 and content:find("^sign error two") then error("no luck either") end
    return content .. M.name .. "\n"
  end
  if content:find("^once") then return content:find("!") and content or content .. "!" end
  if content:find("^back") then return content:find("!") and "back\n" or content .. "!" end
end
function M.on_document_lint(_, _, content)
  if content:find("lint") then
    return { diagnostics = { { line = 1, message = "found", level = "warning" } } }
  end
  return { status_message = { level = "info", text = "Linted" } }
end
return M
"#;

/// Its save hook fails, as the first line of the text says.
const BROKEN: &str = r#"
local M = { name = "demo-broken", version = "0.1.0", description = "test" }
function M.on_document_save(_, _, content)
  if content:find("^sign error") then error("no luck") end
  if content:find("^sign empty") then return "" end
  if content:find("^sign bytes") then return "\255\254" end
end
return M
"#;
