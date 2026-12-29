//! T0235: random actions on the real main window, and rules that must hold
//! after each of them. The keys, clicks and drags are real X events; the menu
//! commands are the app's own Messages, handled by the code of `main.rs`'s loop
//! (`src/dispatch.rs`).
//!
//! After each action:
//! - STATUS: the status bar's line, column and selection are those of a plain
//!   count over the text;
//! - INSIDE: the cursor and the selection's ends are in the text, between two
//!   characters, and the text is made of whole characters;
//! - VIEW: after a move or an edit, the cursor is in the visible text area.
//!   Not after Zoom and Word Wrap, which are neither and with wrap off can
//!   leave it out of view (known);
//! - CLICK: a click at the cursor's place puts it back there, or at the other
//!   position that shares that place;
//! - ARROW: Left always goes left on screen, and Right right
//!   (`tests/support/caret.rs`);
//! - EDIT: Cut, Copy, Paste and Select All, by key or from the menu, do what
//!   their names say to the text and the selection;
//! - PANIC: no code panics, also in a callback, where fltk-rs drops the panic.
//!
//! At the end of a sequence, in each tab:
//! - UNDO: undoing everything gives the first text back, and REDO the last one;
//! - SAVE: saving then opening gives the same text.
//!
//! A sequence is made from its seed alone, before it runs, so it is the same
//! everywhere. A failure prints the seed and the actions, without those it does
//! not need. FERRISPAD_RANDOM_SEED gives the first seed. The long run, by hand
//! (on Linux, under a memory limit):
//!
//! ```bash
//! FERRISPAD_RANDOM_SEQUENCES=2000 FERRISPAD_GATES_CMD='nix develop -c cargo \
//!   test --test random_actions -- --ignored --nocapture' scripts/gates.sh
//! ```
//!
//! Needs a display, as `tests/zoom_wheel.rs`; X11 only. fltk-rs pins its "UI
//! thread" to the first thread that creates a window: one test function runs,
//! the other is ignored.

#![cfg(target_os = "linux")]

#[allow(dead_code)] // the handlers of the messages this test never sends
#[path = "../src/dispatch.rs"]
mod dispatch;
mod support;

use std::cell::RefCell;
use std::io::Write;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

// `dispatch.rs` finds them at the root of its crate, as in `main.rs`.
use ferris_pad::{app, ui};

use app::domain::document::{DocumentId, TextVersion};
use app::domain::messages::Message;
use app::domain::settings::{AppSettings, TreePanelPosition};
use app::infrastructure::buffer::{buffer_text_no_leak, text_range_bytes_no_leak};
use app::services::bidi::level_runs;
use app::services::shortcut_registry::ShortcutRegistry;
use app::services::window_geometry::ScreenRect;
use app::state::AppState;
use fltk::prelude::*;
use fltk::text::PositionType;
use support::caret::{Arrow, arrow_problem, caret};
use support::composed::stops;
use support::random::Random;
use support::ui_layout::display_available;
use support::x11;
use ui::main_window::{LayoutWidgets, build_main_window};
use ui::status_bar::StatusInfo;
use unicode_bidi::{BidiClass, bidi_class};

/// Sequences in the gates: about 20 seconds on a free machine.
const SEQUENCES: u64 = 30;
/// In CI, which sets the variable CI: about as long.
const SEQUENCES_IN_CI: u64 = 100;
/// Actions in a sequence.
const ACTIONS: usize = 50;
/// Random lines in a line that is wider than the view.
const LONG_LINE: usize = 3;
/// Pixels between two places that count as one: some letters are as narrow.
const SAME_PLACE: i32 = 3;
/// Messages handled for one action: more means that they never end.
const MOST_MESSAGES: usize = 10_000;
/// Undos in a sequence: an action makes three at most, and more never end.
const MOST_UNDOS: usize = 4 * ACTIONS;
/// How long a failure may take to be made shorter.
const SHRINK_TIME: Duration = Duration::from_secs(60);

const UNDO: &str = "Ctrl+z";
const REDO: &str = "Ctrl+Shift+z";

/// The characters typed with a key of their own.
const TYPED: &[char] = &[
    'a', 'b', 'z', '1', '2', ' ', '.', '(', ')', '"', '/', 'é', 'ü', 'ا', 'ل', 'م', 'ح', 'ة', 'ש',
    'ל', 'ם', '٣', '،', '日', '😀', '\u{301}', '\u{5b7}', '\u{64e}',
];

/// Pasted alone, or added to a line.
const EMOJI: &[&str] = &["😀", "👍🏽", "🇮🇹", "👩\u{200d}💻", "✈\u{fe0f}"];

/// Everything a user does in a sequence. Places are in thousandths of the
/// text area.
#[derive(Debug, Clone, PartialEq)]
enum Action {
    Type(char),
    /// The text put on the clipboard, then Ctrl+V.
    Paste(String),
    /// A key with its modifiers, "Ctrl+Shift+Left".
    Key(String),
    Click(i32, i32),
    DoubleClick(i32, i32),
    ShiftClick(i32, i32),
    /// The button pressed at the first place and released at the second.
    Drag((i32, i32), (i32, i32)),
    /// A click where the cursor is.
    ClickCursor,
    MenuUndo,
    MenuRedo,
    MenuCut,
    MenuCopy,
    MenuPaste,
    MenuSelectAll,
    WordWrap,
}

/// The commands of the EDIT rule.
#[derive(Clone, Copy)]
enum Edit {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Sequence {
    /// The lines of the text in each of the two tabs, with their ends.
    texts: [Vec<String>; 2],
    actions: Vec<Action>,
}

/// The rule that does not hold, and how.
type Failure = (&'static str, String);

/// A position in the text, and its place when it is in view.
type Spot = (usize, Option<(i32, i32)>);

/// The text, the cursor and the selection.
type Whole = (String, usize, Option<(usize, usize)>);

fn one_of<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len())]
}

fn random_line(random: &mut Random) -> String {
    match random.below(6) {
        0 => String::new(),
        1 => "plain text, no more".to_string(),
        2 => random.line() + one_of(random, EMOJI),
        _ => random.line(),
    }
}

/// Lines made of `parts` random ones each.
fn random_text(random: &mut Random, parts: usize) -> Vec<String> {
    let line = |random: &mut Random| (0..parts).map(|_| random_line(random)).collect::<String>();
    let end = one_of(random, &["\n", "\r\n"]);
    let mut lines: Vec<String> = (0..random.below(16)).map(|_| line(random) + end).collect();
    if random.below(2) == 0 {
        lines.push(line(random));
    }
    lines
}

fn random_action(random: &mut Random) -> Action {
    let place = |random: &mut Random| (random.below(1000) as i32, random.below(1000) as i32);
    let key = |name: &str| Action::Key(name.to_string());
    match random.below(100) {
        0..=17 => Action::Type(one_of(random, TYPED)),
        18..=23 => Action::Paste(match random.below(4) {
            0 => one_of(random, EMOJI).to_string(),
            1 => random_text(random, 1).concat(),
            _ => random.line(),
        }),
        24..=34 => key(one_of(
            random,
            &["Return", "BackSpace", "BackSpace", "Delete", "Tab"],
        )),
        35..=59 => {
            let mut name = String::new();
            if random.below(3) == 0 {
                name.push_str("Shift+");
            }
            name.push_str(one_of(
                random,
                &[
                    "Left",
                    "Left",
                    "Right",
                    "Right",
                    "Up",
                    "Down",
                    "Home",
                    "End",
                    "Page_Up",
                    "Page_Down",
                    "Ctrl+Left",
                    "Ctrl+Right",
                    "Ctrl+Home",
                    "Ctrl+End",
                ],
            ));
            Action::Key(name)
        }
        60..=64 => {
            let (x, y) = place(random);
            Action::Click(x, y)
        }
        65..=66 => {
            let (x, y) = place(random);
            Action::DoubleClick(x, y)
        }
        67..=69 => {
            let (x, y) = place(random);
            Action::ShiftClick(x, y)
        }
        70..=73 => Action::Drag(place(random), place(random)),
        74..=78 => Action::ClickCursor,
        79..=85 => key(one_of(random, &[UNDO, UNDO, REDO])),
        86 => Action::MenuUndo,
        87 => Action::MenuRedo,
        88..=91 => match random.below(10) {
            0 => key("Ctrl+x"),
            1 => key("Ctrl+c"),
            2..=3 => key("Ctrl+v"),
            4 => key("Ctrl+a"),
            5 => Action::MenuCut,
            6 => Action::MenuCopy,
            7..=8 => Action::MenuPaste,
            _ => Action::MenuSelectAll,
        },
        92..=93 => key("Ctrl+Tab"),
        94..=96 => key(one_of(random, &["Ctrl+equal", "Ctrl+minus", "Ctrl+0"])),
        _ => Action::WordWrap,
    }
}

impl Sequence {
    fn new(seed: u64) -> Self {
        let mut random = Random::new(seed);
        // One in four starts with wrap off and long lines: the others almost
        // never scroll sideways.
        let sideways = seed.is_multiple_of(4);
        let parts = if sideways { LONG_LINE } else { 1 };
        let texts = [(); 2].map(|()| random_text(&mut random, parts));
        let mut actions: Vec<_> = (0..ACTIONS).map(|_| random_action(&mut random)).collect();
        if sideways {
            actions[0] = Action::WordWrap;
        }
        Self { texts, actions }
    }
}

/// The X key symbol of a key's name.
fn keysym(name: &str) -> u64 {
    match name {
        "Return" => 0xff0d,
        "BackSpace" => 0xff08,
        "Delete" => 0xffff,
        "Tab" => 0xff09,
        "Home" => 0xff50,
        "Left" => 0xff51,
        "Up" => 0xff52,
        "Right" => 0xff53,
        "Down" => 0xff54,
        "Page_Up" => 0xff55,
        "Page_Down" => 0xff56,
        "End" => 0xff57,
        "equal" => u64::from(b'='),
        "minus" => u64::from(b'-'),
        _ => {
            let mut chars = name.chars();
            let c = chars.next().filter(|_| chars.next().is_none());
            x11::keysym_of(c.unwrap_or_else(|| panic!("no key named {name:?}")))
        }
    }
}

fn arrow_of(name: &str) -> Option<Arrow> {
    let name = name.strip_prefix("Shift+").unwrap_or(name);
    match name {
        "Left" => Some(Arrow::Left),
        "Right" => Some(Arrow::Right),
        "Ctrl+Left" => Some(Arrow::WordLeft),
        "Ctrl+Right" => Some(Arrow::WordRight),
        _ => None,
    }
}

#[derive(Default)]
struct Shown {
    version: Option<TextVersion>,
    cursor: usize,
    selected: bool,
    /// The line of the cursor.
    line: usize,
    /// The view is scrolled sideways.
    sideways: bool,
}

fn edit_of(name: &str) -> Option<Edit> {
    match name {
        "Ctrl+x" => Some(Edit::Cut),
        "Ctrl+c" => Some(Edit::Copy),
        "Ctrl+v" => Some(Edit::Paste),
        "Ctrl+a" => Some(Edit::SelectAll),
        _ => None,
    }
}

/// Whether `action` can take the cursor to rows out of view in one step: a page
/// up or down, a paste of many lines, or the cursor of the other tab.
fn goes_far(action: &Action) -> bool {
    match action {
        Action::Paste(_) | Action::MenuPaste => true,
        Action::Key(name) => {
            let name = name.strip_prefix("Shift+").unwrap_or(name);
            ["Page_Up", "Page_Down", "Ctrl+v", "Ctrl+Tab"].contains(&name)
        }
        _ => false,
    }
}

/// The first panic since [`take_panic`], of any thread: fltk-rs catches and
/// drops the ones in its callbacks.
static PANIC: Mutex<Option<String>> = Mutex::new(None);
/// The sequence that runs, 0 for none.
static SEED: AtomicU64 = AtomicU64::new(0);
/// While a failure is made shorter its panics come by the hundred.
static SHRINKING: AtomicBool = AtomicBool::new(false);

fn take_panic() -> Option<String> {
    PANIC.lock().unwrap_or_else(|e| e.into_inner()).take()
}

fn panicked() -> bool {
    PANIC.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// To the terminal at once: the harness would keep it to itself until the end
/// of the test, which an abort or a hang never reaches.
fn say(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

fn record_panics() {
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let mut first = PANIC.lock().unwrap_or_else(|e| e.into_inner());
        first.get_or_insert_with(|| info.to_string());
        drop(first);
        if !SHRINKING.load(Ordering::Relaxed) {
            let seed = SEED.load(Ordering::Relaxed);
            if seed != 0 {
                say(&format!("a panic in seed {seed}: {info}"));
            }
            print(info);
        }
    }));
}

/// The app, built and run as `main.rs` does.
struct Rig {
    state: AppState,
    lw: LayoutWidgets,
    receiver: fltk::app::Receiver<Message>,
    window: u64,
    dir: PathBuf,
    /// Sequences run, for the names of their files.
    runs: usize,
    /// What there was after the last action.
    last: Shown,
    /// The tabs where Redo is stale ([`Rig::redo_is_stale`]).
    stale_redo: Vec<DocumentId>,
    /// What the clipboard holds.
    clip: String,
    /// What the sequence is doing, for a failure's message.
    step: String,
    actions: usize,
    /// Uses of Left and Right that the ARROW rule looked at.
    arrows: usize,
    /// Actions after which the view was scrolled sideways.
    sideways: usize,
}

impl Rig {
    fn new(dir: &Path) -> Self {
        let settings = AppSettings {
            tabs_enabled: true,
            font_size: 16,
            ..AppSettings::default()
        };
        fltk::app::set_scrollbar_size(12);
        fltk::app::set_visible_focus(false);
        // A press in the selection starts no drag of its text: until T0243, a
        // press beside a line can be taken for one.
        fltk::app::set_option(fltk::app::Option::DndText, false);
        let (sender, receiver) = fltk::app::channel::<Message>();
        let mut w = build_main_window(
            true,
            &sender,
            TreePanelPosition::default(),
            ScreenRect::new(0, 0, 640, 300),
        );
        let registry = ShortcutRegistry::from_settings(&settings.shortcut_overrides);
        ui::menu::build_menu(&mut w.menu, &sender, &settings, false, true, &registry);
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
        ui::editor_container::install_editor_handler(
            &mut state.editor,
            shared,
            state.new_line_ending.clone(),
            sender,
        );
        state.apply_settings(settings, false);
        w.wind.end();
        w.wind.show();
        ui::layout_shortcut::install(sender, &w.wind, &state.editor, &w.split_panel);
        state.rebuild_tab_bar();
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
        for _ in 0..40 {
            fltk::app::wait_for(0.01).unwrap(); // until the window is drawn
        }
        x11::add_keys(TYPED);
        let mut rig = Self {
            window: lw.wind.raw_handle() as u64,
            state,
            lw,
            receiver,
            dir: dir.to_path_buf(),
            runs: 0,
            last: Shown::default(),
            stale_redo: Vec::new(),
            clip: String::new(),
            step: String::new(),
            actions: 0,
            arrows: 0,
            sideways: 0,
        };
        let _ = rig.state.editor.take_focus();
        for c in TYPED {
            x11::key(rig.window, x11::keysym_of(*c), 0);
        }
        rig.settle();
        assert_eq!(rig.text(), TYPED.iter().collect::<String>(), "the keys");
        rig
    }

    /// The part of `main.rs`'s loop for the messages of this test.
    fn dispatch(&mut self, msg: Message) {
        self.state.note_dequeued(&msg);
        let (state, lw) = (&mut self.state, &mut self.lw);
        match msg {
            Message::FileSave => {
                dispatch::handle_file(msg, state);
            }
            Message::TabSwitch(_) | Message::TabClose(_) | Message::TabNext => {
                dispatch::handle_tab(msg, state, lw);
            }
            Message::EditUndo
            | Message::EditRedo
            | Message::EditCut
            | Message::EditCopy
            | Message::EditPaste
            | Message::SelectAll => dispatch::handle_edit(msg, state),
            Message::ToggleWordWrap | Message::Zoom(_) => dispatch::handle_view(msg, state, lw),
            Message::RunShortcut(_) => dispatch::handle_settings(msg, state, lw),
            Message::DirtyChanged(_) => dispatch::refresh_dirty_markers(state),
            Message::BufferModified { .. } => {
                dispatch::handle_highlight(msg, state);
                // The app waits 50 ms; a run that waits is not repeatable.
                dispatch::handle_highlight(Message::DoRehighlight, state);
            }
            Message::DoRehighlight | Message::ContinueHighlight | Message::DoTextChangeHook => {
                dispatch::handle_highlight(msg, state)
            }
            Message::DiagnosticsUpdate(_) | Message::DiagnosticsClear => {
                dispatch::handle_diagnostic(msg, state, lw);
            }
            Message::DeferredPluginHooks { .. } | Message::DeferredOpenCliFile(_) => {
                dispatch::handle_deferred(msg, state, lw, true);
            }
            Message::TreeViewHide(_) => dispatch::handle_tree_view(msg, state, lw),
            Message::ToastShow(..) | Message::ToastHide => dispatch::handle_toast(msg, lw),
            Message::MallocTrim => {}
            other => panic!("a message this test does not expect: {other:?}"),
        }
        dispatch::sync_start_page(state, lw);
        dispatch::sync_min_window_size(state, lw);
    }

    /// Runs the loop until every event sent and every message is handled, and
    /// the window is drawn.
    fn settle(&mut self) {
        let mut messages = 0;
        loop {
            x11::sync();
            fltk::app::check();
            let mut idle = true;
            while let Some(msg) = self.receiver.recv() {
                messages += 1;
                assert!(messages < MOST_MESSAGES, "the messages never end: {msg:?}");
                self.dispatch(msg);
                idle = false;
            }
            self.state.update_current_line_highlight();
            self.update_status_bar();
            if idle {
                return;
            }
        }
    }

    fn update_status_bar(&mut self) {
        let line_ending = self.state.line_ending_status();
        let reading_order = self.state.reading_order_status(&mut self.lw.split_panel);
        let doc = self.state.tab_manager.active_doc();
        self.lw.status_bar.update(
            &self.state.editor,
            doc.map(|d| d.text_version()),
            doc.and_then(|d| d.file_path.as_deref()),
            self.dir.to_str(),
            &StatusInfo {
                zoom_percent: self.state.view.zoom_percent,
                line_ending,
                encoding: doc.map(|d| d.disk_format().label()),
                reading_order,
            },
        );
    }

    fn send(&mut self, msg: Message) {
        self.dispatch(msg);
        self.settle();
    }

    fn press(&mut self, name: &str) {
        let mut state = 0;
        let mut key = name;
        while let Some((modifier, rest)) = key.split_once('+') {
            state |= match modifier {
                "Ctrl" => x11::CONTROL_MASK,
                "Shift" => x11::SHIFT_MASK,
                _ => panic!("no modifier named {modifier:?}"),
            };
            key = rest;
        }
        x11::key(self.window, keysym(key), state);
        self.settle();
    }

    fn text(&self) -> String {
        buffer_text_no_leak(&self.state.active_buffer())
    }

    /// Whether an edit left something to redo from before it: Redo is left out
    /// then.
    fn redo_is_stale(&self) -> bool {
        let id = self.state.tab_manager.active_id();
        self.stale_redo.iter().any(|&stale| Some(stale) == id)
    }

    fn cursor(&self) -> usize {
        self.state.editor.insert_position() as usize
    }

    /// The cursor's x and the top of its row; `None` when FLTK says that the
    /// row is not in view.
    fn place(&self, pos: usize) -> Option<(i32, i32)> {
        Some(self.state.editor.position_to_xy(pos as i32)).filter(|&at| at != (0, 0))
    }

    /// `pos` and its place, which scrolling does not change.
    fn spot(&self, pos: usize) -> Spot {
        let editor = &self.state.editor;
        let (sideways, down) = (editor.scroll_col(), editor.scroll_row() * self.row_height());
        (pos, self.place(pos).map(|(x, y)| (x + sideways, y + down)))
    }

    /// Where the editor shows text: left, top, right, bottom.
    fn text_area(&self) -> (i32, i32, i32, i32) {
        let editor = &self.state.editor;
        let (mut right, mut bottom) = (editor.x() + editor.w(), editor.y() + editor.h());
        let bars = editor.as_group().expect("the editor holds its scrollbars");
        for bar in (0..bars.children()).filter_map(|i| bars.child(i)) {
            if bar.visible() && bar.h() > bar.w() {
                right = right.min(bar.x());
            } else if bar.visible() {
                bottom = bottom.min(bar.y());
            }
        }
        let left = editor.x() + editor.linenumber_width();
        (left, editor.y(), right, bottom)
    }

    fn row_height(&self) -> i32 {
        fltk::draw::set_font(self.state.editor.text_font(), self.state.editor.text_size());
        fltk::draw::height()
    }

    /// Whether the row of `pos` is out of view, by three rows at most.
    fn just_out_of_view(&self, pos: usize) -> bool {
        let mut editor = self.state.editor.clone();
        let start = editor.line_start(pos as i32);
        let near = [
            editor.rewind_lines(start, 3),
            editor.skip_lines(start, 3, true),
        ];
        self.place(pos).is_none() && near.iter().any(|&at| self.place(at as usize).is_some())
    }

    /// The middle of the part of the cursor that is in view. The text area can
    /// cut the last row: after a click on it, and after some edits of wrapped
    /// text (known).
    fn cursor_in_view(&self) -> Result<(i32, i32), String> {
        let pos = self.cursor();
        let (x, y) = self
            .place(pos)
            .ok_or_else(|| format!("the row of the cursor, at {pos}, is out of view"))?;
        let (left, top, right, bottom) = self.text_area();
        let height = self.row_height();
        let seen = height.min(bottom - y);
        let text = self.text();
        let line = &text[line_of(&text, pos)];
        // The end of a line with right-to-left text, or with some emoji, can be
        // measured short, by an amount that depends on the fonts: known. Two rows'
        // heights are more than was seen.
        let short = if has_rtl(line) || wider_than_measured(line) {
            2 * height
        } else {
            0
        };
        let beside = !(left - short..=right + short).contains(&x);
        if !beside && y >= top && seen > 0 {
            Ok((x, y + seen / 2))
        } else {
            Err(format!(
                "the cursor, at {pos}, is at x {x}, y {y}..{}, out of {left}..{right}, {top}..{bottom}",
                y + height
            ))
        }
    }

    /// The pixel of a place in thousandths of the text area.
    fn pixel(&self, (x, y): (i32, i32)) -> (i32, i32) {
        let (left, top, right, bottom) = self.text_area();
        // FLTK keeps a few pixels around the text for itself.
        let (left, top, right, bottom) = (left + 5, top + 5, right - 5, bottom - 5);
        (
            left + (right - left) * x / 1000,
            top + (bottom - top) * y / 1000,
        )
    }

    fn act(&mut self, action: &Action) -> Result<(), Failure> {
        x11::pause();
        self.actions += 1;
        match action {
            Action::Type(c) => {
                x11::key(self.window, x11::keysym_of(*c), 0);
                self.settle();
            }
            Action::Paste(text) => {
                fltk::app::copy(text);
                self.clip.clone_from(text);
                self.edit(Edit::Paste, |rig| rig.press("Ctrl+v"))?;
            }
            Action::MenuCut => self.edit(Edit::Cut, |rig| rig.send(Message::EditCut))?,
            Action::MenuCopy => self.edit(Edit::Copy, |rig| rig.send(Message::EditCopy))?,
            Action::MenuPaste => self.edit(Edit::Paste, |rig| rig.send(Message::EditPaste))?,
            Action::MenuSelectAll => {
                self.edit(Edit::SelectAll, |rig| rig.send(Message::SelectAll))?;
            }
            Action::Key(name) if name == REDO && self.redo_is_stale() => return Ok(()),
            Action::MenuRedo if self.redo_is_stale() => return Ok(()),
            Action::Key(name) => match (arrow_of(name), edit_of(name)) {
                (Some(arrow), _) => self.press_arrow(name, arrow)?,
                (_, Some(edit)) => self.edit(edit, |rig| rig.press(name))?,
                _ => self.press(name),
            },
            Action::Click(x, y) => self.click((*x, *y), 1, 0),
            Action::DoubleClick(x, y) => self.click((*x, *y), 2, 0),
            Action::ShiftClick(x, y) => self.click((*x, *y), 1, x11::SHIFT_MASK),
            Action::Drag(from, to) => {
                x11::drag(self.window, self.pixel(*from), self.pixel(*to));
                x11::drop(self.window, self.pixel(*to));
                self.settle();
            }
            Action::ClickCursor => {
                let before = self.spot(self.cursor());
                let Ok((x, y)) = self.cursor_in_view() else {
                    return Ok(());
                };
                x11::click(self.window, x, y, 0);
                self.settle();
                self.inside()?;
                self.same_place(before, self.spot(self.cursor()), true)?;
            }
            // Undo and Redo of the menu can leave a selection that ends in the
            // wrong place: T0242.
            Action::MenuUndo | Action::MenuRedo => {
                self.state.active_buffer().unselect();
                self.send(match action {
                    Action::MenuUndo => Message::EditUndo,
                    _ => Message::EditRedo,
                });
            }
            Action::WordWrap => self.send(Message::ToggleWordWrap),
        }
        self.check(Some(action))
    }

    /// Does `edit` with `how`, and looks at what became of the text.
    fn edit(&mut self, edit: Edit, how: impl FnOnce(&mut Self)) -> Result<(), Failure> {
        let (text, pos, selection) = self.inside()?;
        let (start, end) = selection.unwrap_or((pos, pos));
        how(self);
        let (found, _, selected) = self.inside()?;
        let replaced = |by: &str| [&text[..start], by, &text[end..]].concat();
        let (expected, expected_selection) = match edit {
            Edit::Cut => (replaced(""), None),
            Edit::Copy => (text.clone(), selection),
            Edit::Paste => (replaced(&self.clip), None),
            Edit::SelectAll => (text.clone(), Some((0, text.len())).filter(|s| s.1 > 0)),
        };
        if matches!(edit, Edit::Cut | Edit::Copy) && start < end {
            self.clip = text[start..end].to_string();
        }
        same_text("EDIT", &found, &expected)?;
        if selected != expected_selection {
            let what = format!("selected {selected:?}, not {expected_selection:?}");
            return Err(("EDIT", what));
        }
        Ok(())
    }

    fn press_arrow(&mut self, name: &str, arrow: Arrow) -> Result<(), Failure> {
        // With Shift, a selection can first give the cursor its other end.
        let extends = name.starts_with("Shift+") && self.state.active_buffer().selected();
        let before = caret(&self.state.editor).filter(|_| !extends);
        self.press(name);
        let (text, ..) = self.inside()?;
        let (Some(before), Some(after)) = (before, caret(&self.state.editor)) else {
            return Ok(());
        };
        // The rule takes a joiner in Latin text for a character: known.
        let line = &text[line_of(&text, before.pos)];
        if line.contains('\u{200d}') && !has_rtl(line) {
            return Ok(());
        }
        // FLTK can cut a wrapped line in two directions in another place when it
        // scrolls: known. The cursor was in a row that is no more.
        if self.state.editor.line_start(before.pos as i32) as usize != before.row {
            return Ok(());
        }
        self.arrows += 1;
        arrow_problem(&self.state.editor, &text, false, arrow, before, after)
            .map_or(Ok(()), |what| Err(("ARROW", what)))
    }

    fn click(&mut self, at: (i32, i32), times: usize, state: u32) {
        let (x, y) = self.pixel(at);
        for _ in 0..times {
            x11::click(self.window, x, y, state);
        }
        self.settle();
    }

    /// The text, the cursor and the selection, or why they are not whole.
    fn inside(&self) -> Result<Whole, Failure> {
        let buffer = self.state.active_buffer();
        let text = String::from_utf8(text_range_bytes_no_leak(&buffer, 0, buffer.length()))
            .map_err(|e| ("INSIDE", format!("half a character in the text: {e}")))?;
        let pos = self.cursor();
        let selection = buffer
            .selection_position()
            .filter(|(start, end)| start != end)
            .map(|(start, end)| (start as usize, end as usize));
        let (start, end) = selection.unwrap_or((pos, pos));
        for at in [pos, start, end] {
            if !text.is_char_boundary(at) {
                return Err((
                    "INSIDE",
                    format!("{at} is not between two of the {} bytes", text.len()),
                ));
            }
        }
        Ok((text, pos, selection))
    }

    /// The rules that hold after `action`, or after opening the files.
    fn check(&mut self, action: Option<&Action>) -> Result<(), Failure> {
        let (text, pos, selection) = self.inside()?;

        let label = self.lw.status_bar.widget().label();
        let shown = label.find("Ln ").map_or("", |at| &label[at..]);
        let zoom = format!("    {}%", self.state.view.zoom_percent);
        let shown = shown.split(&zoom).next().unwrap_or("");
        let counted = counted(&text, pos, selection);
        if shown != counted {
            return Err(("STATUS", format!("{label:?}, not {counted:?}")));
        }

        let doc = self.state.tab_manager.active_doc();
        let now = Shown {
            version: doc.map(|d| d.text_version()),
            cursor: pos,
            selected: selection.is_some(),
            line: text[..pos].matches('\n').count(),
            sideways: self.state.editor.scroll_col() > 0,
        };
        let from_undo = matches!(action, Some(Action::MenuUndo | Action::MenuRedo))
            || matches!(action, Some(Action::Key(name)) if [UNDO, REDO].contains(&name.as_str()));
        if let (Some((id, edits)), Some((last_id, last_edits))) = (now.version, self.last.version) {
            if !self.state.active_buffer().can_redo() {
                self.stale_redo.retain(|&stale| stale != id);
            } else if id == last_id && edits != last_edits && !from_undo {
                self.stale_redo.push(id);
            }
        }
        let last = &self.last;
        let exempt = match action {
            // Undo and Redo of the menu leave the cursor and the view: T0242.
            Some(Action::MenuUndo | Action::MenuRedo) => true,
            // The Tab key does not scroll to the cursor: known.
            Some(Action::Key(name)) if name == "Tab" => true,
            // Scrolled sideways, these do not scroll to a cursor beside the
            // text area, at the end of a shorter line: known. A wrapped row
            // that is wider than measured scrolls sideways too.
            Some(Action::ShiftClick(..) | Action::Drag(..)) => {
                !self.state.view.word_wrap || now.sideways
            }
            Some(Action::Click(..) | Action::ClickCursor) => {
                last.selected && (!self.state.view.word_wrap || now.sideways)
            }
            // In wrapped text, these can stop a row short of the cursor: known.
            Some(Action::Key(name)) if [UNDO, REDO].contains(&name.as_str()) => {
                (self.state.view.word_wrap || last.sideways) && self.place(pos).is_none()
            }
            // Scrolled sideways, these can leave the cursor above, below or
            // beside the view, and in wrapped text up to three rows out of it:
            // known.
            Some(action) if goes_far(action) => {
                last.sideways && last.line != now.line
                    || self.state.view.word_wrap && self.just_out_of_view(pos)
            }
            _ => false,
        };
        self.sideways += usize::from(now.sideways);
        let changed = (last.version, last.cursor) != (now.version, now.cursor);
        self.last = now;
        if changed && !exempt {
            self.cursor_in_view().map_err(|what| ("VIEW", what))?;
        }
        if let Ok((x, y)) = self.cursor_in_view() {
            let editor = &self.state.editor;
            let found = editor.xy_to_position(x, y, PositionType::Cursor) as usize;
            self.same_place(self.spot(pos), self.spot(found), false)?;
        }
        Ok(())
    }

    /// A click at the first spot gave the second one: with the cursor there if
    /// it was `clicked`, or else only its position.
    fn same_place(&self, (from, a): Spot, (found, b): Spot, clicked: bool) -> Result<(), Failure> {
        let editor = &self.state.editor;
        // Rows cut again above them move two positions that share a row.
        let same_row = editor.line_start(from as i32) == editor.line_start(found as i32);
        let same = match (a, b) {
            (Some(a), Some(b)) => (a.1 == b.1 || same_row) && (a.0 - b.0).abs() <= SAME_PLACE,
            _ => false,
        };
        if from == found || same {
            return Ok(());
        }
        let text = self.text();
        // No click goes inside a composed character, or before a lone mark.
        let inside = composed_around(&text, from)
            .is_some_and(|ends| [ends.start, ends.end].contains(&found));
        let next = text[from..].chars().next();
        if inside || next.is_some_and(|c| bidi_class(c) == BidiClass::NSM) {
            return Ok(());
        }
        // FLTK draws a line itself when it has Arabic commas, digits or marks but
        // no letter, or a CR inside, and its widths of these do not add up.
        let line = line_of(&text, from);
        let content = &text[line.clone()];
        let content = match content.strip_suffix('\r') {
            Some(content) if line.end < text.len() => content, // a CRLF
            _ => content,
        };
        if content.contains('\r')
            || has_rtl(content) && level_runs(content, 0..content.len(), false).is_none()
        {
            return Ok(());
        }
        // At the edge of a run one position has two places, and only the cursor
        // knows which is its own. The end of a wrapped row makes runs of its own.
        let row_start = (editor.line_start(from as i32) as usize).clamp(line.start, from);
        let row_end = (editor.line_end(from as i32, false) as usize).clamp(from, line.end);
        let edge = |row: Range<usize>| {
            level_runs(&text[line.clone()], row, false).is_some_and(|runs| {
                runs.iter()
                    .flat_map(|run| [line.start + run.start, line.start + run.end])
                    .any(|at| at == from || at == found)
            })
        };
        let row = row_start - line.start..row_end - line.start;
        if !clicked && (edge(0..line.len()) || edge(row)) {
            return Ok(());
        }
        Err((
            "CLICK",
            format!("a click on the cursor, at {from} {a:?}, puts it at {found} {b:?}"),
        ))
    }

    /// The two tabs of `sequence`, opened from their files, and nothing else.
    fn open(&mut self, sequence: &Sequence) -> Vec<(DocumentId, PathBuf)> {
        self.runs += 1;
        let dir = self.dir.join(format!("run{}", self.runs));
        std::fs::create_dir_all(&dir).unwrap();
        let old: Vec<DocumentId> = self
            .state
            .tab_manager
            .documents()
            .iter()
            .map(|d| d.id)
            .collect();
        // A new tab takes the cursor of the last one (T0239), which can be
        // inside a character of the new text: it is at the start here.
        self.state.editor.set_insert_position(0);
        let mut opened = Vec::new();
        for (name, lines) in ["a.txt", "b.rs"].iter().zip(&sequence.texts) {
            let path = dir.join(name);
            std::fs::write(&path, lines.concat()).unwrap();
            opened.push((self.open_file(&path), path));
        }
        for id in old {
            if let Some(doc) = self.state.tab_manager.doc_by_id(id) {
                doc.mark_clean(); // or closing it asks
            }
            self.send(Message::TabClose(id));
        }
        self.press("Ctrl+0");
        if !self.state.view.word_wrap {
            self.send(Message::ToggleWordWrap);
        }
        fltk::app::copy("clip");
        self.clip = "clip".to_string();
        let _ = self.state.editor.take_focus();
        self.settle();
        self.last = Shown::default();
        opened
    }

    fn open_file(&mut self, path: &Path) -> DocumentId {
        self.send(Message::DeferredOpenCliFile(path.display().to_string()));
        let doc = self.state.tab_manager.active_doc().expect("an open file");
        assert_eq!(doc.file_path.as_deref(), path.to_str());
        doc.id
    }

    fn run(&mut self, sequence: &Sequence) -> Result<(), Failure> {
        self.step = "opening the files".to_string();
        let opened = self.open(sequence);
        self.check(None)?;
        for (i, action) in sequence.actions.iter().enumerate() {
            self.step = format!("after action {}", i + 1);
            self.act(action)?;
            if panicked() {
                return Ok(()); // in a callback: `failure` reports it
            }
        }
        for ((id, path), lines) in opened.into_iter().zip(&sequence.texts) {
            self.step = format!("at the end, {}", path.file_name().unwrap().display());
            self.send(Message::TabSwitch(id));
            self.finish(id, &path, &lines.concat())?;
            if panicked() {
                break;
            }
        }
        Ok(())
    }

    /// Runs `sequence` and says what broke. A panic comes before a rule that it
    /// broke too.
    fn failure(&mut self, sequence: &Sequence) -> Option<Failure> {
        let result = catch_unwind(AssertUnwindSafe(|| self.run(sequence)));
        let (rule, what) = match (take_panic(), result) {
            (Some(panic), _) => ("PANIC", panic),
            (None, Ok(result)) => result.err()?,
            (None, Err(_)) => ("PANIC", "with no message".to_string()),
        };
        Some((rule, format!("{}: {what}", self.step)))
    }

    /// The rules at the end of a sequence, for the tab that shows.
    fn finish(&mut self, id: DocumentId, path: &Path, first: &str) -> Result<(), Failure> {
        let last = self.text();
        let mut undone = 0;
        while self.state.active_buffer().get_can_undo() {
            if undone == MOST_UNDOS {
                return Err(("UNDO", format!("something to undo after {undone} times")));
            }
            self.press(UNDO);
            undone += 1;
        }
        same_text("UNDO", &self.text(), first)?;
        for _ in 0..undone {
            self.press(REDO);
        }
        same_text("REDO", &self.text(), &last)?;
        self.send(Message::FileSave);
        let doc = self.state.tab_manager.doc_by_id(id);
        if doc.is_none_or(|d| d.is_dirty()) {
            return Err(("SAVE", "the tab still has unsaved changes".to_string()));
        }
        self.send(Message::TabClose(id));
        self.open_file(path);
        same_text("SAVE", &self.text(), &last)
    }

    /// Whether a sequence of nothing breaks no rule.
    fn works(&mut self) -> bool {
        self.failure(&Sequence::default()).is_none()
    }

    /// `sequence`, that breaks `failure`'s rule, without the actions, lines and
    /// characters it does not need to break it. It stays as it is from the
    /// moment that a panic leaves the app broken: any other would fail too.
    fn shrink(&mut self, mut sequence: Sequence, mut failure: Failure) -> (Sequence, Failure) {
        let start = Instant::now();
        let mut works = failure.0 != "PANIC" || self.works();
        let mut fails = |shorter: &Sequence| {
            if !works || start.elapsed() > SHRINK_TIME {
                return false;
            }
            match self.failure(shorter) {
                Some(found) if found.0 == failure.0 => {
                    failure = found;
                    works = failure.0 != "PANIC" || self.works();
                    true
                }
                _ => false,
            }
        };
        loop {
            let before = sequence.clone();
            shorten(&mut sequence, &mut fails, |s, cut| {
                cut_items(&mut s.actions, cut)
            });
            for tab in 0..sequence.texts.len() {
                shorten(&mut sequence, &mut fails, |s, cut| {
                    cut_items(&mut s.texts[tab], cut)
                });
                for line in 0..sequence.texts[tab].len() {
                    shorten(&mut sequence, &mut fails, |s, cut| {
                        cut_chars(&mut s.texts[tab][line], cut)
                    });
                }
            }
            for i in 0..sequence.actions.len() {
                shorten(&mut sequence, &mut fails, |s, cut| {
                    match &mut s.actions[i] {
                        Action::Paste(text) => cut_chars(text, cut),
                        _ => false,
                    }
                });
            }
            if sequence == before {
                return (sequence, failure);
            }
        }
    }
}

/// Leaves out of `sequence` what `cut` takes away, in pieces that get smaller,
/// as long as it still `fails`. `cut` says whether there was anything at that
/// place.
fn shorten(
    sequence: &mut Sequence,
    fails: &mut impl FnMut(&Sequence) -> bool,
    cut: impl Fn(&mut Sequence, Range<usize>) -> bool,
) {
    for size in [32, 16, 8, 4, 2, 1] {
        let mut at = 0;
        loop {
            let mut shorter = sequence.clone();
            if !cut(&mut shorter, at..at + size) {
                break;
            }
            if fails(&shorter) {
                *sequence = shorter;
            } else {
                at += size;
            }
        }
    }
}

fn cut_items<T>(items: &mut Vec<T>, cut: Range<usize>) -> bool {
    let end = cut.end.min(items.len());
    cut.start < end && items.drain(cut.start..end).count() > 0
}

fn cut_chars(text: &mut String, cut: Range<usize>) -> bool {
    let mut chars: Vec<char> = text.chars().collect();
    let any = cut_items(&mut chars, cut);
    *text = chars.into_iter().collect();
    any
}

/// What the status bar has to say, counted one character after the other.
fn counted(text: &str, pos: usize, selection: Option<(usize, usize)>) -> String {
    let (mut line, mut column) = (1, 1);
    for c in text[..pos].chars() {
        column += 1;
        if c == '\n' {
            (line, column) = (line + 1, 1);
        }
    }
    let position = format!("Ln {line}, Col {column}");
    let Some((start, end)) = selection else {
        return position;
    };
    let selected = &text[start..end];
    match selected.matches('\n').count() {
        0 => format!("{position}    {} chars selected", selected.chars().count()),
        ends => format!("{position}    {} lines selected", ends + 1),
    }
}

/// The line of `pos` in `text`, without its end.
fn line_of(text: &str, pos: usize) -> Range<usize> {
    let start = text[..pos].rfind('\n').map_or(0, |i| i + 1);
    let end = text[pos..].find('\n').map_or(text.len(), |i| pos + i);
    start..end
}

/// The composed character that `pos` is inside of, not at an end.
fn composed_around(text: &str, pos: usize) -> Option<Range<usize>> {
    let line = line_of(text, pos);
    let mut stops = stops(&text[line.clone()], 0..line.len());
    stops.push(line.len());
    let next = stops.partition_point(|&at| line.start + at < pos);
    (next > 0 && line.start + stops[next] != pos)
        .then(|| line.start + stops[next - 1]..line.start + stops[next])
}

fn has_rtl(line: &str) -> bool {
    line.contains(|c| matches!(c, '\u{590}'..='\u{8ff}'))
}

/// Whether `line` holds what FLTK can draw wider than it measures it to wrap
/// and to scroll: a character with a variation selector, a joiner or a skin
/// tone. The end of such a line can be out of view: known.
fn wider_than_measured(line: &str) -> bool {
    line.contains(|c| matches!(c, '\u{fe0f}' | '\u{200d}' | '\u{1f3fb}'..='\u{1f3ff}'))
}

fn same_text(rule: &'static str, found: &str, expected: &str) -> Result<(), Failure> {
    if found == expected {
        return Ok(());
    }
    Err((rule, format!("the text is {found:?}, not {expected:?}")))
}

fn report(seed: u64, sequence: &Sequence, (rule, what): &Failure) -> String {
    let mut report = format!("{rule}, seed {seed}: {what}\n");
    for (name, lines) in ["a.txt", "b.rs"].iter().zip(&sequence.texts) {
        report.push_str(&format!("  {name}: {:?}\n", lines.concat()));
    }
    for (i, action) in sequence.actions.iter().enumerate() {
        report.push_str(&format!("  {}. {action:?}\n", i + 1));
    }
    report
}

fn number_from(variable: &str, otherwise: u64) -> u64 {
    std::env::var(variable).map_or(otherwise, |n| n.parse().expect("a number"))
}

/// Runs `sequences` of them; the first `failures` that fail are made shorter
/// and reported.
fn random_actions(sequences: u64, failures: usize) {
    let root = tempfile::tempdir().unwrap();
    // SAFETY: set before this test creates any thread or reads the
    // environment elsewhere; this binary runs a single test function. Keeps
    // AppState (themes, plugins, session, settings) away from the user's
    // real dirs.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
        // No input method of the caller's desktop: the keys type by themselves.
        std::env::set_var("XMODIFIERS", "@im=none");
    }
    if !display_available() {
        return;
    }
    record_panics();
    let mut rig = Rig::new(root.path());
    let panic = take_panic();
    assert!(panic.is_none(), "while the app starts: {}", panic.unwrap());
    let first = number_from("FERRISPAD_RANDOM_SEED", 1);
    let start = Instant::now();
    let mut reports = Vec::new();
    for seed in first..first + sequences {
        SEED.store(seed, Ordering::Relaxed);
        eprintln!("seed {seed}"); // the last one, when FLTK crashes
        let sequence = Sequence::new(seed);
        if let Some(failure) = rig.failure(&sequence) {
            say(&report(seed, &sequence, &failure));
            say("Making it shorter:\n");
            SHRINKING.store(true, Ordering::Relaxed);
            let (sequence, failure) = rig.shrink(sequence, failure);
            let works = rig.works();
            SHRINKING.store(false, Ordering::Relaxed);
            let report = report(seed, &sequence, &failure);
            eprintln!("{report}");
            reports.push(report);
            if reports.len() == failures || !works {
                break; // or every one after it would fail
            }
        }
    }
    SEED.store(0, Ordering::Relaxed);
    eprintln!(
        "RANDOM ACTIONS: {} actions in {} runs, {} by Left and Right, {} scrolled sideways, {:?}",
        rig.actions,
        rig.runs,
        rig.arrows,
        rig.sideways,
        start.elapsed()
    );
    assert!(reports.is_empty(), "{}", reports.join("\n"));
}

#[test]
fn rules_hold_after_random_actions() {
    let ci = std::env::var_os("CI").is_some_and(|ci| !ci.is_empty());
    random_actions(if ci { SEQUENCES_IN_CI } else { SEQUENCES }, 1);
}

/// For long runs by hand: FERRISPAD_RANDOM_SEQUENCES says how many.
#[test]
#[ignore = "takes as long as it is asked to"]
fn rules_hold_after_many_random_actions() {
    random_actions(number_from("FERRISPAD_RANDOM_SEQUENCES", 1000), 20);
}
