#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_os = "windows"))]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

pub use ferris_pad::app;
pub use ferris_pad::ui;
mod dispatch;

use fltk::{app as fltk_app, prelude::*};
use std::cell::RefCell;
use std::env;
use std::rc::Rc;

use crate::app::domain::settings::TreePanelPosition;
use crate::app::infrastructure::defer::defer_send;
use crate::app::services::editor_context::EditorContextWriter;
use crate::app::services::session;
use crate::app::services::shortcut_registry::ShortcutRegistry;
#[cfg(any(unix, windows))]
use crate::app::services::single_instance;
use crate::app::services::updater::{
    UpdateCheckResult, UpdateSource, check_for_updates, current_update_source, program_path,
    session_command, should_check_now,
};
use crate::app::services::window_geometry::{
    MaximizeOnMap, StartupMaximize, TITLE_BAR_ESTIMATE, WindowGeometryTracker, clamp_onto_screens,
    restore_geometry, startup_maximize,
};
use crate::app::state::AppState;
use crate::app::{AppSettings, Message, detect_system_dark_mode};
use crate::ui::main_window::{LayoutWidgets, build_main_window};
use crate::ui::menu::build_menu;
#[cfg(target_os = "macos")]
use crate::ui::theme::set_macos_titlebar_color;
#[cfg(target_os = "windows")]
use crate::ui::theme::set_windows_titlebar_theme;

/// Parsed CLI arguments.
struct CliArgs {
    mcp_server: bool,
    /// Hand an agent's edit event to the running FerrisPad (T0263).
    mcp_hook: bool,
    files: Vec<String>,
    goto_line: Option<usize>,
    new_tab: bool,
    session_name: Option<String>,
    list_sessions: bool,
    /// `--new-window`: never hand the files to a running instance (T0134).
    // Read only where an endpoint exists (Unix and Windows).
    #[cfg_attr(not(any(unix, windows)), allow(dead_code))]
    new_window: bool,
}

fn parse_cli_args() -> CliArgs {
    let mut args = CliArgs {
        mcp_server: false,
        mcp_hook: false,
        files: Vec::new(),
        goto_line: None,
        new_tab: false,
        session_name: None,
        list_sessions: false,
        new_window: false,
    };

    let raw: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    let mut flags_done = false;

    while i < raw.len() {
        let arg = &raw[i];

        // macOS Process Serial Number — skip silently
        if arg.starts_with("-psn") {
            i += 1;
            continue;
        }

        // Stop flag parsing after --
        if !flags_done && arg == "--" {
            flags_done = true;
            i += 1;
            continue;
        }

        if !flags_done && arg.starts_with('-') {
            match arg.as_str() {
                "--mcp-server" => args.mcp_server = true,
                "--mcp-hook" => args.mcp_hook = true,
                "--help" | "-h" => {
                    print_help();
                    std::process::exit(0);
                }
                "--version" | "-v" => {
                    println!("FerrisPad {}", env!("CARGO_PKG_VERSION"));
                    std::process::exit(0);
                }
                "--licenses" => {
                    // write_all, not println!: a closed pipe (`| head`) is
                    // not a panic (T0133).
                    use std::io::Write;
                    let notices = ferris_pad::app::services::notices::third_party_notices();
                    let _ = std::io::stdout().lock().write_all(notices.as_bytes());
                    std::process::exit(0);
                }
                "--line" | "-l" => {
                    i += 1;
                    if let Some(n) = raw.get(i).and_then(|s| s.parse::<usize>().ok()) {
                        args.goto_line = Some(n);
                    } else {
                        eprintln!("Error: --line requires a number");
                        std::process::exit(1);
                    }
                }
                "--new" | "-n" => args.new_tab = true,
                "--session" | "-s" => {
                    i += 1;
                    if let Some(name) = raw.get(i) {
                        args.session_name = Some(name.clone());
                    } else {
                        eprintln!("Error: --session requires a name");
                        std::process::exit(1);
                    }
                }
                "--list-sessions" => args.list_sessions = true,
                "--new-window" => args.new_window = true,
                other => {
                    eprintln!("Unknown option: {other}");
                    eprintln!("Try 'FerrisPad --help' for usage information.");
                    std::process::exit(1);
                }
            }
        } else {
            args.files.push(arg.clone());
        }

        i += 1;
    }

    args
}

fn print_help() {
    println!(
        "FerrisPad {} — A minimalist text editor\n\n\
         USAGE:\n    \
             FerrisPad [OPTIONS] [FILE...]\n    \
             fpad [OPTIONS] [FILE...]\n\n\
         OPTIONS:\n    \
             -l, --line <N>       Go to line N after opening (applies to last file)\n    \
             -n, --new            Open a new empty tab\n    \
             -s, --session <NAME> Open a named session (default: \"default\")\n    \
             --new-window         Always open a separate window. Without it, files\n                         \
             launched outside a terminal (from a file manager,\n                         \
             say) open as tabs in the FerrisPad already running;\n                         \
             from a terminal, or as a program's $EDITOR, they\n                         \
             always get a window of their own\n    \
             --list-sessions      List available sessions and exit\n    \
             -v, --version        Print version and exit\n    \
             --licenses           Print the third-party license notices and exit\n    \
             -h, --help           Print this help and exit\n    \
             --mcp-server         Run as MCP bridge (internal)\n    \
             --mcp-hook           Run as a hook of an AI agent (internal)\n\n\
         EXAMPLES:\n    \
             fpad                         Open FerrisPad\n    \
             fpad file.txt                Open a file\n    \
             fpad file1.txt file2.txt     Open multiple files as tabs\n    \
             fpad --line 42 main.rs       Open file and jump to line 42\n    \
             fpad .                       Open with current directory as project",
        env!("CARGO_PKG_VERSION")
    );
}

/// Forward this launch to the running instance and exit, or return the
/// endpoint this instance may listen on. `None`: no private endpoint (this
/// launch then opens its own window and never listens).
#[cfg(any(unix, windows))]
fn single_instance_forward(
    cli: &CliArgs,
    settings: &AppSettings,
) -> Option<single_instance::Endpoint> {
    let session = single_instance::named_session(cli.session_name.as_deref());
    let path = single_instance::endpoint(session)?;
    // `--help`, `--version`, `--list-sessions`, `--mcp-server` and
    // `--mcp-hook` have exited before this point: they never forward.
    use std::io::IsTerminal;
    let launch = single_instance::Launch {
        new_tab: cli.new_tab,
        new_window: cli.new_window,
        from_terminal: std::io::stdin().is_terminal() || single_instance::launched_from_console(),
        setting_off: !settings.open_in_running_window,
    };
    if let Some(files) = single_instance::forwarded_files(&cli.files, launch)
        && let Ok(cwd) = env::current_dir()
        && let Some(message) =
            single_instance::encode(&cwd, &files, cli.goto_line, cli.new_tab, session)
        && single_instance::forward(&path, &message) == single_instance::Forward::Sent
    {
        std::process::exit(0);
    }
    Some(path)
}

/// What the listener does with a request (T0134), on its own thread: a
/// launch that named a session is taken only while that session is the one
/// open here. The files then go the way of command-line files, in order,
/// and the window is shown.
#[cfg(any(unix, windows))]
fn forwarded_request_handler(
    sender: fltk_app::Sender<Message>,
    session: std::sync::Arc<std::sync::Mutex<String>>,
) -> impl FnMut(single_instance::OpenRequest) -> bool + Send + 'static {
    move |request| {
        if let Some(wanted) = &request.session {
            match session.lock() {
                Ok(current) if *current == *wanted => {}
                _ => return false,
            }
        }
        for file in request.files {
            sender.send(Message::DeferredOpenCliFile(file));
        }
        if let Some(line) = request.line {
            sender.send(Message::DeferredGotoLine(line));
        }
        if request.new_tab {
            sender.send(Message::FileNew);
        }
        sender.send(Message::ShowMainWindow);
        true
    }
}

fn main() {
    // Remembered while it is right: an update moves the running file aside.
    let _ = program_path();

    // The new version of an update starts once this one has saved, cleaned up
    // and dropped everything: it then reads a finished session (T0260).
    if let Some(mut new_version) = run()
        && let Err(e) = new_version.spawn()
    {
        eprintln!("The new version did not start: {}", e);
    }
}

/// Run the editor until it quits; the command that starts the installed
/// update, when there is one.
fn run() -> Option<std::process::Command> {
    // Parse CLI arguments before anything else (--help/--version exit immediately)
    let cli_args = parse_cli_args();

    if cli_args.mcp_server {
        app::mcp::run_bridge();
    }
    if cli_args.mcp_hook {
        app::mcp::run_hook();
    }

    // Migrate old flat session layout to named-session directories
    session::migrate_flat_session();

    if cli_args.list_sessions {
        let sessions = session::list_sessions();
        if sessions.is_empty() {
            println!("No sessions found.");
        } else {
            for name in &sessions {
                println!("{}", name);
            }
        }
        std::process::exit(0);
    }

    // Strip snap library paths from LD_LIBRARY_PATH before GTK loads.
    // Snap's broken libpthread causes crashes when GTK is initialized.
    #[cfg(target_os = "linux")]
    {
        if let Ok(val) = env::var("LD_LIBRARY_PATH") {
            let cleaned: String = val
                .split(':')
                .filter(|p| !p.contains("/snap/"))
                .collect::<Vec<_>>()
                .join(":");
            // SAFETY: must happen before any threads or GTK init
            unsafe { env::set_var("LD_LIBRARY_PATH", &cleaned) };
        }
    }

    // Configure jemalloc to immediately return freed pages to the OS.
    // Without this, jemalloc keeps dirty/muzzy pages mapped, inflating RSS.
    #[cfg(not(target_os = "windows"))]
    {
        let decay: isize = 0;
        // SAFETY: jemalloc is initialized before main() by the global_allocator.
        // These mallctl writes configure decay timing; invalid keys or values
        // are silently ignored by jemalloc rather than causing UB.
        // Must be called early before significant allocations occur.
        unsafe {
            let _ = tikv_jemalloc_ctl::raw::write(b"arenas.dirty_decay_ms\0", decay);
            let _ = tikv_jemalloc_ctl::raw::write(b"arenas.muzzy_decay_ms\0", decay);
        }
    }

    // Load settings: plain file reading, before FLTK starts, since the
    // setting "Open files in the running window" decides the forwarding
    // just below (T0135).
    let settings = AppSettings::load();

    // A launch with files hands them to the instance already running for
    // its session, and exits (T0134).
    #[cfg(any(unix, windows))]
    let instance_endpoint = single_instance_forward(&cli_args, &settings);

    // Bind at once, before FLTK starts, when this instance will listen:
    // a burst of launches (several files opened together) then finds the
    // socket within milliseconds and queues on it, instead of each opening
    // a window while this one starts up. Serving starts once the state
    // exists (T0134, T0135).
    #[cfg(any(unix, windows))]
    let early_listener = instance_endpoint
        .as_ref()
        .filter(|_| settings.tabs_enabled && settings.open_in_running_window)
        .and_then(|path| single_instance::listen(path).ok());

    let _ = fltk_app::lock();
    let app = fltk_app::App::default().with_scheme(fltk_app::AppScheme::Gtk);
    fltk_app::set_scrollbar_size(12);
    fltk_app::set_visible_focus(false);
    // FLTK's CIELAB contrast rule at FerrisPad's lower level
    // (`FLTK_CONTRAST_LEVEL`), plus readable selected text in the editor.
    ui::contrast::install();

    // Set subtle rounded corners for RFlatBox widgets globally (min is 5, default is 15)
    fltk_app::set_frame_border_radius_max(5);

    let (sender, receiver) = fltk_app::channel::<Message>();

    // macOS: files opened from Finder (double-click, Open With, a drop on the
    // Dock icon) arrive as open-document events, at launch too, never in
    // argv. Registered before the event loop first runs, or FLTK drops the
    // launch event's files (T0137).
    #[cfg(target_os = "macos")]
    ferris_pad::app::services::open_document::register_open_document_handler();

    // On Windows, FLTK's font lookup is strict: an arbitrary font name (e.g. "Consolas")
    // resolves to Helvetica until `set_fonts("*")` populates the fonts table.
    // To avoid that startup cost for users on the default fonts, only eagerly load
    // the catalog when a non-legacy name is in use.
    #[cfg(target_os = "windows")]
    {
        if !ferris_pad::app::domain::settings::is_legacy_font_name(&settings.font) {
            ferris_pad::app::services::font_catalog::ensure_loaded();
        }
    }

    let tabs_enabled = settings.tabs_enabled;

    // The one desktop query at startup; apply_settings below reuses it.
    let initial_dark_mode = settings.theme_mode.resolve_dark(detect_system_dark_mode);

    // Read tree panel position from file-explorer plugin config
    let tree_position = settings
        .plugin_configs
        .get("file-explorer")
        .and_then(|c| c.params.get("position"))
        .map(|s| TreePanelPosition::from_config_str(s))
        .unwrap_or_default();

    // Window geometry from the last run, validated against the current screens
    // (T0077). On Wayland the compositor places the window; x/y are ignored.
    let screens = ui::main_window::screen_work_areas();
    let (initial_rect, start_maximized) =
        restore_geometry(settings.window, &screens, TITLE_BAR_ESTIMATE);

    // Build UI widgets (tab bar included only when tabs enabled)
    // The tab bar's text size, before the bar and the layouts that follow
    // its height are built (T0147).
    ui::tab_bar::set_text_size(settings.tab_font_size);

    let mut w = build_main_window(tabs_enabled, &sender, tree_position, initial_rect);

    // Build shortcut registry from settings
    let shortcut_registry = ShortcutRegistry::from_settings(&settings.shortcut_overrides);

    // Build menu (all items are one-liner message sends)
    build_menu(
        &mut w.menu,
        &sender,
        &settings,
        initial_dark_mode,
        tabs_enabled,
        &shortcut_registry,
    );

    // Start MCP TCP server before AppState (plugins need the port file during init)
    let mcp_responses = app::mcp::start_tcp_server(sender).map(|(_port, responses)| responses);

    // Initialize state
    let app_settings = Rc::new(RefCell::new(settings.clone()));

    let session_name = cli_args
        .session_name
        .clone()
        .unwrap_or_else(|| session::DEFAULT_SESSION_NAME.to_string());

    let mut state = AppState::new(
        w.editor_container,
        w.wind.clone(),
        w.menu.clone(),
        w.flex.clone(),
        w.update_banner_frame.clone(),
        sender,
        app_settings.clone(),
        initial_dark_mode,
        settings.line_numbers_enabled,
        settings.word_wrap_enabled,
        tabs_enabled,
        w.tab_bar,
        session_name,
    );
    if let Some(responses) = mcp_responses {
        state.mcp_responses = responses;
    }
    *state.window_geometry.borrow_mut() =
        WindowGeometryTracker::new(settings.window, false, initial_rect);
    ui::main_window::install_geometry_tracking(&mut w.wind, state.window_geometry.clone());

    // Listen for later launches, unless another instance holds the endpoint
    // (T0134). Only with tabs: without them, opening a file replaces the
    // open document, and a launch must never do that to unsaved work. And
    // only with "Open files in the running window" on, which Settings
    // switches at run time (T0135). A launch then opens its own window.
    #[cfg(any(unix, windows))]
    {
        let session = state.session.shared_name();
        state.single_instance = Some(
            ferris_pad::app::controllers::single_instance::SingleInstanceController::new_with(
                instance_endpoint,
                early_listener,
                move || Box::new(forwarded_request_handler(sender, session.clone())),
            ),
        );
        state.sync_single_instance();
    }

    // Bind the initial document's buffer to the editor
    state.bind_active_buffer();

    // The editor's own keys and wheel: Tab with "use spaces", Enter types
    // the document's line ending (T0220), Ctrl + wheel zooms (T0219).
    ui::editor_container::install_editor_handler(
        &mut state.editor,
        app_settings.clone(),
        state.new_line_ending.clone(),
        sender,
    );

    // Apply initial settings (theme, font, line numbers, word wrap)
    state.apply_settings(settings.clone(), initial_dark_mode);

    // Populate plugins menu with loaded plugins (before wind.end()/show()
    // so FLTK registers shortcuts the same way as built-in menu items)
    ui::menu::rebuild_plugins_menu(
        &mut state.menu,
        &state.sender,
        &state.settings.borrow(),
        &state.plugins,
        &state.shortcut_registry,
    );

    // Update menus based on active file type (preview)
    state.update_menus_for_file_type();

    // Defer session restore and CLI file open until after the window is shown,
    // so the UI appears immediately instead of blocking on large file reads.
    defer_send(sender, 0.0, Message::DeferredSessionRestore);

    // settings.json exists but could not be read (T0144): say once that
    // changes hold for this session only. Not a modal: the editor works.
    if matches!(
        settings.file_state,
        ferris_pad::app::domain::settings::FileState::Unreadable(_)
    ) {
        defer_send(
            sender,
            0.0,
            Message::ToastShow(
                ui::toast::ToastLevel::Warning,
                "settings.json could not be read: changes are kept for this session only"
                    .to_string(),
            ),
        );
    }

    // CLI: open files after session restore (staggered delays for ordering)
    let mut file_count = 0;
    for path in &cli_args.files {
        let abs_path = std::path::Path::new(path);
        if abs_path.is_dir() {
            // Directory arg: not yet supported (needs Start Page feature)
            continue;
        }
        // Resolve to absolute path (user may pass relative paths)
        let resolved = if abs_path.is_absolute() {
            path.clone()
        } else {
            env::current_dir()
                .map(|cwd| cwd.join(path).to_string_lossy().to_string())
                .unwrap_or_else(|_| path.clone())
        };
        let delay = 0.01 + (file_count as f64 * 0.01);
        defer_send(sender, delay, Message::DeferredOpenCliFile(resolved));
        file_count += 1;
    }

    // CLI: --line N — jump to a line of the last file, once the files are
    // loaded; then --new opens an empty tab. The same order as a launch
    // forwarded to a running window (T0134).
    if let Some(line) = cli_args.goto_line {
        let delay = 0.01 + (file_count as f64 * 0.01) + 0.01;
        defer_send(sender, delay, Message::DeferredGotoLine(line));
    }

    // CLI: --new — open a new empty tab
    if cli_args.new_tab {
        let delay = 0.01 + (file_count as f64 * 0.01) + 0.02;
        defer_send(sender, delay, Message::FileNew);
    }

    // Window event handler for resize and focus. A window close does not come
    // through here: see the main window callback in ui::main_window.
    // X11 only: maximize after the first draw, i.e. once mapped and exposed
    // (see StartupMaximize). FLTK draws the window itself first; the request
    // is sent from a one-shot timeout, outside the draw.
    let maximize_on_map = Rc::new(std::cell::Cell::new(MaximizeOnMap::default()));
    w.wind.draw({
        let maximize_on_map = maximize_on_map.clone();
        move |wind| {
            let mut on_map = maximize_on_map.get();
            if on_map.on_draw() {
                let mut wind = wind.clone();
                fltk_app::add_timeout3(0.0, move |_| wind.maximize());
            }
            maximize_on_map.set(on_map);
        }
    });
    w.wind.handle({
        let s = sender;
        move |_wind, event| {
            // A resize needs no Message: the tab bar, the terminal, a
            // tab-mode split and the start page relay themselves out in
            // FLTK's resize itself (T0142).
            match event {
                fltk::enums::Event::Focus => {
                    s.send(Message::WindowFocusGained);
                    false // Let FLTK handle focus too
                }
                // A key no widget took: Ctrl and "+" or the keypad zoom
                // (T0219), beside the menu's Ctrl+= / Ctrl+- / Ctrl+0.
                fltk::enums::Event::Shortcut => {
                    match ui::zoom_input::key_zoom_alias(
                        fltk_app::event_state(),
                        fltk_app::event_key(),
                        &fltk_app::event_text(),
                    ) {
                        Some(step) => {
                            s.send(Message::Zoom(step));
                            true
                        }
                        None => false,
                    }
                }
                _ => false,
            }
        }
    });

    // Banner click/dismiss handlers
    w.update_banner_frame.handle({
        let s = sender;
        move |_, event| match event {
            fltk::enums::Event::Push => {
                s.send(Message::ShowBannerUpdate);
                true
            }
            fltk::enums::Event::KeyDown if fltk_app::event_key() == fltk::enums::Key::Escape => {
                s.send(Message::DismissBanner);
                true
            }
            _ => false,
        }
    });

    w.wind.end();
    w.wind.show();

    // The backend is known once the display is open: on Wayland the close
    // save keeps the stored x/y instead of the compositor's meaningless 0,0.
    let on_wayland = ui::main_window::using_wayland();
    if let Ok(mut geometry) = state.window_geometry.try_borrow_mut() {
        geometry.set_wayland(on_wayland);
    }
    // Pre-show clamping assumed a title bar of TITLE_BAR_ESTIMATE; if the real
    // decoration is taller, re-clamp so the title bar stays grabbable.
    let title_bar_h = w.wind.decorated_h() - w.wind.h();
    if !on_wayland && title_bar_h > TITLE_BAR_ESTIMATE {
        let reclamped = clamp_onto_screens(initial_rect, &screens, title_bar_h);
        if reclamped != initial_rect {
            w.wind
                .resize(reclamped.x, reclamped.y, reclamped.w, reclamped.h);
        }
    }
    // Created at the normal rect, then maximized: un-maximizing returns there.
    // No blocking wait (wait_for_expose would stall startup until an X11
    // window on a hidden workspace is exposed).
    let x11 = cfg!(all(unix, not(target_os = "macos"))) && !on_wayland;
    match startup_maximize(start_maximized, x11) {
        StartupMaximize::No => {}
        StartupMaximize::AfterShow => w.wind.maximize(),
        StartupMaximize::OnFirstMap => {
            let mut on_map = maximize_on_map.get();
            on_map.arm();
            maximize_on_map.set(on_map);
        }
    }

    // Ctrl+letter shortcuts follow the typed letter when the keyboard layouts
    // disagree (a non-first xkb layout active): see ui::layout_shortcut. The
    // same hook reads Ctrl + a Shift key, for the reading order (T0231).
    ui::layout_shortcut::install(sender, &w.wind, &state.editor, &w.split_panel);

    #[cfg(target_os = "windows")]
    set_windows_titlebar_theme(
        &w.wind,
        state.highlight.highlighter().theme_background(),
        state.highlight.highlighter().theme_foreground(),
    );
    #[cfg(target_os = "macos")]
    set_macos_titlebar_color(
        &w.wind,
        state.highlight.highlighter().theme_background(),
        state.highlight.highlighter().theme_foreground(),
    );

    // Build initial tab bar after window is shown (so Flex layout is resolved)
    if tabs_enabled {
        state.rebuild_tab_bar();
    }

    // Set up diagnostic panel click and hover handlers
    w.diagnostic_panel.setup_click_handler();
    w.diagnostic_panel.setup_hover_handler();

    // Extract layout widgets from partially-moved MainWidgets for use in dispatch loop.
    // w.editor_container and w.tab_bar were already moved into AppState above.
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

    // Apply the initial theme to every panel (and the menu text colour, with
    // the same rule every later theme change uses)
    dispatch::retheme_panels(&mut state, &mut lw);

    // Check plugin permissions now that UI is ready (dialog needs event loop)
    sender.send(Message::CheckPluginPermissions);

    // Background plugin update check, only with a plugin installed (T0186)
    {
        use crate::app::services::plugin_update_checker::startup_plugin_check_due;

        let settings_lock = app_settings.borrow();
        let due = startup_plugin_check_due(
            settings_lock.plugins_enabled,
            settings_lock.auto_check_plugin_updates,
            state.plugins.installed_count(),
            settings_lock.last_plugin_update_check,
        );
        drop(settings_lock);

        if due {
            state.sender.send(Message::CheckPluginUpdates);
        }
    }

    // Background update check via channel
    {
        let settings_lock = app_settings.borrow();
        let auto_check = settings_lock.auto_check_updates;
        let should_check = should_check_now(settings_lock.last_update_check);
        let channel = settings_lock.update_channel;
        let skipped = settings_lock.skipped_versions.clone();
        drop(settings_lock);

        if auto_check && should_check && current_update_source() == UpdateSource::BuiltIn {
            let s = sender;
            std::thread::spawn(move || {
                let current_version = env!("CARGO_PKG_VERSION");
                let result = check_for_updates(current_version, channel, &skipped);
                match result {
                    UpdateCheckResult::UpdateAvailable(release) => {
                        s.send(Message::BackgroundUpdateResult(Some(release)));
                    }
                    _ => {
                        s.send(Message::BackgroundUpdateResult(None));
                    }
                }
            });
        }
    }

    // Editor context file writer (for AI agent selection context)
    let mut editor_context = EditorContextWriter::new();

    // Track whether file_quit() completed successfully
    let mut quit_clean = false;
    let mut restart = false;

    // Main event loop with message dispatch
    while app.wait() {
        if let Some(msg) = receiver.recv() {
            // Pending flags are cleared on dequeue, even if the handler is
            // skipped below (T0096, T0093): one hook for all of them.
            state.note_dequeued(&msg);
            let keyboard = dispatch::Keyboard::before(&msg, &state, &lw);
            let result = match msg {
                // File
                Message::FileNew
                | Message::FileOpen
                | Message::FileReload
                | Message::FileReloadAll
                | Message::ReopenWithEncoding(_)
                | Message::SaveWithEncoding(_)
                | Message::FileSave
                | Message::FileSaveAs
                | Message::OpenRecentFile(_)
                | Message::ClearRecentFiles
                | Message::FileQuit
                | Message::WindowClose
                | Message::RestartAfterUpdate => dispatch::handle_file(msg, &mut state),

                // Tabs
                Message::TabSwitch(_)
                | Message::TabClose(_)
                | Message::TabCloseActive
                | Message::TabMove(..)
                | Message::TabNext
                | Message::TabPrevious
                | Message::TabGroupCreate(_)
                | Message::TabGroupDelete(_)
                | Message::TabGroupClose(_)
                | Message::TabGroupRename(_)
                | Message::TabGroupRecolor(..)
                | Message::TabGroupAddTab(..)
                | Message::TabGroupRemoveTab(_)
                | Message::TabGroupToggle(_)
                | Message::TabGroupByDrag(..)
                | Message::TabGroupMove(..)
                | Message::TabMoveToGroup(..) => dispatch::handle_tab(msg, &mut state, &mut lw),

                // Edit
                Message::EditUndo
                | Message::EditRedo
                | Message::EditCut
                | Message::EditCopy
                | Message::EditPaste
                | Message::SelectAll => {
                    dispatch::handle_edit(msg, &state, &lw.split_panel);
                    dispatch::DispatchResult::Continue
                }

                // Find (skip if no tabs open — editor has no document)
                Message::ShowFind | Message::ShowReplace | Message::ShowGoToLine => {
                    if state.tab_manager.count() > 0 {
                        dispatch::handle_find(msg, &mut state, &lw.split_panel);
                    }
                    dispatch::DispatchResult::Continue
                }

                // Format → Line Endings (T0220): also with no tab open, so
                // the menu's radio check is put back (no document, no
                // check).
                Message::SetLineEnding(_) => {
                    dispatch::handle_find(msg, &mut state, &lw.split_panel);
                    dispatch::DispatchResult::Continue
                }

                // View & Format
                Message::ToggleLineNumbers
                | Message::ToggleWordWrap
                | Message::ToggleCurrentLineHighlight
                | Message::ToggleDarkMode
                | Message::ToggleHighlighting
                | Message::TogglePreview
                | Message::Zoom(_)
                | Message::SetFont(_)
                | Message::SetFontSize(_)
                | Message::OpenFontPicker
                | Message::SetReadingOrder(_) => {
                    dispatch::handle_view(msg, &mut state, &mut lw);
                    dispatch::DispatchResult::Continue
                }

                // Settings & Help
                Message::OpenSettings
                | Message::CheckForUpdates
                | Message::OpenStarPage
                | Message::ShowAbout
                | Message::ShowKeyShortcuts
                | Message::RunShortcut(_)
                | Message::PreviewSyntaxTheme(_) => {
                    dispatch::handle_settings(msg, &mut state, &mut lw);
                    dispatch::DispatchResult::Continue
                }

                // Dirty marker refresh: safe with no document (the title
                // falls back to the app name, the tab bar to no tabs).
                Message::DirtyChanged(_) => {
                    dispatch::refresh_dirty_markers(&mut state);
                    dispatch::DispatchResult::Continue
                }

                // Syntax highlighting (skip if no tabs — no buffer)
                Message::BufferModified { .. }
                | Message::DoRehighlight
                | Message::ContinueHighlight
                | Message::DoTextChangeHook => {
                    if state.tab_manager.count() > 0 {
                        dispatch::handle_highlight(msg, &mut state);
                    }
                    dispatch::DispatchResult::Continue
                }

                // Background updates
                Message::BackgroundUpdateResult(_)
                | Message::ShowBannerUpdate
                | Message::DismissBanner => {
                    dispatch::handle_update(msg, &mut state);
                    dispatch::DispatchResult::Continue
                }

                // Plugins
                Message::PluginsToggleGlobal
                | Message::PluginToggle(_)
                | Message::PluginsReloadAll
                | Message::CheckPluginPermissions
                | Message::PluginMenuAction { .. }
                | Message::ShowPluginManager
                | Message::ShowPluginSettings
                | Message::ShowPluginConfig(_)
                | Message::CheckPluginUpdates
                | Message::PluginUpdatesChecked(_) => {
                    dispatch::handle_plugin(msg, &mut state);
                    dispatch::DispatchResult::Continue
                }

                // Diagnostics
                Message::DiagnosticsUpdate(_)
                | Message::DiagnosticsClear
                | Message::DiagnosticsAutoDismiss
                | Message::DiagnosticGoto(_)
                | Message::DiagnosticOpenDocs(_)
                | Message::ToggleDiagnosticsPanel => {
                    dispatch::handle_diagnostic(msg, &mut state, &mut lw);
                    dispatch::DispatchResult::Continue
                }

                // Annotations
                Message::AnnotationsUpdate(_)
                | Message::AnnotationsClear
                | Message::ManualHighlight => {
                    dispatch::handle_annotation(msg, &mut state);
                    dispatch::DispatchResult::Continue
                }

                // Deferred actions
                Message::DeferredPluginHooks { .. }
                | Message::DeferredPluginMenuAction { .. }
                | Message::DeferredTreeRefresh { .. }
                | Message::DeferredSessionRestore
                | Message::DeferredOpenFile(_)
                | Message::DeferredOpenCliFile(_)
                | Message::DeferredGotoLine(_) => {
                    dispatch::handle_deferred(msg, &mut state, &mut lw, tabs_enabled);
                    dispatch::DispatchResult::Continue
                }

                // Toast
                Message::ToastShow(..) | Message::ToastHide => {
                    dispatch::handle_toast(msg, &mut lw);
                    dispatch::DispatchResult::Continue
                }

                // Split view
                Message::SplitViewShow { .. }
                | Message::SplitViewAccept(_)
                | Message::SplitViewReject(_)
                | Message::SplitViewResize(_)
                | Message::DiffTabActivate(_)
                | Message::SplitViewToggleMode(_) => {
                    dispatch::handle_split_view(msg, &mut state, &mut lw);
                    dispatch::DispatchResult::Continue
                }

                // Tree view
                Message::TreeViewShow { .. }
                | Message::TreeViewHide(_)
                | Message::TreeViewLoading
                | Message::TreeViewNodeClicked { .. }
                | Message::TreeViewNodeExpanded { .. }
                | Message::TreeViewContextAction { .. }
                | Message::TreeViewSearch { .. }
                | Message::TreeViewResize(_) => {
                    dispatch::handle_tree_view(msg, &mut state, &mut lw);
                    dispatch::DispatchResult::Continue
                }

                // Terminal view
                Message::TerminalViewShow { .. }
                | Message::TerminalViewHide(_)
                | Message::TerminalOutput(_)
                | Message::TerminalExited
                | Message::TerminalViewResize(_) => {
                    dispatch::handle_terminal_view(msg, &mut state, &mut lw);
                    dispatch::DispatchResult::Continue
                }

                // MCP
                Message::McpRequest { .. } => {
                    dispatch::handle_mcp(msg, &mut state);
                    dispatch::DispatchResult::Continue
                }

                // Window events
                Message::MallocTrim => {
                    dispatch::handle_malloc_trim();
                    dispatch::DispatchResult::Continue
                }

                // Sessions
                Message::SessionShowPicker
                | Message::SessionSwitchTo(_)
                | Message::SessionOpenInNewWindow(_)
                | Message::SessionSaveAs(_)
                | Message::SessionDelete(_)
                | Message::SessionNewWindow => {
                    dispatch::handle_session(msg, &mut state, &mut lw);
                    dispatch::DispatchResult::Continue
                }

                Message::ShowMainWindow => {
                    let raised = ui::main_window::bring_to_front(&mut lw.wind);
                    // An activated window gives its text the keyboard, as
                    // a click in it would (T0136).
                    if raised == ui::main_window::Raised::Activated {
                        dispatch::focus_shown_text(&mut state, &mut lw);
                    }
                    dispatch::DispatchResult::Continue
                }

                Message::WindowFocusGained => {
                    state.check_and_reload_external_changes();
                    state.refresh_tree_if_visible();
                    dispatch::DispatchResult::Continue
                }
            };
            state.follow_moves();
            if !matches!(result, dispatch::DispatchResult::Continue) {
                quit_clean = true;
                restart = matches!(result, dispatch::DispatchResult::Restart);
                fltk_app::quit();
            }

            // Show/hide start page based on tab count
            if tabs_enabled {
                dispatch::sync_start_page(&mut state, &mut lw);
            }
            keyboard.after(&mut state, &mut lw);
            // The editor's minimum window size, when it shows (T0143).
            dispatch::sync_min_window_size(&mut state, &mut lw);
        }

        // Current-line highlight: also per iteration (cursor moves by mouse or
        // key without a Message); O(1) when nothing changed (T0081).
        state.update_current_line_highlight();

        // Update status bar and editor context on every event loop iteration,
        // not just message dispatch — mouse selection doesn't generate messages.
        // The line ending (T0220) only reads counts its document keeps.
        let line_ending = state.line_ending_status();
        // The encoding (T0221) reads the format its document keeps.
        let encoding = state
            .tab_manager
            .active_doc()
            .map(|d| d.disk_format().label());
        // The reading order (T0231): the editor and the split view follow it.
        let reading_order = state.reading_order_status(&mut lw.split_panel);
        // Which text the position is counted in (T0223): a counter, too.
        let text = state.tab_manager.active_doc().map(|d| d.text_version());
        let file_path = state
            .tab_manager
            .active_doc()
            .and_then(|d| d.file_path.as_deref());
        let project_root = file_path.and_then(|fp| {
            crate::app::plugins::security::find_project_root(std::path::Path::new(fp))
        });
        lw.status_bar.update(
            &state.editor,
            text,
            file_path,
            project_root.as_ref().and_then(|p| p.to_str()),
            &ui::status_bar::StatusInfo {
                zoom_percent: state.view.zoom_percent,
                line_ending,
                encoding,
                reading_order,
            },
        );
        editor_context.update(&state.editor, file_path);

        state.session.auto_save_if_needed(
            &mut state.tab_manager,
            &state.editor,
            &state.settings,
            state.file.last_open_directory.as_deref(),
        );
    }

    // Stop listening: the socket goes, if it is still ours.
    #[cfg(any(unix, windows))]
    if let Some(controller) = state.single_instance.as_mut() {
        controller.set_listening(false);
    }

    // Clean up MCP port file and editor context file
    app::mcp::cleanup_port_file();
    editor_context.cleanup();

    // Safety-net: save session if file_quit() was never called or didn't complete
    if !quit_clean {
        let session_mode = state.settings.borrow().session_restore;
        let _ = state
            .session
            .save_now(
                &mut state.tab_manager,
                &state.editor,
                session_mode,
                state.file.last_open_directory.as_deref(),
            )
            .inspect_err(|e| eprintln!("Post-loop session save failed: {}", e));
    }

    if !restart {
        return None;
    }
    session_command(state.session.current_session_name())
}
