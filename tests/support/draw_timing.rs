//! The main editor's drawing time (T0224): the real main window and
//! `AppState` (as `main.rs` builds them), a generated file highlighted as
//! FerrisPad highlights it, then every page of it drawn, one after the
//! other, timed from the redraw to the X server's reply (`XSync`), so the
//! server's own rendering counts too.
//!
//! Used by `tests/draw_timing.rs` and `tests/draw_timing_rtl.rs`, which are
//! `#[ignore]`: they measure, they do not gate. Run them in release (an
//! optimized FLTK), on a private Xvfb as the gates do (the ticket has the
//! command).

use std::cell::RefCell;
use std::ffi::{c_int, c_void};
use std::rc::Rc;
use std::time::Instant;

use ferris_pad::app::domain::messages::Message;
use ferris_pad::app::domain::reading_order::ReadingOrder;
use ferris_pad::app::domain::settings::{AppSettings, TreePanelPosition};
use ferris_pad::app::services::shortcut_registry::ShortcutRegistry;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::app::state::AppState;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::menu::build_menu;
use ferris_pad::ui::split_panel::SplitPanel;
use fltk::prelude::*;

unsafe extern "C" {
    fn XSync(display: *mut c_void, discard: c_int) -> c_int;
}

pub struct Rig {
    pub state: AppState,
    pub split_panel: SplitPanel,
    receiver: fltk::app::Receiver<Message>,
}

/// The main window at shoot.sh's size, 1100x740, shown on the display.
pub fn rig() -> Rig {
    let settings = AppSettings {
        tabs_enabled: false,
        highlighting_enabled: true,
        ..AppSettings::default()
    };
    let (sender, receiver) = fltk::app::channel::<Message>();
    let mut w = build_main_window(
        false,
        &sender,
        TreePanelPosition::default(),
        ScreenRect::new(0, 0, 1100, 740),
    );
    let registry = ShortcutRegistry::from_settings(&settings.shortcut_overrides);
    build_menu(&mut w.menu, &sender, &settings, false, false, &registry);
    let shared = Rc::new(RefCell::new(settings.clone()));
    let mut state = AppState::new(
        w.editor_container,
        w.wind.clone(),
        w.menu.clone(),
        w.flex.clone(),
        w.update_banner_frame.clone(),
        sender,
        shared,
        false,
        settings.line_numbers_enabled,
        settings.word_wrap_enabled,
        false,
        w.tab_bar,
        "default".to_string(),
    );
    state.bind_active_buffer();
    state.apply_settings(settings, false);
    w.wind.end();
    w.wind.show();
    let mut rig = Rig {
        state,
        split_panel: w.split_panel,
        receiver,
    };
    rig.pump();
    rig
}

impl Rig {
    /// Runs the event loop for a while.
    pub fn pump(&mut self) {
        for _ in 0..20 {
            let _ = fltk::app::wait_for(0.01);
            while self.receiver.recv().is_some() {}
        }
        self.wait();
    }

    /// Handles the events sent so far, then draws: FLTK scrolls to the cursor
    /// only when it draws, and `wait_for` with a time to wait draws before it
    /// handles the events, not after.
    pub fn wait(&mut self) {
        // SAFETY: FLTK's open X connection.
        unsafe { XSync(fltk::app::display(), 0) };
        fltk::app::check();
        while self.receiver.recv().is_some() {}
    }

    /// Loads `text` as the file `name` and highlights it from the top.
    pub fn load(&mut self, name: &str, text: &str) {
        self.set(name, text);
        self.pump();
    }

    /// The same, without waiting for the window's events.
    pub fn set(&mut self, name: &str, text: &str) {
        let state = &mut self.state;
        let id = state.tab_manager.active_id().expect("a document");
        state
            .tab_manager
            .active_doc_mut()
            .expect("a document")
            .buffer
            .set_text(text);
        state
            .highlight
            .detect_and_highlight(id, name, &mut state.tab_manager, &state.sender);
        state.bind_active_buffer();
        while state.highlight.highlighter().chunked_doc_id().is_some() {
            state.continue_chunked_highlight();
        }
        state.editor.set_insert_position(0);
    }

    /// The document's reading order, right to left (`rtl`) or the default
    /// (T0231), as Ctrl + a Shift key sets it: the next `load` keeps it.
    pub fn set_rtl(&mut self, rtl: bool) {
        self.state
            .tab_manager
            .active_doc_mut()
            .expect("a document")
            .reading_order = if rtl {
            ReadingOrder::RightToLeft
        } else {
            ReadingOrder::LeftToRight
        };
        self.state.reading_order_status(&mut self.split_panel);
    }

    /// Draws `pages` pages of `lines` lines from the top, `rounds` times;
    /// returns the milliseconds of each round but the first (a warm-up).
    pub fn draw_pages(&mut self, pages: i32, lines: i32, rounds: usize) -> Vec<f64> {
        let display = fltk::app::display();
        let mut out = Vec::new();
        for round in 0..=rounds {
            let start = Instant::now();
            for page in 0..pages {
                self.state.editor.scroll(1 + page * lines, 0);
                self.state.editor.redraw();
                fltk::app::flush();
                // SAFETY: FLTK's open X connection.
                unsafe { XSync(display, 0) };
            }
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            if round > 0 {
                out.push(ms);
            }
        }
        self.pump();
        out
    }
}

/// The fastest of up to 3 runs, and of no more than a second in all.
pub fn millis(mut run: impl FnMut()) -> f64 {
    let begin = Instant::now();
    let mut best = f64::INFINITY;
    for _ in 0..3 {
        let start = Instant::now();
        run();
        best = best.min(start.elapsed().as_secs_f64() * 1000.0);
        if begin.elapsed().as_secs() >= 1 {
            break;
        }
    }
    best
}

/// One line for the ticket: the median and the fastest round, per page.
pub fn report(label: &str, pages: i32, rounds: &[f64]) {
    let mut sorted = rounds.to_vec();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    let pages = f64::from(pages);
    eprintln!(
        "TIMING {label}: median {:.3} ms/page, fastest {:.3} ms/page ({} rounds of {} pages)",
        median / pages,
        sorted[0] / pages,
        sorted.len(),
        pages
    );
}

/// Rust source with no right-to-left character: code, numbers, comments
/// with accented Latin.
pub fn ltr_code(lines: usize) -> String {
    (0..lines)
        .map(|i| match i % 4 {
            0 => format!("fn f{i}(x: u32) -> u32 {{ let y = x * {i}; y + 1 }}\n"),
            1 => format!("    // note {i}: Größe, naïve café, résumé\n"),
            2 => format!("    let s = \"line {i} of the file\"; // {i:x}\n"),
            _ => "}\n".to_string(),
        })
        .collect()
}

/// Text with no right-to-left character but wide characters on every line
/// (CJK, symbols), whose bytes FLTK looks at one step longer (T0226).
pub fn ltr_cjk(lines: usize) -> String {
    (0..lines)
        .map(|i| format!("{i}: 日本語のノート — プレゼンテーション資料 ★ Ελληνικά\n"))
        .collect()
}

/// docs/pr/scenarios/fixtures/rtl-mixed.txt, repeated to `copies` times
/// its 8 lines.
pub fn rtl_fixture(copies: usize) -> String {
    let one = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/docs/pr/scenarios/fixtures/rtl-mixed.txt"
    ))
    .expect("the RTL fixture");
    one.repeat(copies)
}
