use crate::ui::color::fltk_rgb;
#[cfg(not(target_os = "macos"))]
use fltk::image::PngImage;
use fltk::{
    app::Sender,
    enums::{CallbackReason, Color},
    frame::Frame,
    group::Flex,
    menu::MenuBar,
    prelude::*,
    window::Window,
};

use super::diagnostic_panel::DiagnosticPanel;
use super::editor_container::EditorContainer;
use super::split_panel::SplitPanel;
use super::start_page::StartPage;
use super::status_bar::{STATUS_BAR_HEIGHT, STATUS_BAR_MIN_WIDTH, StatusBar};
use super::tab_bar::{TabBar, bar_height};
use super::terminal_panel::TerminalPanel;
use super::theme::Themeable;
use super::toast::Toast;
use super::tree_panel::TreePanel;
use crate::app::Message;
use crate::app::domain::settings::TreePanelPosition;
use crate::app::services::window_geometry::{ScreenRect, WindowGeometryTracker};
use std::cell::RefCell;
use std::rc::Rc;

/// Subset of MainWidgets used during the dispatch loop.
/// Created after `editor_container` and `tab_bar` are moved into AppState.
pub struct LayoutWidgets {
    pub wind: Window,
    pub flex: Flex,
    pub split_panel: SplitPanel,
    pub diagnostic_panel: DiagnosticPanel,
    pub tree_panel: TreePanel,
    pub terminal_panel: TerminalPanel,
    pub toast: Toast,
    pub status_bar: StatusBar,
    pub content_row: Flex,
    pub right_col: Option<Flex>,
    pub tree_position: TreePanelPosition,
    pub start_page: StartPage,
    /// Column flex holding tab_bar + editor (Left/Right tree positions).
    /// None for Bottom position (editor is in content_row directly).
    pub editor_col: Option<Flex>,
    /// The editor's minimum window size last applied (T0143); `None` while
    /// the start page sets its own.
    pub editor_min_size: Option<(i32, i32)>,
    /// The menu bar's natural width, the floor of both minimum sizes
    /// (T0146), measured again only when the menus change (T0147).
    pub menu_width: crate::ui::menu::MenuWidthCache,
}

impl LayoutWidgets {
    /// Every panel whose colors follow the app theme, for a theme change to
    /// iterate. The destructure is exhaustive on purpose: a new field fails to
    /// compile here until it is either listed or marked as not themed.
    pub fn themeable_panels(&mut self) -> [&mut dyn Themeable; 6] {
        let LayoutWidgets {
            split_panel,
            diagnostic_panel,
            tree_panel,
            terminal_panel,
            toast,
            status_bar,
            // Not themed by a theme change: layout containers, plus the start
            // page, which `sync_start_page` rebuilds when the theme bg moves.
            wind: _,
            flex: _,
            content_row: _,
            right_col: _,
            tree_position: _,
            start_page: _,
            editor_col: _,
            editor_min_size: _,
            menu_width: _,
        } = self;
        [
            tree_panel,
            split_panel,
            terminal_panel,
            diagnostic_panel,
            status_bar,
            toast,
        ]
    }
}

/// The size of what fills the editor's place in its column (T0150): the
/// editor, plus a diff tab (a split view in tab mode) shown over it. The
/// split then takes the column and leaves the editor at 0 px, which is not
/// a collapsed editor: the split is the content, not chrome around it. A
/// docked split stays chrome, as the terminal and the tree are (T0143).
/// The width is the editor's: the split spans the same column. "Shown" is
/// the container's own visibility, not `SplitPanel::is_visible`: a diff
/// tab parked behind a normal tab (`TabSwitch`) has its container hidden
/// directly, and a hidden Flex child keeps its last height.
pub fn editor_slot(editor: &impl WidgetExt, split: &SplitPanel) -> (i32, i32) {
    let over = if split.is_tab_mode() && split.widget().visible() {
        split.widget().h()
    } else {
        0
    };
    (editor.w(), editor.h() + over)
}

/// The fewest text lines the editor keeps in view at the minimum window
/// height (T0143).
const MIN_TEXT_LINES: i32 = 3;

/// The main window's minimum size while the editor shows (T0143). Wide
/// enough for the tab bar's minimum (`TabBar::min_width`, when tabs are on)
/// and the status bar's, plus whatever the window holds beside the editor
/// column (tree panel, terminal, dividers), and never narrower than
/// `menu_w`, the menu bar's natural width (`menu::menu_bar_min_width`,
/// T0146): the menu bar spans the whole window. Tall enough for
/// `MIN_TEXT_LINES` lines at `text_size` plus whatever it holds above and
/// below (menu, tab bar, docked panels, status bar). Measured from the
/// current layout, so it follows the side panels as they open and close:
/// `slot` is the size of what fills the editor's place (`editor_slot`), and
/// the rest of the window is the chrome around it (T0150).
pub fn editor_min_size(
    wind: &Window,
    slot: (i32, i32),
    tab_bar: Option<&TabBar>,
    text_size: i32,
    menu_w: i32,
) -> (i32, i32) {
    let content_w = tab_bar
        .map_or(0, TabBar::min_width)
        .max(STATUS_BAR_MIN_WIDTH);
    let chrome_w = (wind.w() - slot.0).max(0);
    let chrome_h = (wind.h() - slot.1).max(0);
    let line_h = text_size.max(6) + 6;
    (
        (content_w + chrome_w).max(menu_w),
        chrome_h + MIN_TEXT_LINES * line_h,
    )
}

/// `min`, but never larger than the screen's work area `work` (width,
/// height): a minimum the screen cannot hold would push the window off it.
pub fn clamp_to_work_area(min: (i32, i32), work: (i32, i32)) -> (i32, i32) {
    (min.0.min(work.0.max(1)), min.1.min(work.1.max(1)))
}

/// The work area (width, height) of the screen the window `w` is on, by
/// its centre (T0143; the start page uses it too, T0147).
pub fn work_area_of(w: &(impl WidgetExt + ?Sized)) -> (i32, i32) {
    let screen = fltk::app::screen_num(w.x() + w.w() / 2, w.y() + w.h() / 2);
    let (_, _, work_w, work_h) = fltk::app::screen_work_area(screen);
    (work_w, work_h)
}

/// Make `min` the window's minimum size, clamped to the work area of the
/// screen the window is on, and grow the window if it is smaller. Does
/// nothing when that is what `applied` says is already set, so it can run on
/// every loop iteration (T0143).
pub fn apply_min_size(wind: &mut Window, applied: &mut Option<(i32, i32)>, min: (i32, i32)) {
    let min = clamp_to_work_area(min, work_area_of(wind));
    if *applied == Some(min) {
        return;
    }
    *applied = Some(min);
    wind.size_range(min.0, min.1, 0, 0);
    if wind.w() < min.0 || wind.h() < min.1 {
        wind.resize(wind.x(), wind.y(), wind.w().max(min.0), wind.h().max(min.1));
    }
}

/// Resolve the parent Flex that owns the split panel.
/// For Left/Right tree positions it's right_col; for Bottom it's the outer flex.
///
/// This is a macro rather than a method to avoid borrowing the whole `LayoutWidgets`
/// struct, which would conflict with simultaneous borrows of `split_panel` and other fields.
#[macro_export]
macro_rules! split_parent {
    ($lw:expr) => {
        $lw.right_col
            .as_mut()
            .map(|rc| rc as &mut fltk::group::Flex)
            .unwrap_or(&mut $lw.flex)
    };
}

pub struct MainWidgets {
    pub wind: Window,
    pub flex: Flex,
    pub menu: MenuBar,
    pub tab_bar: Option<TabBar>,
    pub toast: Toast,
    pub update_banner_frame: Frame,
    pub editor_container: EditorContainer,
    pub split_panel: SplitPanel,
    pub diagnostic_panel: DiagnosticPanel,
    pub tree_panel: TreePanel,
    pub terminal_panel: TerminalPanel,
    pub status_bar: StatusBar,
    /// Inner row flex for left/right tree panel positioning
    pub content_row: Flex,
    /// Column flex holding editor + split panel (for Left/Right tree positions)
    pub right_col: Option<Flex>,
    /// Current tree panel position setting
    pub tree_position: TreePanelPosition,
    pub start_page: StartPage,
    /// Column flex holding tab_bar + editor (Left/Right tree positions)
    pub editor_col: Option<Flex>,
}

/// What the main window's callback does for a given FLTK callback reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MainWindowAction {
    /// Ask to quit through the normal path (`Message::WindowClose` →
    /// `file_quit()`, which prompts for unsaved changes). Never hides.
    RequestQuit,
    /// Do nothing.
    Ignore,
    /// FLTK's default: hide the window.
    Hide,
}

/// The main window's callback decision.
/// - `Closed`: title-bar ×, Alt+F4, the taskbar / window-manager close.
///   FLTK delivers `FL_CLOSE` only to the callback (`Fl.cxx`,
///   `do_callback(FL_REASON_CLOSED)`), never to `handle()`, so this is the one
///   place a window close can reach the unsaved-changes prompt.
/// - `Cancelled`: an unhandled Escape press; that must never close the editor.
fn main_window_callback_action(reason: CallbackReason) -> MainWindowAction {
    match reason {
        CallbackReason::Closed => MainWindowAction::RequestQuit,
        CallbackReason::Cancelled => MainWindowAction::Ignore,
        _ => MainWindowAction::Hide,
    }
}

/// Work areas of every connected screen, in FLTK units.
pub fn screen_work_areas() -> Vec<ScreenRect> {
    (0..fltk::app::screen_count())
        .map(|n| {
            let (x, y, w, h) = fltk::app::screen_work_area(n);
            ScreenRect::new(x, y, w, h)
        })
        .collect()
}

fn window_rect(wind: &Window) -> ScreenRect {
    ScreenRect::new(wind.x(), wind.y(), wind.w(), wind.h())
}

/// Record the window's normal rect on every resize/move (event-driven; writes
/// nothing to disk). FLTK hides an iconified window, so `visible()` is false
/// while minimized.
pub fn install_geometry_tracking(wind: &mut Window, tracker: Rc<RefCell<WindowGeometryTracker>>) {
    wind.resize_callback(move |w, x, y, width, height| {
        if let Ok(mut t) = tracker.try_borrow_mut() {
            t.record_resize(
                w.visible(),
                w.maximize_active(),
                ScreenRect::new(x, y, width, height),
            );
        }
    });
}

/// What `bring_to_front` achieved (T0136).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    /// Shown and raised as the platform allows (X11, Wayland, macOS).
    Shown,
    /// Windows: the foreground, active window, with the keyboard focus.
    Activated,
    /// Windows refused the foreground: the taskbar button flashes until the
    /// user picks the window, which stays where it was.
    Flashed,
}

/// Show the main window after a later launch forwarded its files here
/// (T0134, T0136). `show()` maps a minimized window again and raises it on
/// X11 (a Wayland compositor decides for itself, and may only highlight
/// it). On Windows the window is activated with the keyboard focus, or,
/// when Windows refuses, its taskbar button flashes (`windows_raise`).
pub fn bring_to_front(wind: &mut Window) -> Raised {
    #[cfg(target_os = "windows")]
    if wind.shown() {
        // Not `show()`: on a shown window FLTK's Windows driver calls
        // `BringWindowToTop`, which puts the window on top even when the
        // foreground is refused, leaving it there inactive (no active
        // window, no focus: typed keys go nowhere). Found in the winvm VM,
        // 2026-11-30, with a file typed into cmd in Windows Terminal.
        let hwnd = windows::Win32::Foundation::HWND(wind.raw_handle());
        return windows_raise::activate(hwnd);
    }
    wind.show();
    Raised::Shown
}

/// Windows' foreground rules for a forwarded open (T0136).
///
/// A process may take the foreground only if it is allowed to: the launch
/// that forwarded the files passes its right on with
/// `AllowSetForegroundWindow`, but it has that right only when it is the
/// foreground process or was started by it. From Explorer it is; from cmd
/// in Windows Terminal it is not (the terminal is the foreground process),
/// so the grant does nothing and `SetForegroundWindow` is refused.
#[cfg(target_os = "windows")]
mod windows_raise {
    use super::Raised;
    use windows::Win32::Foundation::{BOOL, HWND};
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetActiveWindow, GetFocus, SetActiveWindow, SetFocus,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        FLASHW_ALL, FLASHW_TIMERNOFG, FLASHWINFO, FlashWindowEx, GetForegroundWindow,
        GetWindowThreadProcessId, IsChild, IsHungAppWindow, IsIconic, SW_RESTORE,
        SetForegroundWindow, ShowWindow,
    };

    /// Activate `hwnd`, the main window, as a click on it would.
    pub fn activate(hwnd: HWND) -> Raised {
        // 1. The documented way: allowed when the launch passed its
        //    foreground right on (opened from Explorer, a shortcut, or a
        //    console that is itself the foreground process).
        if try_foreground(hwnd) {
            return Raised::Activated;
        }
        // 2. Last resort, only after the documented call failed: share the
        //    foreground thread's input state for the duration of the call
        //    (AttachThreadInput), so the foreground passes as from that
        //    thread; detached at once. Attached threads share their active
        //    and focus windows (AttachThreadInput's documentation). Meant for
        //    a file typed into cmd in Windows Terminal; Raymond Chen warns
        //    against keeping threads attached, so it lasts one call.
        //    Never with a hung foreground window: while attached,
        //    SetActiveWindow and SetFocus send WM_ACTIVATE and WM_KILLFOCUS
        //    to its thread synchronously, and a hung thread would freeze ours.
        // SAFETY: plain queries on window handles and thread ids.
        let (ours, fg_thread, fg_hung) = unsafe {
            let fg = GetForegroundWindow();
            (
                GetCurrentThreadId(),
                GetWindowThreadProcessId(fg, None),
                !fg.is_invalid() && IsHungAppWindow(fg).as_bool(),
            )
        };
        // `_attached` lives to the end of the `if`: try_foreground runs
        // attached, and the guard detaches on the way out.
        if fg_thread != 0
            && fg_thread != ours
            && !fg_hung
            && let Some(_attached) = Attached::new(ours, fg_thread)
            && try_foreground(hwnd)
        {
            return Raised::Activated;
        }
        // 3. Refused: flash the taskbar button until the user picks the
        //    window; a minimized window stays minimized, a shown one stays
        //    in its place. Never on top but inactive.
        let info = FLASHWINFO {
            cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
            hwnd,
            dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG,
            uCount: 0,
            dwTimeout: 0,
        };
        // SAFETY: `info` is a valid FLASHWINFO with its size set.
        let _ = unsafe { FlashWindowEx(&info) };
        eprintln!("[single-instance] Windows refused the foreground: the taskbar button flashes");
        Raised::Flashed
    }

    /// Two threads' input attached (`AttachThreadInput`), detached when
    /// dropped, on every path out of the scope that holds it.
    struct Attached {
        ours: u32,
        other: u32,
    }

    impl Attached {
        fn new(ours: u32, other: u32) -> Option<Self> {
            // SAFETY: thread ids only; failure is the return value.
            let ok = unsafe { AttachThreadInput(ours, other, BOOL::from(true)) }.as_bool();
            // Not `then_some`: it would build (and drop, so detach) a guard
            // for a failed attach.
            if ok { Some(Self { ours, other }) } else { None }
        }
    }

    impl Drop for Attached {
        fn drop(&mut self) {
            // SAFETY: thread ids only; a failed detach leaves nothing to do.
            let _ = unsafe { AttachThreadInput(self.ours, self.other, BOOL::from(false)) };
        }
    }

    /// Bring `hwnd` to the foreground, restore it if minimized, and give it
    /// the keyboard focus. True only when it ended up active with the
    /// focus, as after a click.
    fn try_foreground(hwnd: HWND) -> bool {
        // SAFETY: calls on a valid window handle; failures are reported in
        // the return values, and the last line checks the outcome.
        unsafe {
            if !SetForegroundWindow(hwnd).as_bool() || GetForegroundWindow() != hwnd {
                return false;
            }
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            // The foreground window with no active window is what the
            // VM showed: activate it in its own thread, then focus it.
            if GetActiveWindow() != hwnd {
                let _ = SetActiveWindow(hwnd);
            }
            if !has_focus(hwnd) {
                let _ = SetFocus(hwnd);
            }
            GetActiveWindow() == hwnd && has_focus(hwnd)
        }
    }

    /// Whether the keyboard focus is `hwnd` or a window inside it.
    fn has_focus(hwnd: HWND) -> bool {
        // SAFETY: plain queries on window handles.
        unsafe {
            let focus = GetFocus();
            focus == hwnd || (!focus.is_invalid() && IsChild(hwnd, focus).as_bool())
        }
    }
}

/// Whether FLTK runs its Wayland backend. Exact (asks FLTK), but only valid
/// once the display is open, i.e. after the first `show()`.
pub fn using_wayland() -> bool {
    // SAFETY: plain query with no arguments; returns whether FLTK's Wayland
    // display connection exists (always 0 on non-Wayland builds).
    unsafe { fltk_sys::fl::Fl_using_wayland() != 0 }
}

/// Snapshot the window state for the close-time save. Must run while the
/// window is still shown: after `hide()` it would look minimized. Called by
/// the `FileQuit | WindowClose` dispatch before the unsaved-changes prompt.
pub fn capture_close_geometry(wind: &Window, tracker: &RefCell<WindowGeometryTracker>) {
    if let Ok(mut t) = tracker.try_borrow_mut() {
        t.capture_close(wind.visible(), wind.maximize_active(), window_rect(wind));
    }
}

pub fn build_main_window(
    tabs_enabled: bool,
    sender: &Sender<Message>,
    tree_position: TreePanelPosition,
    rect: ScreenRect,
) -> MainWidgets {
    let title = if cfg!(target_os = "windows") {
        "Untitled - FerrisPad"
    } else {
        "Untitled - \u{1f980} FerrisPad"
    };
    let mut wind = Window::new(rect.x, rect.y, rect.w, rect.h, title);
    wind.set_xclass("FerrisPad");
    // FLTK runs a window's callback when an Escape press reaches it unhandled,
    // and the default callback hides the window: for the main window that hides
    // or quits the editor. Keep the default for every other reason.
    // Only send the message: do not set `program_should_quit` here. The
    // unsaved-changes prompt runs in `run_dialog_with`, which hides any dialog
    // as soon as that flag is set, so the prompt would vanish unanswered.
    let close_sender = *sender;
    wind.set_callback(
        move |w| match main_window_callback_action(fltk::app::callback_reason()) {
            MainWindowAction::RequestQuit => close_sender.send(Message::WindowClose),
            MainWindowAction::Ignore => {}
            MainWindowAction::Hide => w.hide(),
        },
    );

    // Load and set the crab icon (title bar on Linux/Windows).
    // macOS uses the .app bundle icon instead.
    // Use the pre-rendered 32x32 icon to avoid decompressing the 1024x1024 source.
    #[cfg(not(target_os = "macos"))]
    {
        let icon_data = include_bytes!("../../icons/hicolor/32x32/apps/ferrispad.png");
        if let Ok(icon) = PngImage::from_data(icon_data) {
            wind.set_icon(Some(icon));
        }
    }

    let mut flex = Flex::new(0, 0, rect.w, rect.h, None);
    flex.set_type(fltk::group::FlexType::Column);
    flex.set_margin(0);
    flex.set_pad(0);

    let menu = MenuBar::new(0, 0, 0, 30, "");
    flex.fixed(&menu, 30);

    // Toast notification bar (initially hidden, auto-hides after 4 seconds)
    let toast = Toast::new(*sender);
    flex.fixed(toast.widget(), 0);

    // Update notification banner (initially hidden)
    let mut update_banner_frame = Frame::default().with_size(0, 0);
    update_banner_frame.set_frame(fltk::enums::FrameType::FlatBox);
    update_banner_frame.set_color(fltk_rgb(255, 250, 205));
    update_banner_frame.set_label_color(Color::Black);
    update_banner_frame.set_label_size(13);
    update_banner_frame.hide();
    flex.fixed(&update_banner_frame, 0);

    // Content area layout depends on tree panel position:
    //
    // Left/Right: row flex with tree panel beside [tab_bar + editor] column
    //   content_row (row):
    //     [tree_panel]  [editor_col: tab_bar + editor]   (Left)
    //     [editor_col: tab_bar + editor]  [tree_panel]   (Right)
    //
    // Bottom: no row wrapper needed, tab_bar + editor + tree_panel all in outer column
    let mut content_row = Flex::default().row();
    content_row.set_margin(0);
    content_row.set_pad(0);
    let tree_panel;
    let terminal_panel;
    let tab_bar;
    let editor_container;
    let split_panel;
    let mut right_col;
    let start_page;
    let editor_col_out: Option<Flex>;

    match tree_position {
        TreePanelPosition::Left => {
            // Tree panel first in the row
            let mut tp = TreePanel::new(*sender);
            tp.hide();
            content_row.fixed(tp.widget(), 0);

            // Draggable divider (4px, hidden until tree panel is shown)
            tp.create_divider(*sender);
            content_row.fixed(tp.divider.as_ref().unwrap(), 0);

            // Right column: editor + split divider + split panel
            let mut rc = Flex::default().column();
            rc.set_margin(0);
            rc.set_pad(0);

            // Editor column: tab bar + start page + editor (takes remaining height)
            let mut editor_col = Flex::default().column();
            editor_col.set_margin(0);
            editor_col.set_pad(0);
            tab_bar = if tabs_enabled {
                let tb = TabBar::new(0, 0, 640, *sender);
                editor_col.fixed(&tb.widget, bar_height());
                Some(tb)
            } else {
                None
            };
            start_page = StartPage::new(); // hidden — Flex skips hidden children
            editor_container = EditorContainer::new(&editor_col);
            editor_col.end();
            editor_col_out = Some(editor_col);

            // Split divider BEFORE split panel so it appears above in column
            let split_div = SplitPanel::new_divider(*sender);
            rc.fixed(&split_div, 0);
            let mut sp = SplitPanel::new(*sender);
            sp.divider = Some(split_div);
            rc.fixed(sp.widget(), 0);

            rc.end();

            // Terminal panel divider + panel (right side, hidden until requested)
            let term_div = TerminalPanel::new_divider(*sender);
            content_row.fixed(&term_div, 0);
            let mut term = TerminalPanel::new(*sender);
            term.divider = Some(term_div);
            term.hide();
            content_row.fixed(term.widget(), 0);

            content_row.end();
            tree_panel = tp;
            terminal_panel = term;
            split_panel = sp;
            right_col = Some(rc);
        }
        TreePanelPosition::Right => {
            // Right column (left side here): editor + split divider + split panel
            let mut rc = Flex::default().column();
            rc.set_margin(0);
            rc.set_pad(0);

            // Editor column first
            let mut editor_col = Flex::default().column();
            editor_col.set_margin(0);
            editor_col.set_pad(0);
            tab_bar = if tabs_enabled {
                let tb = TabBar::new(0, 0, 640, *sender);
                editor_col.fixed(&tb.widget, bar_height());
                Some(tb)
            } else {
                None
            };
            start_page = StartPage::new(); // hidden — Flex skips hidden children
            editor_container = EditorContainer::new(&editor_col);
            editor_col.end();
            editor_col_out = Some(editor_col);

            // Split divider BEFORE split panel so it appears above in column
            let split_div = SplitPanel::new_divider(*sender);
            rc.fixed(&split_div, 0);
            let mut sp = SplitPanel::new(*sender);
            sp.divider = Some(split_div);
            rc.fixed(sp.widget(), 0);

            rc.end();

            // Terminal panel divider + panel (right side, hidden until requested)
            let term_div = TerminalPanel::new_divider(*sender);
            content_row.fixed(&term_div, 0);
            let mut term = TerminalPanel::new(*sender);
            term.divider = Some(term_div);
            term.hide();
            content_row.fixed(term.widget(), 0);

            // Draggable divider before tree panel (4px, hidden until tree panel is shown)
            let mut tp = TreePanel::new(*sender);
            tp.create_divider(*sender);
            content_row.fixed(tp.divider.as_ref().unwrap(), 0);

            // Tree panel after divider in the row
            tp.hide();
            content_row.fixed(tp.widget(), 0);

            content_row.end();
            tree_panel = tp;
            terminal_panel = term;
            split_panel = sp;
            right_col = Some(rc);
        }
        TreePanelPosition::Bottom => {
            // No tree panel in the row — just tab bar + start page + editor
            tab_bar = if tabs_enabled {
                let tb = TabBar::new(0, 0, 640, *sender);
                content_row.fixed(&tb.widget, bar_height());
                Some(tb)
            } else {
                None
            };
            start_page = StartPage::new(); // hidden — Flex skips hidden children
            editor_container = EditorContainer::new(&content_row);
            editor_col_out = None;

            // Terminal panel divider + panel (right side, hidden until requested)
            let term_div = TerminalPanel::new_divider(*sender);
            content_row.fixed(&term_div, 0);
            let mut term = TerminalPanel::new(*sender);
            term.divider = Some(term_div);
            term.hide();
            content_row.fixed(term.widget(), 0);

            content_row.end();

            // Tree panel in the outer column flex (below editor area)
            let mut tp = TreePanel::new(*sender);
            tp.hide();
            flex.fixed(tp.widget(), 0);
            tree_panel = tp;

            // Split divider BEFORE split panel so it appears above in column
            let split_div = SplitPanel::new_divider(*sender);
            flex.fixed(&split_div, 0);
            let mut sp = SplitPanel::new(*sender);
            sp.divider = Some(split_div);
            flex.fixed(sp.widget(), 0);
            split_panel = sp;
            terminal_panel = term;
            right_col = None;
        }
    }

    // A tab-mode split view follows its column's height during a live
    // resize, without a queued Message (T0142). The column is the one
    // `split_parent!` names.
    match right_col.as_mut() {
        Some(rc) => split_panel.follow_parent(rc),
        None => split_panel.follow_parent(&mut flex),
    }

    // Diagnostic panel (below everything, initially hidden)
    let mut diagnostic_panel = DiagnosticPanel::new(*sender);
    diagnostic_panel.hide();
    flex.fixed(diagnostic_panel.widget(), 0);

    // Status bar (bottom of window, always visible)
    let status_bar = StatusBar::new();
    flex.fixed(status_bar.widget(), STATUS_BAR_HEIGHT);

    flex.end();
    wind.resizable(&flex);
    // Lay the window out at its rect now (T0150). Flex sizes its children
    // only on a resize, and until then the editor and the start page are
    // 0 px: the first minimum-size reading took the whole window for the
    // chrome around them, and grew the window past its saved size.
    flex.layout();

    MainWidgets {
        wind,
        flex,
        menu,
        tab_bar,
        toast,
        update_banner_frame,
        editor_container,
        split_panel,
        diagnostic_panel,
        tree_panel,
        terminal_panel,
        status_bar,
        content_row,
        right_col,
        tree_position,
        start_page,
        editor_col: editor_col_out,
    }
}

/// FLTK checks that must run on the main thread (`tests/fltk_main_thread.rs`,
/// T0089); not public API.
#[doc(hidden)]
pub mod main_thread_checks {
    use super::*;
    #[cfg(unix)]
    use crate::app::plugins::widgets::terminal_view::TerminalViewRequest;
    use crate::ui::start_page::Columns;

    /// T0142: during a macOS live resize, Cocoa's tracking loop keeps
    /// `app::wait()` from returning, so no queued `Message` is handled until
    /// the mouse is released. A resize must therefore relay out the tab bar,
    /// the terminal and a tab-mode split by itself. This resizes the main
    /// window and never drains the channel nor runs the event loop.
    pub fn live_resize_relayouts_without_the_main_loop() {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let rect = ScreenRect::new(0, 0, 1200, 800);
        let mut w = build_main_window(true, &sender, TreePanelPosition::Left, rect);

        // The terminal, shown the way `TerminalViewShow` shows it.
        #[cfg(unix)]
        {
            let request = TerminalViewRequest {
                title: "t".into(),
                command: Some("/bin/cat".into()),
                args: vec![],
                working_dir: None,
                persistent: false,
            };
            w.terminal_panel.show_request(1, &request);
            let width = w.terminal_panel.current_width();
            w.content_row.fixed(w.terminal_panel.widget(), width);
            w.content_row.recalc();
            w.terminal_panel.handle_resize();
        }
        // A split view in tab mode, the way `DiffTabActivate` shows it.
        w.split_panel.set_tab_mode(true);
        w.split_panel.show_existing();
        let mut parent = w.right_col.clone().unwrap_or_else(|| w.flex.clone());
        parent.fixed(w.split_panel.widget(), parent.h() - bar_height());
        parent.recalc();

        #[cfg(unix)]
        let grid_before = w.terminal_panel.grid_size();
        let bar_before = w.tab_bar.as_ref().map(|b| b.layout_width());

        // The live resize: narrower and shorter, and nothing else.
        w.wind.resize(0, 0, 900, 600);

        let mut failures = Vec::new();
        if let Some(bar) = w.tab_bar.as_ref()
            && bar.layout_width() != bar.widget.w()
        {
            failures.push(format!(
                "tab bar laid out for {} px (before: {:?}), the widget is {} px",
                bar.layout_width(),
                bar_before,
                bar.widget.w()
            ));
        }
        #[cfg(unix)]
        if w.terminal_panel.grid_size() == grid_before {
            failures.push(format!(
                "terminal grid still {grid_before:?} after the window lost 200 px of height"
            ));
        }
        let want = parent.h() - bar_height();
        if w.split_panel.widget().h() != want {
            failures.push(format!(
                "tab-mode split is {} px tall, its parent leaves {want}",
                w.split_panel.widget().h()
            ));
        }
        w.terminal_panel.close();
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// T0143: the editor's minimum window size keeps the tab bar and the
    /// status bar at least as wide as they need, and grows with a side
    /// panel. A window squeezed below it is grown back to it.
    pub fn min_window_editor_size_fits_the_bars() {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let rect = ScreenRect::new(0, 0, 1200, 800);
        let mut w = build_main_window(true, &sender, TreePanelPosition::Left, rect);
        let editor = w.editor_container.editor().clone();
        let text_size = 14;
        let screen = fltk::app::screen_num(0, 0);
        let (_, _, work_w, work_h) = fltk::app::screen_work_area(screen);

        // The editor alone: squeezed far below its minimum, the window is
        // grown back, and there the tab bar, the status bar and three lines
        // fit.
        let alone = editor_min_size(
            &w.wind,
            editor_slot(&editor, &w.split_panel),
            w.tab_bar.as_ref(),
            text_size,
            0,
        );
        assert!(
            alone.0 <= work_w && alone.1 <= work_h,
            "the editor's minimum {alone:?} does not fit this {work_w}x{work_h} screen"
        );
        w.wind.resize(0, 0, 120, 100);
        let mut applied = None;
        apply_min_size(&mut w.wind, &mut applied, alone);
        assert_eq!(
            (w.wind.w(), w.wind.h()),
            alone,
            "the window is not at its minimum"
        );
        let bar = w.tab_bar.as_ref().expect("tabs on");
        assert!(
            bar.widget.w() >= bar.min_width(),
            "tab bar {} px at the minimum window, it needs {}",
            bar.widget.w(),
            bar.min_width()
        );
        assert!(
            w.status_bar.widget().w() >= STATUS_BAR_MIN_WIDTH,
            "status bar {} px at the minimum window, it needs {STATUS_BAR_MIN_WIDTH}",
            w.status_bar.widget().w()
        );
        assert!(
            editor.h() >= MIN_TEXT_LINES * (text_size + 6),
            "the editor shows fewer than {MIN_TEXT_LINES} lines: {} px",
            editor.h()
        );

        // A side panel: the terminal, shown the way `TerminalViewShow` does.
        #[cfg(unix)]
        {
            // Back to 1200x800, laid out, after a squeeze. The window comes
            // out of its build laid out already (T0150).
            let lay_out = |w: &mut MainWidgets| {
                w.wind.resize(0, 0, 1201, 800);
                w.wind.resize(0, 0, 1200, 800);
            };
            lay_out(&mut w);
            let request = TerminalViewRequest {
                title: "t".into(),
                command: Some("/bin/cat".into()),
                args: vec![],
                working_dir: None,
                persistent: false,
            };
            w.terminal_panel.show_request(1, &request);
            let width = w.terminal_panel.current_width();
            w.content_row.fixed(w.terminal_panel.widget(), width);
            w.content_row.recalc();
            lay_out(&mut w);
            let min = editor_min_size(
                &w.wind,
                editor_slot(&editor, &w.split_panel),
                w.tab_bar.as_ref(),
                text_size,
                0,
            );
            assert!(
                min.0 >= alone.0 + width,
                "the minimum {min:?} did not grow by the terminal ({alone:?} without it)"
            );

            // Squeezed until the editor collapses (narrower than the
            // terminal): the minimum read from that layout is the same, and
            // still grows the window, within the screen's work area.
            w.wind.resize(0, 0, 300, 200);
            assert!(
                editor.w() <= 0,
                "the editor did not collapse: {} px",
                editor.w()
            );
            let squeezed = editor_min_size(
                &w.wind,
                editor_slot(&editor, &w.split_panel),
                w.tab_bar.as_ref(),
                text_size,
                0,
            );
            assert_eq!(squeezed, min, "the minimum read from a collapsed editor");
            let want = clamp_to_work_area(min, (work_w, work_h));
            let mut applied = None;
            apply_min_size(&mut w.wind, &mut applied, squeezed);
            assert_eq!(
                (w.wind.w(), w.wind.h()),
                (want.0.max(300), want.1.max(200)),
                "not grown to the minimum {min:?} within the {work_w}x{work_h} work area"
            );
            w.terminal_panel.close();
        }

        // Never past the screen's work area, whatever the minimum.
        let mut huge = None;
        apply_min_size(&mut w.wind, &mut huge, (100_000, 100_000));
        assert!(
            w.wind.w() <= work_w && w.wind.h() <= work_h,
            "the window grew to {}x{}, past the {work_w}x{work_h} work area",
            w.wind.w(),
            w.wind.h()
        );
    }

    /// One launch as `main` runs it, up to the first loop turn's minimum
    /// sizes (T0150): build the window at `rect`, show it, then what
    /// `sync_start_page` does with no tab open yet, then what
    /// `sync_min_window_size` does once a tab shows the editor. Returns the
    /// window's size afterwards, the one the close would save.
    fn launch_at(rect: ScreenRect) -> (i32, i32) {
        use crate::app::AppSettings;
        use crate::app::services::shortcut_registry::ShortcutRegistry;
        use crate::ui::menu::{build_menu, menu_bar_min_width};

        let (sender, _receiver) = fltk::app::channel::<Message>();
        let top_level = crate::ui::dialogs::TopLevelScope::new();
        let mut w = build_main_window(true, &sender, TreePanelPosition::Left, rect);
        drop(top_level);
        build_menu(
            &mut w.menu,
            &sender,
            &AppSettings::default(),
            false,
            true,
            &ShortcutRegistry::from_settings(&Default::default()),
        );
        w.wind.end();
        w.wind.show();
        let menu_w = menu_bar_min_width(&w.menu);
        let mut editor = w.editor_container.editor().clone();
        let p = w
            .editor_col
            .clone()
            .unwrap_or_else(|| w.content_row.clone());

        // No tab yet: the start page, as `sync_start_page` shows it.
        editor.hide();
        if let Some(bar) = w.tab_bar.as_mut() {
            bar.widget.hide();
        }
        w.start_page.show(sender, (43, 48, 59), "default", &[]);
        p.layout();
        w.start_page.enforce_min_window_size(menu_w);

        // A tab opens: the editor, then the loop turn's minimum.
        w.start_page.hide();
        editor.show();
        if let Some(bar) = w.tab_bar.as_mut() {
            bar.widget.show();
        }
        p.layout();
        let min = editor_min_size(
            &w.wind,
            editor_slot(&editor, &w.split_panel),
            w.tab_bar.as_ref(),
            16,
            menu_w,
        );
        let mut applied = None;
        apply_min_size(&mut w.wind, &mut applied, min);
        let size = (w.wind.w(), w.wind.h());
        w.wind.hide();
        size
    }

    /// T0150: the window opens at its saved size. The saved size is below
    /// the screen (the gates' Xvfb is 640x480) and above every minimum, so
    /// nothing has a reason to grow it. Width and height are checked apart.
    pub fn startup_keeps_the_saved_size() {
        let screen = fltk::app::screen_num(0, 0);
        let (_, _, work_w, work_h) = fltk::app::screen_work_area(screen);
        let saved = ScreenRect::new(0, 0, 600.min(work_w - 20), 460.min(work_h - 10));
        let (w, h) = launch_at(saved);
        let mut failures = Vec::new();
        if w != saved.w {
            failures.push(format!(
                "width: saved {} px on a {work_w} px screen, opened at {w} px",
                saved.w
            ));
        }
        if h != saved.h {
            failures.push(format!(
                "height: saved {} px on a {work_h} px screen, opened at {h} px",
                saved.h
            ));
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// T0150: launch after launch, the window keeps the size the last one
    /// saved. From a saved size below the minimums it grows once, to them,
    /// and then stays: it never creeps wider at every launch.
    pub fn startup_does_not_creep_launch_after_launch() {
        let first = launch_at(ScreenRect::new(0, 0, 300, 300));
        let second = launch_at(ScreenRect::new(0, 0, first.0, first.1));
        let third = launch_at(ScreenRect::new(0, 0, second.0, second.1));
        assert!(
            first == second && second == third,
            "saved 300x300, then each launch from the last one's size: {}x{}, {}x{}, {}x{}",
            first.0,
            first.1,
            second.0,
            second.1,
            third.0,
            third.1
        );
    }

    /// T0150: a diff tab (a split view in tab mode) shown over the editor
    /// leaves the window's height alone, loop turn after loop turn. The
    /// split takes the column and leaves the editor at 0 px; that is not a
    /// collapsed editor needing room, so nothing may grow the window.
    pub fn diff_tab_keeps_the_window_height() {
        use crate::app::AppSettings;
        use crate::app::services::shortcut_registry::ShortcutRegistry;
        use crate::ui::menu::{build_menu, menu_bar_min_width};

        let (sender, _receiver) = fltk::app::channel::<Message>();
        let screen = fltk::app::screen_num(0, 0);
        let (_, _, work_w, work_h) = fltk::app::screen_work_area(screen);
        let saved = ScreenRect::new(0, 0, 600.min(work_w - 20), 400.min(work_h - 40));
        let top_level = crate::ui::dialogs::TopLevelScope::new();
        let mut w = build_main_window(true, &sender, TreePanelPosition::Left, saved);
        drop(top_level);
        build_menu(
            &mut w.menu,
            &sender,
            &AppSettings::default(),
            false,
            true,
            &ShortcutRegistry::from_settings(&Default::default()),
        );
        w.wind.end();
        w.wind.show();
        let menu_w = menu_bar_min_width(&w.menu);
        let editor = w.editor_container.editor().clone();

        // The diff tab, as `SplitViewShow` in tab mode lays it out.
        w.split_panel.set_tab_mode(true);
        w.split_panel.show_existing();
        {
            let parent = w.right_col.as_mut().unwrap_or(&mut w.flex);
            let full = parent.h() - crate::ui::tab_bar::bar_height();
            parent.fixed(w.split_panel.widget(), full);
            parent.recalc();
        }

        // Loop turns, each with a Message: the minimum, then applied.
        let mut applied = None;
        let mut heights = Vec::new();
        for _ in 0..5 {
            let min = editor_min_size(
                &w.wind,
                editor_slot(&editor, &w.split_panel),
                w.tab_bar.as_ref(),
                16,
                menu_w,
            );
            apply_min_size(&mut w.wind, &mut applied, min);
            heights.push(w.wind.h());
        }
        w.wind.hide();
        assert!(
            heights.iter().all(|h| *h == saved.h),
            "a diff tab over the editor, {} px high on a {work_h} px screen: after each loop turn {heights:?}",
            saved.h
        );
    }

    /// T0150: a diff tab parked behind a normal tab, as `TabSwitch` parks
    /// it (its container hidden directly, its height fixed at 0), is no
    /// longer in the editor's slot: the minimum is the editor's alone, with
    /// room for the menu, the tab bar and the status bar.
    pub fn parked_diff_tab_leaves_the_editor_minimum() {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let saved = ScreenRect::new(0, 0, 600, 400);
        let top_level = crate::ui::dialogs::TopLevelScope::new();
        let mut w = build_main_window(true, &sender, TreePanelPosition::Left, saved);
        drop(top_level);
        w.wind.end();
        w.wind.show();
        let editor = w.editor_container.editor().clone();
        let alone = editor_min_size(&w.wind, (editor.w(), editor.h()), w.tab_bar.as_ref(), 16, 0);

        // The diff tab, active, then parked as `TabSwitch` parks it.
        w.split_panel.set_tab_mode(true);
        w.split_panel.show_existing();
        {
            let parent = w.right_col.as_mut().unwrap_or(&mut w.flex);
            let full = parent.h() - crate::ui::tab_bar::bar_height();
            parent.fixed(w.split_panel.widget(), full);
            parent.recalc();
        }
        w.split_panel.container.hide();
        {
            let parent = w.right_col.as_mut().unwrap_or(&mut w.flex);
            parent.fixed(w.split_panel.widget(), 0);
            parent.recalc();
        }
        let parked = editor_min_size(
            &w.wind,
            editor_slot(&editor, &w.split_panel),
            w.tab_bar.as_ref(),
            16,
            0,
        );
        w.wind.hide();
        assert_eq!(
            parked, alone,
            "a parked diff tab: minimum {parked:?}, the editor's alone is {alone:?}"
        );
    }

    /// T0146: at the minimum window width every top-level menu is whole, on
    /// the editor and on the start page: the menu bar's natural width (to
    /// the last menu, "Help", plus its margin) fits in the window.
    pub fn min_window_fits_the_menu_bar() {
        use crate::app::AppSettings;
        use crate::app::services::shortcut_registry::ShortcutRegistry;
        use crate::ui::menu::{build_menu, menu_bar_label_widths, menu_bar_width};

        let (sender, _receiver) = fltk::app::channel::<Message>();
        let rect = ScreenRect::new(0, 0, 1200, 800);
        // A top-level window, as in the app: an earlier check can leave an
        // FLTK group current, and the window would then be built inside it
        // as a subwindow, so the start page would size that outer window.
        let top_level = crate::ui::dialogs::TopLevelScope::new();
        let mut w = build_main_window(true, &sender, TreePanelPosition::Left, rect);
        drop(top_level);
        build_menu(
            &mut w.menu,
            &sender,
            &AppSettings::default(),
            false,
            true,
            &ShortcutRegistry::from_settings(&Default::default()),
        );
        let mut editor = w.editor_container.editor().clone();
        let lay_out = |w: &mut MainWidgets| {
            w.wind.resize(0, 0, 1201, 800);
            w.wind.resize(0, 0, 1200, 800);
        };
        let menu_w = menu_bar_width(&menu_bar_label_widths(&w.menu));
        let screen = fltk::app::screen_num(0, 0);
        let (_, _, work_w, _) = fltk::app::screen_work_area(screen);
        assert!(
            menu_w <= work_w,
            "the menu bar needs {menu_w} px, more than this {work_w} px screen"
        );
        let mut failures = Vec::new();

        // The editor, squeezed far below its minimum, then grown back.
        let min = editor_min_size(
            &w.wind,
            editor_slot(&editor, &w.split_panel),
            w.tab_bar.as_ref(),
            14,
            menu_w,
        );
        w.wind.resize(0, 0, 120, 100);
        let mut applied = None;
        apply_min_size(&mut w.wind, &mut applied, min);
        if w.wind.w() < menu_w {
            failures.push(format!(
                "editor: the window is {} px wide at its minimum; the menu bar, to Help, needs {menu_w} px",
                w.wind.w()
            ));
        }

        // The start page, shown the way `sync_start_page` shows it.
        lay_out(&mut w);
        editor.hide();
        if let Some(bar) = w.tab_bar.as_mut() {
            bar.widget.hide();
        }
        w.start_page.show(sender, (43, 48, 59), "default", &[]);
        let parent = w
            .editor_col
            .clone()
            .unwrap_or_else(|| w.content_row.clone());
        parent.layout();
        w.wind.size_range(1, 1, 0, 0);
        w.wind.resize(0, 0, 120, 100);
        w.wind.resize(0, 0, 200, 400);
        let before = (
            w.wind.w(),
            w.start_page.widget().w(),
            w.start_page.visible(),
        );
        w.start_page.enforce_min_window_size(menu_w);
        if w.wind.w() < menu_w {
            failures.push(format!(
                "start page: the window is {} px wide at its minimum; the menu bar, to Help, needs {menu_w} px \
                 (before: window {} px, page {} px, page visible {}; columns {:?})",
                w.wind.w(),
                before.0,
                before.1,
                before.2,
                w.start_page.columns()
            ));
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// T0147: the start page's minimum, like the editor's, never exceeds the
    /// screen's work area, even when the menu bar asks for more.
    pub fn start_page_minimum_fits_the_work_area() {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let rect = ScreenRect::new(0, 0, 1200, 800);
        let top_level = crate::ui::dialogs::TopLevelScope::new();
        let mut w = build_main_window(true, &sender, TreePanelPosition::Left, rect);
        drop(top_level);
        w.wind.resize(0, 0, 1201, 800);
        w.wind.resize(0, 0, 1200, 800);
        let mut editor = w.editor_container.editor().clone();
        editor.hide();
        if let Some(bar) = w.tab_bar.as_mut() {
            bar.widget.hide();
        }
        w.start_page.show(sender, (43, 48, 59), "default", &[]);
        let parent = w
            .editor_col
            .clone()
            .unwrap_or_else(|| w.content_row.clone());
        parent.layout();
        // Squeezed, as a user would, then the page enforces its minimum
        // with a menu bar three screens wide.
        w.wind.size_range(1, 1, 0, 0);
        w.wind.resize(0, 0, 120, 100);
        w.wind.resize(0, 0, 200, 300);
        let (work_w, work_h) = work_area_of(&w.wind);
        w.start_page.enforce_min_window_size(work_w * 3);
        assert!(
            w.wind.w() <= work_w && w.wind.h() <= work_h,
            "the start page grew the window to {}x{}, past the {work_w}x{work_h} work area",
            w.wind.w(),
            w.wind.h()
        );
    }

    /// T0142: the start page switches between one and two columns while the
    /// window is being resized, with no event-loop iteration.
    pub fn live_resize_start_page_switches_columns() {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut wind = Window::new(0, 0, 1200, 800, None);
        let flex = Flex::new(0, 0, 1200, 800, None).column();
        let mut page = StartPage::new();
        flex.end();
        wind.end();
        wind.resizable(&flex);
        page.show(sender, (43, 48, 59), "default", &[]);
        flex.recalc();
        assert_eq!(
            page.columns(),
            Some(Columns::Two),
            "a wide page has two columns"
        );

        wind.resize(0, 0, 560, 800);
        assert_eq!(
            page.columns(),
            Some(Columns::One),
            "the page is still in two columns at 560 px wide"
        );
        wind.resize(0, 0, 1200, 800);
        assert_eq!(page.columns(), Some(Columns::Two), "back to two columns");
    }
}

#[cfg(test)]
mod tests {
    use super::clamp_to_work_area;

    /// T0143: the minimum never asks for more than the screen's work area.
    #[test]
    fn min_window_is_clamped_to_the_work_area() {
        assert_eq!(clamp_to_work_area((718, 143), (1920, 1040)), (718, 143));
        assert_eq!(clamp_to_work_area((2900, 143), (1920, 1040)), (1920, 143));
        assert_eq!(clamp_to_work_area((300, 5000), (1280, 760)), (300, 760));
        assert_eq!(clamp_to_work_area((300, 200), (0, 0)), (1, 1));
    }

    use super::*;

    #[test]
    fn main_window_callback_close_requests_quit() {
        assert_eq!(
            main_window_callback_action(CallbackReason::Closed),
            MainWindowAction::RequestQuit
        );
    }

    #[test]
    fn main_window_callback_escape_is_ignored() {
        assert_eq!(
            main_window_callback_action(CallbackReason::Cancelled),
            MainWindowAction::Ignore
        );
    }

    #[test]
    fn main_window_callback_other_reasons_hide() {
        assert_eq!(
            main_window_callback_action(CallbackReason::Unknown),
            MainWindowAction::Hide
        );
    }

    /// Source-level guards (FLTK routing cannot be unit-tested):
    /// - the main window callback must not set `program_should_quit`, or
    ///   `run_dialog_with` hides the unsaved-changes prompt before it is
    ///   answered;
    /// - `main.rs` must not grow an `Event::Close` arm again: FLTK never
    ///   delivers `FL_CLOSE` to `handle()`, so such an arm is dead code.
    #[test]
    fn main_window_callback_close_path_guards() {
        let src = include_str!("main_window.rs");
        let production = &src[..src.find("#[cfg(test)]").unwrap_or(src.len())];
        assert!(
            !production.contains("program_should_quit("),
            "the main window callback must only send Message::WindowClose"
        );
        assert!(
            production.contains("send(Message::WindowClose)"),
            "Closed must send Message::WindowClose"
        );
        assert!(
            !include_str!("../main.rs").contains("Event::Close"),
            "FL_CLOSE never reaches handle(); the close path is the window callback"
        );
    }
}
