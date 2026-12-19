//! T0219: Ctrl + the mouse wheel and Ctrl+= / Ctrl+0 zoom the editor, the
//! status bar shows the level, and the saved font size is unchanged.
//!
//! Builds the real main window, menu and `AppState` (as `main.rs` does),
//! installs the editor's real event handler, and sends real X events to the
//! window, so FLTK reads Ctrl from the event as it does for a user: a wheel
//! button (4 up, 5 down) and a key press. Needs a display: like
//! `tests/ui_dialogs.rs` it is skipped without one unless
//! `FERRISPAD_REQUIRE_UI_TESTS=1` (the gates and CI run it under
//! `xvfb-run`, on a private display). X11 only: the whole file is
//! compiled on Linux alone (macOS and Windows have no X events to send, and
//! the other files' imports would be unused there).
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

#![cfg(target_os = "linux")]

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::domain::zoom::ZoomStep;
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::build_menu;
use ferris_pad::ui::status_bar::StatusInfo;
use fltk::prelude::*;
use support::ui_layout::display_available;

mod x11 {
    use std::ffi::{c_int, c_long, c_uint, c_ulong, c_void};

    /// `XButtonEvent` and `XKeyEvent` share this layout; `detail` is the
    /// button or the keycode.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct XInputEvent {
        type_: c_int,
        serial: c_ulong,
        send_event: c_int,
        display: *mut c_void,
        window: c_ulong,
        root: c_ulong,
        subwindow: c_ulong,
        time: c_ulong,
        x: c_int,
        y: c_int,
        x_root: c_int,
        y_root: c_int,
        state: c_uint,
        detail: c_uint,
        same_screen: c_int,
    }

    /// Xlib's `XEvent`: 24 longs.
    #[repr(C)]
    union XEvent {
        input: XInputEvent,
        pad: [c_long; 24],
    }

    unsafe extern "C" {
        fn XSendEvent(
            display: *mut c_void,
            window: c_ulong,
            propagate: c_int,
            mask: c_long,
            event: *mut XEvent,
        ) -> c_int;
        fn XFlush(display: *mut c_void) -> c_int;
        fn XDefaultRootWindow(display: *mut c_void) -> c_ulong;
        fn XKeysymToKeycode(display: *mut c_void, keysym: c_ulong) -> u8;
    }

    pub const CONTROL_MASK: u32 = 1 << 2;
    const KEY_PRESS: c_int = 2;
    const KEY_RELEASE: c_int = 3;
    const BUTTON_PRESS: c_int = 4;
    const BUTTON_RELEASE: c_int = 5;

    fn send(window: u64, type_: c_int, x: i32, y: i32, state: u32, detail: u32) {
        let display = fltk::app::display();
        // SAFETY: `display` is FLTK's open X connection and `window` its X
        // window; the event is a plain value Xlib copies.
        unsafe {
            let mut ev = XEvent { pad: [0; 24] };
            ev.input = XInputEvent {
                type_,
                serial: 0,
                send_event: 1,
                display,
                window: window as c_ulong,
                root: XDefaultRootWindow(display),
                subwindow: 0,
                time: 0,
                x,
                y,
                x_root: x,
                y_root: y,
                state,
                detail,
                same_screen: 1,
            };
            // Mask 0: delivered to the window's owner, whatever it selects.
            XSendEvent(display, window as c_ulong, 0, 0, &mut ev);
            XFlush(display);
        }
    }

    /// A wheel notch at (`x`, `y`) in `window`: button 4 is up, 5 down.
    pub fn wheel(window: u64, x: i32, y: i32, up: bool, state: u32) {
        let button = if up { 4 } else { 5 };
        send(window, BUTTON_PRESS, x, y, state, button);
        send(window, BUTTON_RELEASE, x, y, state, button);
    }

    /// A press and release of the key `keysym` with `state` held.
    pub fn key(window: u64, keysym: u64, state: u32) {
        let display = fltk::app::display();
        // SAFETY: as in `send`.
        let code = unsafe { XKeysymToKeycode(display, keysym as c_ulong) };
        assert_ne!(code, 0, "no keycode for keysym {keysym:#x}");
        send(window, KEY_PRESS, 10, 10, state, u32::from(code));
        send(window, KEY_RELEASE, 10, 10, state, u32::from(code));
    }
}

#[test]
fn ctrl_wheel_and_keys_zoom_the_editor() {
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
        run();
    }
}

fn run() {
    use ferris_pad::app::domain::zoom::{ZOOM_DEFAULT, zoomed_size};
    use ferris_pad::app::plugins::widgets::{SplitDisplayMode, SplitPane, SplitViewRequest};

    let settings = AppSettings {
        tabs_enabled: true,
        font_size: 16,
        ..AppSettings::default()
    };
    let config = AppSettings::get_config_path();
    assert!(
        config.starts_with(std::env::var("XDG_CONFIG_HOME").unwrap()),
        "settings in the temp dir: {config:?}"
    );
    settings.save().unwrap();
    let saved_before = std::fs::read(&config).unwrap();

    let (sender, receiver) = fltk::app::channel::<Message>();
    let mut w = build_main_window(
        true,
        &sender,
        TreePanelPosition::default(),
        ScreenRect::new(0, 0, 800, 600),
    );
    let registry = ShortcutRegistry::from_settings(&settings.shortcut_overrides);
    build_menu(&mut w.menu, &sender, &settings, false, true, &registry);
    let shared = Rc::new(RefCell::new(settings.clone()));
    let mut state = AppState::new(
        w.editor_container,
        w.wind.clone(),
        w.menu.clone(),
        w.flex.clone(),
        w.update_banner_frame.clone(),
        sender,
        shared.clone(),
        false,
        settings.line_numbers_enabled,
        settings.word_wrap_enabled,
        true,
        w.tab_bar,
        "default".to_string(),
    );
    state.bind_active_buffer();
    ferris_pad::ui::editor_container::install_editor_handler(
        &mut state.editor,
        shared.clone(),
        sender,
    );
    state.apply_settings(settings.clone(), false);
    if let Some(mut buf) = state.editor.buffer() {
        buf.set_text("zoom me\nline two\n");
    }
    w.wind.end();
    w.wind.show();
    for _ in 0..40 {
        fltk::app::wait_for(0.02).unwrap();
    }
    while receiver.recv().is_some() {}
    assert_eq!(state.editor.text_size(), 16);
    let xid = w.wind.raw_handle() as u64;
    let (cx, cy) = (
        state.editor.x() + state.editor.w() / 2,
        state.editor.y() + state.editor.h() / 2,
    );
    let linenumbers_at_100 = state.editor.linenumber_size();

    // Pump FLTK until the X events sent are read; the zoom Messages they
    // send, in order, as main.rs's loop would receive them.
    let pump = || {
        let mut steps = Vec::new();
        for _ in 0..25 {
            fltk::app::wait_for(0.02).unwrap();
            while let Some(msg) = receiver.recv() {
                if let Message::Zoom(step) = msg {
                    steps.push(step);
                }
            }
        }
        steps
    };
    let status_label = |state: &AppState, bar: &mut ferris_pad::ui::status_bar::StatusBar| {
        bar.update(
            &state.editor,
            None,
            None,
            &StatusInfo {
                zoom_percent: state.view.zoom_percent,
            },
        );
        bar.widget().label()
    };

    assert!(
        status_label(&state, &mut w.status_bar)
            .trim_end()
            .ends_with("Ln 1, Col 1    100%"),
        "{:?}",
        w.status_bar.widget().label()
    );

    // Ctrl + wheel up, over the editor: one step in.
    x11::wheel(xid, cx, cy, true, x11::CONTROL_MASK);
    let steps = pump();
    assert_eq!(steps, vec![ZoomStep::In], "Ctrl + wheel up");
    assert!(state.zoom(steps[0], &mut w.split_panel));
    assert_eq!(state.view.zoom_percent, 110);
    assert_eq!(state.editor.text_size(), 18, "16 at 110 %");
    assert!(
        state.editor.linenumber_size() > linenumbers_at_100,
        "the line numbers follow the text"
    );
    let label = status_label(&state, &mut w.status_bar);
    assert!(label.trim_end().ends_with("110%"), "{label:?}");

    // The wheel alone scrolls: no zoom.
    x11::wheel(xid, cx, cy, true, 0);
    assert_eq!(pump(), vec![], "the wheel without Ctrl does not zoom");

    // Ctrl + wheel down, twice.
    x11::wheel(xid, cx, cy, false, x11::CONTROL_MASK);
    x11::wheel(xid, cx, cy, false, x11::CONTROL_MASK);
    let steps = pump();
    assert_eq!(
        steps,
        vec![ZoomStep::Out, ZoomStep::Out],
        "Ctrl + wheel down"
    );
    for step in steps {
        assert!(state.zoom(step, &mut w.split_panel));
    }
    assert_eq!(state.view.zoom_percent, 90);
    assert_eq!(state.editor.text_size(), 14, "16 at 90 %");
    let label = status_label(&state, &mut w.status_bar);
    assert!(label.trim_end().ends_with("90%"), "{label:?}");

    // Ctrl+= is View → Zoom → Zoom In's shortcut.
    x11::key(xid, 0x3d, x11::CONTROL_MASK); // XK_equal
    let steps = pump();
    assert_eq!(steps, vec![ZoomStep::In], "Ctrl+=");
    assert!(state.zoom(steps[0], &mut w.split_panel));
    assert_eq!(state.view.zoom_percent, 100);

    // Zoom to the limit; Ctrl+0 comes back to 100 %.
    for _ in 0..40 {
        assert!(state.zoom(ZoomStep::In, &mut w.split_panel));
    }
    assert_eq!(state.view.zoom_percent, 500);
    assert_eq!(state.editor.text_size(), 80);
    assert!(
        !state.zoom(ZoomStep::In, &mut w.split_panel),
        "at the limit nothing changes"
    );
    // A temporary zoom never resizes the window: its minimum is measured
    // at the saved size.
    assert_eq!(state.min_window_text_size(), 16);

    // A split view opened while zoomed: its line numbers at 500 % too, the
    // gutter sized for them; then zoomed out to 40 % with it open.
    let content: String = (1..=200).map(|i| format!("line {i}\n")).collect();
    let side = |label: &str| SplitPane {
        content: content.clone(),
        label: label.to_string(),
        line_numbers: true,
        read_only: true,
        highlights: vec![],
    };
    let request = SplitViewRequest {
        title: "zoom".to_string(),
        left: side("left"),
        right: side("right"),
        actions: vec![],
        display_mode: SplitDisplayMode::Panel,
    };
    let settings_now = state.settings.borrow().clone();
    state.widget.show_split_view(
        1,
        "test",
        &request,
        &mut w.split_panel,
        &mut state.highlight,
        &mut state.view,
        &state.tab_manager,
        &settings_now,
    );
    let at_500 = w.split_panel.linenumber_metrics();
    for (size, width) in at_500 {
        assert_eq!(size, zoomed_size(linenumbers_at_100, 500), "{at_500:?}");
        assert!(width > 0, "{at_500:?}");
    }
    let steps_out = (40..500).step_by(10).count();
    for _ in 0..steps_out {
        assert!(state.zoom(ZoomStep::Out, &mut w.split_panel));
    }
    assert_eq!(state.view.zoom_percent, 40);
    let at_40 = w.split_panel.linenumber_metrics();
    for (i, (size, width)) in at_40.into_iter().enumerate() {
        assert_eq!(size, zoomed_size(linenumbers_at_100, 40), "{at_40:?}");
        assert!(
            size <= state.editor.text_size(),
            "not taller than the lines"
        );
        assert!(
            width < at_500[i].1,
            "the gutter shrinks: {at_500:?} {at_40:?}"
        );
    }
    x11::key(xid, 0x30, x11::CONTROL_MASK); // XK_0
    let steps = pump();
    assert_eq!(steps, vec![ZoomStep::Reset], "Ctrl+0");
    assert!(state.zoom(steps[0], &mut w.split_panel));
    assert_eq!(state.view.zoom_percent, ZOOM_DEFAULT);
    assert_eq!(state.editor.text_size(), 16);
    assert_eq!(state.editor.linenumber_size(), linenumbers_at_100);

    // The saved font size is unchanged, in memory and on disk.
    assert_eq!(state.settings.borrow().font_size, 16);
    assert_eq!(
        std::fs::read(&config).unwrap(),
        saved_before,
        "zooming never writes settings.json"
    );
}
