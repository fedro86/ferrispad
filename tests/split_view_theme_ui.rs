//! T0255: a split view that is open when the theme changes looks, pixel by
//! pixel, like one opened in the new theme: the code, the diff colours, the
//! labels, the buttons and the scrollbar marks. The look when it is opened is
//! the reference, so the test follows it if it changes.
//!
//! The real main window and the app's own Messages, handled by the code of
//! `main.rs`'s loop (`src/dispatch.rs`). Needs a display, as
//! `tests/zoom_wheel.rs`; Linux only, as `support::pixels`. One test function
//! on purpose: fltk-rs pins its "UI thread" to the first thread that creates
//! a window.

#![cfg(target_os = "linux")]

#[allow(dead_code)] // the handlers of the messages this test never sends
#[path = "../src/dispatch.rs"]
mod dispatch;
mod support;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

// `dispatch.rs` finds them at the root of its crate, as in `main.rs`.
use ferris_pad::{app, ui};

use app::domain::messages::Message;
use app::domain::settings::{AppSettings, SyntaxTheme, ThemeRef, TreePanelPosition};
use app::plugins::widgets::{
    HighlightColor, IntralineSpan, LineHighlight, SplitDisplayMode, SplitPane, SplitViewAction,
    SplitViewRequest,
};
use app::services::custom_themes::{CustomTheme, EditorColorField, ThemeStore};
use app::services::shortcut_registry::ShortcutRegistry;
use app::services::window_geometry::ScreenRect;
use app::state::AppState;
use fltk::prelude::*;
use support::pixels::Pixels;
use support::ui_layout::display_available;
use ui::main_window::{LayoutWidgets, build_main_window};

const CODE: &str = "// A comment.\nuse std::fmt;\n\nfn tab_size(name: &str) -> usize {\n    \
                    let size = 11;\n    let pad = 4; // more\n    println!(\"{name}: {size}\");\n    \
                    size + pad\n}\n";

#[test]
fn an_open_split_view_follows_the_theme() {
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
    let mut rig = Rig::new(root.path());
    let code = request("code", CODE, SplitDisplayMode::Tab);
    let docked = request("docked", CODE, SplitDisplayMode::Panel);

    for (name, shown) in [("a diff tab", &code), ("a docked view", &docked)] {
        rig.show(shown);
        rig.send(Message::ToggleDarkMode);
        rig.check(&format!("{name}, light to dark"), shown);
        rig.show(shown);
        rig.send(Message::ToggleDarkMode);
        rig.check(&format!("{name}, dark to light"), shown);
    }

    // The syntax theme, as the Settings dialog previews and saves it.
    rig.show(&code);
    for &theme in SyntaxTheme::all() {
        rig.send(Message::PreviewSyntaxTheme(theme.into()));
        rig.check(&format!("the syntax theme {theme:?}"), &code);
    }
    let settings = AppSettings {
        syntax_theme_dark: SyntaxTheme::SolarizedDark.into(),
        ..rig.state.settings.borrow().clone()
    };
    rig.state.apply_settings(settings, true);
    dispatch::retheme_panels(&mut rig.state, &mut rig.lw);
    rig.check("Settings saved", &code);

    // A custom theme made, edited and removed, as the theme manager does it.
    let mut store = ThemeStore::load(root.path().join("themes")).0;
    let id = store
        .clone_from(&SyntaxTheme::Base16MochaDark.into(), "Mine")
        .unwrap();
    let mut custom = store.get(&id).unwrap().clone();
    rig.custom(&custom, vec![custom.clone()]);
    rig.check("a custom theme made", &code);
    for (field, color) in [
        (EditorColorField::Background, (70, 20, 60)),
        (EditorColorField::Text, (250, 240, 120)),
        (EditorColorField::Background, (250, 240, 220)),
    ] {
        field.set(&mut custom.theme.settings, color);
        rig.custom(&custom, vec![custom.clone()]);
        rig.check(&format!("a custom theme's {field:?} {color:?}"), &code);
    }
    rig.custom(&custom, Vec::new());
    rig.check("a custom theme removed", &code);

    // Behind the tab of its document during the change.
    rig.show(&code);
    let document = rig.state.tab_manager.active_id().unwrap();
    rig.send(Message::TabSwitch(document));
    rig.send(Message::ToggleDarkMode);
    let session = rig.session;
    rig.send(Message::DiffTabActivate(session));
    rig.check("behind another tab", &code);

    // Two views: the second one takes the first one's place.
    rig.show(&docked);
    rig.open(&request(
        "second",
        "let one = \"two\";\n",
        code.display_mode,
    ));
    rig.send(Message::ToggleDarkMode);
    rig.check(
        "the second of two views",
        &request("second", "let one = \"two\";\n", code.display_mode),
    );

    // Panel Mode after the change.
    rig.show(&code);
    rig.send(Message::ToggleDarkMode);
    let session = rig.session;
    rig.send(Message::SplitViewToggleMode(session));
    rig.check("Panel Mode after the change", &docked_as(&code));

    // The document in front is another one, without highlighting.
    rig.show(&docked);
    rig.open_file(root.path(), "plain.txt");
    rig.send(Message::ToggleDarkMode);
    let seen = rig.pixels();
    rig.send(Message::TabSwitch(document));
    rig.show(&docked);
    let opened = rig.pixels();
    rig.compare("another document in front", &seen, &opened);

    // The right pane edited: as a view opened with that text.
    rig.show(&docked);
    let (_, right) = rig.lw.split_panel.panes();
    right.buffer().unwrap().insert(0, "/* é new */ ");
    rig.send(Message::ToggleDarkMode);
    let mut edited = docked.clone();
    edited.right.content.insert_str(0, "/* é new */ ");
    rig.check("an edited pane", &edited);

    // A language without highlighting.
    rig.open_file(root.path(), "plain2.txt");
    for mode in ["light", "dark"] {
        rig.show(&code);
        rig.send(Message::ToggleDarkMode);
        rig.check(&format!("plain text, from {mode}"), &code);
    }

    assert!(rig.wrong.is_empty(), "{}", rig.wrong.join("\n"));
}

/// A request with every line colour, words marked in two of them, buttons,
/// and an editable right pane.
fn request(title: &str, code: &str, display_mode: SplitDisplayMode) -> SplitViewRequest {
    let marked = |line, color, spans| LineHighlight { line, color, spans };
    let word = || vec![IntralineSpan { start: 4, end: 8 }];
    let side = |label: &str, changed| SplitPane {
        content: code.to_string(),
        label: label.to_string(),
        line_numbers: true,
        read_only: label == "before",
        highlights: vec![
            marked(1, changed, word()),
            marked(5, changed, word()),
            marked(6, HighlightColor::Modified, Vec::new()),
        ],
    };
    SplitViewRequest {
        title: title.to_string(),
        left: side("before", HighlightColor::Removed),
        right: side("after", HighlightColor::Added),
        actions: ["accept", "reject"]
            .map(|action| SplitViewAction {
                label: action.to_string(),
                action: action.to_string(),
            })
            .to_vec(),
        display_mode,
    }
}

fn docked_as(request: &SplitViewRequest) -> SplitViewRequest {
    SplitViewRequest {
        display_mode: SplitDisplayMode::Panel,
        ..request.clone()
    }
}

struct Rig {
    state: AppState,
    lw: LayoutWidgets,
    /// The split view shown last.
    session: u32,
    wrong: Vec<String>,
}

impl Rig {
    /// The app in the light theme, with a Rust file open.
    fn new(dir: &Path) -> Self {
        let settings = AppSettings {
            tabs_enabled: true,
            font_size: 16,
            ..AppSettings::default()
        };
        fltk::app::set_visible_focus(false);
        let (sender, _) = fltk::app::channel::<Message>();
        let mut w = build_main_window(
            true,
            &sender,
            TreePanelPosition::default(),
            ScreenRect::new(0, 0, 1000, 700),
        );
        let registry = ShortcutRegistry::from_settings(&settings.shortcut_overrides);
        ui::menu::build_menu(&mut w.menu, &sender, &settings, false, true, &registry);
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
        let lw = LayoutWidgets {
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
        let mut rig = Self {
            state,
            lw,
            session: 0,
            wrong: Vec::new(),
        };
        rig.open_file(dir, "main.rs");
        dispatch::retheme_panels(&mut rig.state, &mut rig.lw);
        rig
    }

    fn open_file(&mut self, dir: &Path, name: &str) {
        let path = dir.join(name);
        std::fs::write(&path, CODE).unwrap();
        let open = Message::DeferredOpenCliFile(path.display().to_string());
        dispatch::handle_deferred(open, &mut self.state, &mut self.lw, true);
        dispatch::sync_start_page(&mut self.state, &mut self.lw);
    }

    fn send(&mut self, msg: Message) {
        let (state, lw) = (&mut self.state, &mut self.lw);
        match msg {
            Message::ToggleDarkMode => dispatch::handle_view(msg, state, lw),
            Message::PreviewSyntaxTheme(_) => dispatch::handle_settings(msg, state, lw),
            Message::TabSwitch(_) => {
                dispatch::handle_tab(msg, state, lw);
            }
            _ => dispatch::handle_split_view(msg, state, lw),
        }
    }

    /// Show `custom` with `themes` loaded, as `AppState::manage_themes` does.
    fn custom(&mut self, custom: &CustomTheme, themes: Vec<CustomTheme>) {
        self.state.highlight.set_custom_themes(themes);
        self.send(Message::PreviewSyntaxTheme(ThemeRef::Custom(
            custom.id.clone(),
        )));
    }

    fn open(&mut self, request: &SplitViewRequest) {
        self.session += 1;
        self.send(Message::SplitViewShow {
            session_id: self.session,
            plugin_name: "test".to_string(),
            request: request.clone(),
        });
    }

    /// Close the view and open `request` in the theme of now.
    fn show(&mut self, request: &SplitViewRequest) {
        self.send(Message::SplitViewReject(self.session));
        self.open(request);
    }

    /// The split view's pixels.
    fn pixels(&mut self) -> Vec<[u8; 3]> {
        let all = Pixels::of_window(&mut self.lw.wind);
        let view = self.lw.split_panel.widget();
        assert!(view.visible() && view.h() > 200, "the view is not shown");
        (view.y()..view.y() + view.h())
            .flat_map(|y| (view.x()..view.x() + view.w()).map(move |x| (x, y)))
            .map(|(x, y)| all.at(x, y))
            .collect()
    }

    /// The open view must look like `request` opened now. Leaves that one open.
    fn check(&mut self, what: &str, request: &SplitViewRequest) {
        let seen = self.pixels();
        self.show(request);
        let opened = self.pixels();
        self.compare(what, &seen, &opened);
    }

    fn compare(&mut self, what: &str, seen: &[[u8; 3]], opened: &[[u8; 3]]) {
        let other = seen.iter().zip(opened).filter(|(a, b)| a != b).count();
        if seen.len() != opened.len() || other > 0 {
            self.wrong.push(format!(
                "{what}: {other} of {} pixels are not those of a view opened in the theme",
                opened.len()
            ));
        }
    }
}
