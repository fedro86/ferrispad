//! Layout checks for built (not shown) FLTK windows, measured with the
//! fonts actually installed (T0080): labels drawn inside a widget must fit
//! it, also with a larger font, and sibling widgets must not overlap.
//!
//! Use from any integration test binary that builds windows:
//! `mod support; use support::ui_layout::*;`. Building windows opens the
//! display; gate the test with [`display_available`]. fltk-rs pins its UI
//! thread to the first thread that creates a window, so keep all window
//! building of a binary in one `#[test]` function.

use fltk::button::LightButton;
use fltk::prelude::*;
use fltk::widget::Widget;
use fltk::window::Window;

/// Room a label needs on each side inside its widget.
pub const LABEL_PAD: i32 = 4;

/// FLTK alignment bits (`Fl_Align`).
const ALIGN_TOP: i32 = 1;
const ALIGN_BOTTOM: i32 = 2;
const ALIGN_LEFT: i32 = 4;
const ALIGN_RIGHT: i32 = 8;
const ALIGN_INSIDE: i32 = 16;
const ALIGN_CLIP: i32 = 64;
const ALIGN_WRAP: i32 = 128;

/// Whether a private display is available. The gates and CI give one, and say
/// so with `FERRISPAD_REQUIRE_UI_TESTS=1`: this then panics when it is missing
/// or not private. Without the variable a display is the user's own, where no
/// test may open a window or send keys: the caller should skip.
pub fn display_available() -> bool {
    if !private_display() {
        eprintln!("skipping UI tests: not on a private display, run scripts/gates.sh");
        return false;
    }
    // Windows always has a display, if only the invisible one of a service.
    if cfg!(windows) {
        return true;
    }
    let has_display = ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|var| std::env::var_os(var).is_some_and(|v| !v.is_empty()));
    assert!(
        has_display,
        "UI tests required but no display (set DISPLAY, e.g. run under xvfb-run)"
    );
    // Opens the display, which measuring text needs.
    let _ = fltk::app::screen_size();
    assert_private_display_when_required("UI tests");
    true
}

/// Whether the display is said to be a private one, as under the gates and CI:
/// a test may change its keyboard and its clipboard.
pub fn private_display() -> bool {
    std::env::var("FERRISPAD_REQUIRE_UI_TESTS").as_deref() == Ok("1")
}

/// Under the gates and CI (`FERRISPAD_REQUIRE_UI_TESTS=1`) the UI tests must
/// run on the private X display they were given, never on the user's screen
/// (T0122): FLTK must not be on Wayland (fltk is built with `use-wayland`,
/// and where that backend is compiled in it tries `wayland-0` before
/// `DISPLAY`), and the X display FLTK opened must be `$DISPLAY`, not `:0` or
/// `:1`. Call after the display is open; `what` names the caller in messages.
pub fn assert_private_display_when_required(what: &str) {
    if std::env::var("FERRISPAD_REQUIRE_UI_TESTS").as_deref() != Ok("1") {
        return;
    }
    // SAFETY: a read of FLTK's global backend state; no pointer involved.
    let wayland = unsafe { fltk_sys::fl::Fl_using_wayland() } != 0;
    assert!(
        !wayland,
        "{what} are on a Wayland compositor, not the gate's private X display \
         (DISPLAY={:?}, FLTK_BACKEND={:?}): run them through scripts/gates.sh",
        std::env::var("DISPLAY").ok(),
        std::env::var("FLTK_BACKEND").ok()
    );
    #[cfg(target_os = "linux")]
    {
        // The X connection FLTK really opened, by name.
        unsafe extern "C" {
            fn XDisplayString(display: *mut std::ffi::c_void) -> *const std::ffi::c_char;
        }
        let display = fltk::app::display();
        // SAFETY: `display` is FLTK's open X connection (fltk asserts it is
        // not null); XDisplayString returns a C string owned by it.
        let opened = unsafe {
            let name = XDisplayString(display);
            assert!(!name.is_null(), "XDisplayString returned null");
            std::ffi::CStr::from_ptr(name)
                .to_string_lossy()
                .into_owned()
        };
        let screen_less = |d: &str| d.split('.').next().unwrap_or_default().to_string();
        let wanted = std::env::var("DISPLAY").unwrap_or_default();
        assert!(
            screen_less(&opened) == screen_less(&wanted)
                && !matches!(screen_less(&opened).as_str(), ":0" | ":1" | ""),
            "{what} opened X display {opened:?}, not the gate's private one ({wanted:?})"
        );
        eprintln!("{what}: FLTK on the private X display {opened}");
    }
}

/// Select every widget (for the `only` filters).
pub fn everything(_: &Widget) -> bool {
    true
}

/// The visible children of `group`.
fn children(group: &fltk::group::Group) -> Vec<Widget> {
    (0..group.children())
        .filter_map(|i| group.child(i))
        .filter(|w| w.visible())
        .collect()
}

/// Every visible widget under `group`, with a path for messages, plus each
/// group's visible children as one sibling set. FLTK's own composite
/// widgets (`ColorChooser`) lay out their parts themselves and are not
/// entered.
fn walk(
    group: &fltk::group::Group,
    path: &str,
    widgets: &mut Vec<(String, Widget)>,
    siblings: &mut Vec<(String, Rect, Vec<Widget>)>,
) {
    let kids = children(group);
    // FLTK draws outside labels relative to the parent: a window's own
    // origin is 0,0 for its children (`Fl_Group::draw_outside_label`).
    let parent = if group.as_window().is_some() {
        Rect::new(0, 0, group.w(), group.h())
    } else {
        Rect::new(group.x(), group.y(), group.w(), group.h())
    };
    // A Tabs' children are alternative pages: they share one rectangle by
    // design, and their labels are the tab captions, not outside labels.
    if fltk::group::Tabs::from_dyn_widget(group).is_none() {
        siblings.push((path.to_string(), parent, kids.clone()));
    }
    for (i, kid) in kids.into_iter().enumerate() {
        let name = format!("{path}/{i}:{:?}", kid.label());
        // Composite widgets are checked as one: their internal children
        // (a text display's scrollbars sit at 0,0 1x1 until first drawn)
        // are FLTK's, not the dialog's.
        let composite = fltk::group::ColorChooser::from_dyn_widget(&kid).is_some()
            || fltk::text::TextDisplay::from_dyn_widget(&kid).is_some();
        if let Some(sub) = kid.as_group().filter(|_| !composite) {
            walk(&sub, &name, widgets, siblings);
        }
        widgets.push((name, kid));
    }
}

/// How many visible widgets of `window` pass `only` (to check a filter
/// selects what it should).
pub fn count_matching(window: &Window, only: impl Fn(&Widget) -> bool) -> usize {
    let mut widgets = Vec::new();
    walk(
        &window.as_group().unwrap(),
        "",
        &mut widgets,
        &mut Vec::new(),
    );
    widgets.iter().filter(|(_, w)| only(w)).count()
}

/// The labels of every visible widget of `window`, the window's own title
/// excluded, with the widget's path for messages.
pub fn labels(window: &Window) -> Vec<(String, String)> {
    let mut widgets = Vec::new();
    walk(
        &window.as_group().unwrap(),
        "",
        &mut widgets,
        &mut Vec::new(),
    );
    widgets
        .into_iter()
        .map(|(path, w)| (path, w.label()))
        .collect()
}

/// FLTK draws widget labels with symbols on (`Fl_Label` passes
/// `draw_symbols = 1`): "@<" is an arrow, not two characters.
const LABEL_SYMBOLS: bool = true;

/// Lay out `window` as it would be shown: Pack and Flex groups place their
/// children only when drawn / laid out.
pub fn lay_out(window: &Window) {
    let mut widgets = Vec::new();
    walk(
        &window.as_group().unwrap(),
        "",
        &mut widgets,
        &mut Vec::new(),
    );
    // Outer packs first (the walk lists children before their parent).
    for (_, w) in widgets.iter().rev() {
        if let Some(pack) = fltk::group::Pack::from_dyn_widget(w) {
            lay_out_pack(&pack);
        }
    }
    for (_, w) in widgets {
        if let Some(flex) = fltk::group::Flex::from_dyn_widget(&w) {
            flex.layout();
        }
    }
}

/// Place `pack`'s visible children as `Fl_Pack::draw` does: one after the
/// other along the pack, `spacing` apart, filling the other direction.
fn lay_out_pack(pack: &fltk::group::Pack) {
    use fltk::group::PackType;
    let frame = pack.frame();
    let (tx, ty) = (pack.x() + frame.dx(), pack.y() + frame.dy());
    let (tw, th) = (pack.w() - frame.dw(), pack.h() - frame.dh());
    let horizontal = pack.get_type::<PackType>() == PackType::Horizontal;
    let mut pos = if horizontal { tx } else { ty };
    for i in 0..pack.children() {
        let Some(mut kid) = pack.child(i) else {
            continue;
        };
        if !kid.visible() {
            continue;
        }
        if horizontal {
            let w = kid.w();
            kid.resize(pos, ty, w, th);
            pos += w + pack.spacing();
        } else {
            let h = kid.h();
            kid.resize(tx, pos, tw, h);
            pos += h + pack.spacing();
        }
    }
}

/// The text box FLTK draws an inside label in (`Fl_Widget::draw_label`):
/// the widget less its frame, and 3 px more on each side when the label
/// is aligned left or right. A wrapped label wraps at this width.
fn label_box(w: &Widget) -> (i32, i32) {
    let frame = w.frame();
    let mut width = w.w() - frame.dw();
    if width > 11 && w.align().bits() & (ALIGN_LEFT | ALIGN_RIGHT) != 0 {
        width -= 6;
    }
    (width, w.h() - frame.dh())
}

/// How much of a label's line boxes may lie outside its widget with no
/// glyph leaving it, for the font last set (`size` px). A line box
/// (`fl_height`) is taller than the glyphs: the font's ascent and descent
/// leave `fl_height - size` px of it blank (6 px of 22 at Noto Sans 16).
/// FLTK centres the lines in the widget, so that blank part may spill
/// half above and half below; a label aligned to the top or bottom spills
/// on one side only, so it gets half.
fn line_box_slack(size: i32, align: i32) -> i32 {
    let blank = (fltk::draw::height() - size).max(0);
    if align & (ALIGN_TOP | ALIGN_BOTTOM) != 0 {
        blank / 2
    } else {
        blank
    }
}

/// Labels drawn inside their widget that do not fit, measured with the
/// widget's label font at its size + `bump_pt` points (+2 approximates a
/// wider desktop font). Only widgets passing `only` are checked.
///
/// - Width: the longest line, plus [`LABEL_PAD`] on each side (and a check
///   button's box), must fit the widget.
/// - Height (T0162): the label's lines, one font height each, must fit
///   inside the widget's frame, less the blank part of the line boxes that
///   may spill with no glyph leaving the widget ([`line_box_slack`]). A
///   wrapped label (`Align::Wrap`) is measured wrapped at the width FLTK
///   wraps it at ([`label_box`]), so a third line in a two-line widget is
///   caught, as is a `\n` label one line too tall.
///
/// Labels drawn outside the widget, or deliberately clipped
/// (`Align::Clip`), are skipped.
pub fn label_overflows(
    window: &Window,
    title: &str,
    bump_pt: i32,
    only: impl Fn(&Widget) -> bool,
) -> Vec<String> {
    let mut widgets = Vec::new();
    walk(
        &window.as_group().unwrap(),
        title,
        &mut widgets,
        &mut Vec::new(),
    );
    let mut failures = Vec::new();
    for (path, w) in widgets.into_iter().filter(|(_, w)| only(w)) {
        let label = w.label();
        let align = w.align().bits();
        let outside = align & (ALIGN_TOP | ALIGN_BOTTOM | ALIGN_LEFT | ALIGN_RIGHT) != 0
            && align & ALIGN_INSIDE == 0;
        if label.is_empty() || outside || align & ALIGN_CLIP != 0 {
            continue;
        }
        // Check and radio buttons draw their box left of the label.
        let box_w = if LightButton::from_dyn_widget(&w).is_some() {
            w.label_size() + 8
        } else {
            0
        };
        let (room_w, room_h) = label_box(&w);
        fltk::draw::set_font(w.label_font(), w.label_size() + bump_pt);
        let (text_w, text_h) = if align & ALIGN_WRAP != 0 {
            // fl_measure wraps at the width it is given (at least 1 px:
            // 0 would measure unwrapped).
            fltk::draw::wrap_measure(&label, (room_w - box_w).max(1), LABEL_SYMBOLS)
        } else {
            fltk::draw::measure(&label, LABEL_SYMBOLS)
        };
        // A wrapped label's lines are at most the wrap width, unless one
        // word is longer: that word is what runs past the widget.
        let too_wide = if align & ALIGN_WRAP != 0 {
            text_w + box_w > room_w
        } else {
            text_w + 2 * LABEL_PAD + box_w > w.w()
        };
        let needed = text_w + 2 * LABEL_PAD + box_w;
        if too_wide {
            failures.push(format!(
                "{path}: label needs {needed}px at +{bump_pt}pt, widget is {}px",
                w.w()
            ));
        }
        let ink_h = text_h - line_box_slack(w.label_size() + bump_pt, align);
        if ink_h > room_h {
            failures.push(format!(
                "{path}: label's {} line(s) need {ink_h}px at +{bump_pt}pt, widget has {room_h}px inside its frame",
                text_h / fltk::draw::height().max(1)
            ));
        }
    }
    failures
}

/// Pairs of visible sibling widgets whose rectangles overlap, where at
/// least one of the two passes `only`.
pub fn sibling_overlaps(
    window: &Window,
    title: &str,
    only: impl Fn(&Widget) -> bool,
) -> Vec<String> {
    let mut siblings = Vec::new();
    walk(
        &window.as_group().unwrap(),
        title,
        &mut Vec::new(),
        &mut siblings,
    );
    let mut failures = Vec::new();
    for (path, _, kids) in siblings {
        for (i, a) in kids.iter().enumerate() {
            for b in &kids[i + 1..] {
                if !(only(a) || only(b)) {
                    continue;
                }
                let x = a.x().max(b.x()) < (a.x() + a.w()).min(b.x() + b.w());
                let y = a.y().max(b.y()) < (a.y() + a.h()).min(b.y() + b.h());
                if x && y && a.w() > 0 && b.w() > 0 && a.h() > 0 && b.h() > 0 {
                    failures.push(format!(
                        "{path}: {:?} {:?} overlaps {:?} {:?}",
                        a.label(),
                        (a.x(), a.y(), a.w(), a.h()),
                        b.label(),
                        (b.x(), b.y(), b.w(), b.h())
                    ));
                }
            }
        }
    }
    failures
}

/// A widget or text rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    fn of(w: &Widget) -> Self {
        Self::new(w.x(), w.y(), w.w(), w.h())
    }

    pub fn intersects(&self, o: &Rect) -> bool {
        self.w > 0
            && self.h > 0
            && o.w > 0
            && o.h > 0
            && self.x.max(o.x) < (self.x + self.w).min(o.x + o.w)
            && self.y.max(o.y) < (self.y + self.h).min(o.y + o.h)
    }

    pub fn contains(&self, o: &Rect) -> bool {
        o.x >= self.x
            && o.y >= self.y
            && o.x + o.w <= self.x + self.w
            && o.y + o.h <= self.y + self.h
    }
}

/// FLTK's gap between a widget and its left/right outside label.
const OUTSIDE_GAP: i32 = 3;
const ALIGN_POSITION_MASK: i32 = 15;
const ALIGN_LEFT_TOP: i32 = 7;
const ALIGN_RIGHT_TOP: i32 = 11;
const ALIGN_LEFT_BOTTOM: i32 = 13;
const ALIGN_RIGHT_BOTTOM: i32 = 14;

/// Where FLTK draws a label that is *outside* its widget, as a text
/// rectangle of `text` (w, h). Mirrors `Fl_Group::draw_outside_label`:
/// FLTK picks a box between the parent's edge and the widget, then aligns
/// the text in it toward the widget, without clipping, so a long label
/// spills out of that box. `None` for an inside or centered label.
pub fn outside_label_rect(
    widget: Rect,
    parent: Rect,
    align: i32,
    text: (i32, i32),
) -> Option<Rect> {
    if align & ALIGN_POSITION_MASK == 0 || align & ALIGN_INSIDE != 0 {
        return None;
    }
    let (tw, th) = text;
    let (wx, wy, ww, wh) = (widget.x, widget.y, widget.w, widget.h);
    // Text placed against the widget, given its box and the alignment
    // FLTK draws it with inside that box.
    let left_of = wx - OUTSIDE_GAP - tw; // right-aligned left of the widget
    let right_of = wx + ww + OUTSIDE_GAP; // left-aligned right of it
    let centered_y = wy + (wh - th) / 2;
    let pos = align & ALIGN_POSITION_MASK;
    let (x, y) = match pos {
        ALIGN_LEFT_TOP => (left_of, wy),
        ALIGN_LEFT_BOTTOM => (left_of, wy + wh - th),
        ALIGN_RIGHT_TOP => (right_of, wy),
        ALIGN_RIGHT_BOTTOM => (right_of, wy + wh - th),
        _ if pos & ALIGN_TOP != 0 || pos & ALIGN_BOTTOM != 0 => {
            let y = if pos & ALIGN_TOP != 0 {
                wy - th
            } else {
                wy + wh
            };
            let x = if pos & ALIGN_LEFT != 0 {
                wx
            } else if pos & ALIGN_RIGHT != 0 {
                wx + ww - tw
            } else {
                wx + (ww - tw) / 2
            };
            (x, y)
        }
        _ if pos & ALIGN_LEFT != 0 => (left_of, centered_y),
        _ => (right_of, centered_y),
    };
    let _ = parent; // the box edge only matters for clipping, which FLTK doesn't do
    Some(Rect::new(x, y, tw, th))
}

/// Labels drawn *outside* their widget (e.g. an `Input`'s default left
/// label) must stay inside the parent group, and must not run into a
/// sibling widget or another outside label. Measured at the label size +
/// `bump_pt`. A pair is checked when either widget passes `only`.
pub fn outside_label_failures(
    window: &Window,
    title: &str,
    bump_pt: i32,
    only: impl Fn(&Widget) -> bool,
) -> Vec<String> {
    let mut siblings = Vec::new();
    walk(
        &window.as_group().unwrap(),
        title,
        &mut Vec::new(),
        &mut siblings,
    );
    let mut failures = Vec::new();
    for (path, parent, kids) in siblings {
        let labels: Vec<(usize, Rect)> = kids
            .iter()
            .enumerate()
            .filter_map(|(i, w)| {
                let label = w.label();
                if label.is_empty() {
                    return None;
                }
                fltk::draw::set_font(w.label_font(), w.label_size() + bump_pt);
                let text = fltk::draw::measure(&label, LABEL_SYMBOLS);
                outside_label_rect(Rect::of(w), parent, w.align().bits(), text).map(|r| (i, r))
            })
            .collect();
        for &(i, rect) in &labels {
            let owner = &kids[i];
            let name = format!(
                "{path}: outside label {:?} at +{bump_pt}pt {:?}",
                owner.label(),
                rect
            );
            if only(owner) && !parent.contains(&rect) {
                failures.push(format!("{name} leaves its group {parent:?}"));
            }
            for (j, other) in kids.iter().enumerate() {
                if j != i && (only(owner) || only(other)) && rect.intersects(&Rect::of(other)) {
                    failures.push(format!(
                        "{name} runs into {:?} {:?}",
                        other.label(),
                        Rect::of(other)
                    ));
                }
            }
            for &(j, other) in &labels {
                if j > i && (only(owner) || only(&kids[j])) && rect.intersects(&other) {
                    failures.push(format!(
                        "{name} overlaps the label of {:?}",
                        kids[j].label()
                    ));
                }
            }
        }
    }
    failures
}

/// Active buttons whose label is drawn in `dim` (the dialog's dimmed text
/// color): they look disabled while they are not. FLTK dims inactive
/// widgets' labels by itself.
pub fn active_buttons_looking_disabled(
    window: &Window,
    title: &str,
    dim: fltk::enums::Color,
) -> Vec<String> {
    let mut widgets = Vec::new();
    walk(
        &window.as_group().unwrap(),
        title,
        &mut widgets,
        &mut Vec::new(),
    );
    widgets
        .into_iter()
        .filter(|(_, w)| fltk::button::Button::from_dyn_widget(w).is_some())
        .filter(|(_, w)| w.active() && !w.label().is_empty() && w.label_color() == dim)
        .map(|(path, _)| format!("{path}: active button drawn in the dimmed text color"))
        .collect()
}

/// Widgets with tooltip `tooltip` drawn with a flat or no frame (a color
/// swatch must keep a visible border).
pub fn flat_widgets_with_tooltip(window: &Window, title: &str, tooltip: &str) -> Vec<String> {
    use fltk::enums::FrameType;
    let mut widgets = Vec::new();
    walk(
        &window.as_group().unwrap(),
        title,
        &mut widgets,
        &mut Vec::new(),
    );
    widgets
        .into_iter()
        .filter(|(_, w)| w.tooltip().as_deref() == Some(tooltip))
        .filter(|(_, w)| matches!(w.frame(), FrameType::FlatBox | FrameType::NoBox))
        .map(|(path, _)| format!("{path}: drawn without a border"))
        .collect()
}

/// Every layout failure of `window` for the widgets passing `only`:
/// labels at the normal size and at +2 pt (inside and outside labels), and
/// sibling overlaps.
pub fn layout_failures(
    window: &Window,
    title: &str,
    only: impl Fn(&Widget) -> bool + Copy,
) -> Vec<String> {
    lay_out(window);
    let mut failures = label_overflows(window, title, 0, only);
    failures.extend(label_overflows(window, title, 2, only));
    failures.extend(outside_label_failures(window, title, 0, only));
    failures.extend(outside_label_failures(window, title, 2, only));
    failures.extend(sibling_overlaps(window, title, only));
    failures
}

/// Widgets of `window` not built through `theme`'s components:
/// - text inputs (T0105): input frame and border, background, text, cursor
///   and the shared selection color, so selected text reads like a selected
///   list row in every dialog;
/// - lists: the input frame and the shared selection;
/// - buttons (T0106): a push button looks like `button()`,
///   `secondary_button()`, `warning_button()` or a panel's
///   `style_icon_button()` (flat, with that color and label color); a check
///   or radio button sits on the dialog background with the text color.
///
/// `exempt` names widgets that are deliberately not components (e.g. color
/// swatches, which show the color they stand for).
pub fn unthemed_inputs(
    window: &Window,
    title: &str,
    theme: &ferris_pad::ui::dialogs::DialogTheme,
) -> Vec<String> {
    unthemed_widgets(window, title, theme, |_| false)
}

/// [`unthemed_inputs`] with an explicit exemption filter.
pub fn unthemed_widgets(
    window: &Window,
    title: &str,
    theme: &ferris_pad::ui::dialogs::DialogTheme,
    exempt: impl Fn(&Widget) -> bool,
) -> Vec<String> {
    use fltk::prelude::InputExt;
    let mut widgets = Vec::new();
    walk(
        &window.as_group().unwrap(),
        title,
        &mut widgets,
        &mut Vec::new(),
    );
    let mut failures = Vec::new();
    for (path, w) in widgets {
        if exempt(&w) {
            continue;
        }
        if let Some(failure) = unthemed_button(&path, &w, theme) {
            failures.push(failure);
            continue;
        }
        if let Some(list) = fltk::browser::HoldBrowser::from_dyn_widget(&w) {
            use ferris_pad::ui::dialogs::widgets::INPUT_FRAME;
            if list.frame() != INPUT_FRAME || list.selection_color() != theme.list_selection_bg {
                failures.push(format!("{path}: list not styled as a themed list"));
            }
            continue;
        }
        let Some(input) = fltk::input::Input::from_dyn_widget(&w) else {
            continue;
        };
        use ferris_pad::ui::dialogs::widgets::{INPUT_FRAME, input_border_for};
        if input.frame() != INPUT_FRAME {
            failures.push(format!(
                "{path}: input frame {:?} != INPUT_FRAME",
                input.frame()
            ));
        }
        if input_border_for(input.color()) != Some(theme.input_border) {
            failures.push(format!(
                "{path}: input border {:?} != theme {:?}",
                input_border_for(input.color()).map(|c| c.to_rgb()),
                theme.input_border.to_rgb()
            ));
        }
        let checks = [
            ("background", input.color(), theme.input_bg),
            // A placeholder shown in the field is in the theme's
            // placeholder color, readable on the field (T0179).
            (
                "text",
                input.text_color(),
                if input.text_color() == theme.placeholder() {
                    theme.placeholder()
                } else {
                    theme.text
                },
            ),
            // A read-only field draws no caret (cursor in the field color).
            (
                "cursor",
                input.cursor_color(),
                if input.readonly() {
                    theme.input_bg
                } else {
                    theme.text
                },
            ),
            (
                "selection",
                input.selection_color(),
                theme.list_selection_bg,
            ),
        ];
        for (what, got, want) in checks {
            if got != want {
                failures.push(format!(
                    "{path}: input {what} {:?} != theme {:?}",
                    got.to_rgb(),
                    want.to_rgb()
                ));
            }
        }
    }
    failures
}

/// Why `w` is not a themed button, or `None` when it is one (or is no
/// button at all).
fn unthemed_button(
    path: &str,
    w: &Widget,
    theme: &ferris_pad::ui::dialogs::DialogTheme,
) -> Option<String> {
    use fltk::enums::FrameType;
    // Check and radio buttons first: they are FLTK buttons too.
    let toggle = fltk::button::CheckButton::from_dyn_widget(w).is_some()
        || fltk::button::RadioRoundButton::from_dyn_widget(w).is_some()
        || fltk::button::RoundButton::from_dyn_widget(w).is_some();
    if toggle {
        // A dimmed label marks a deliberate state (e.g. a disabled plugin).
        let label_ok = w.label_color() == theme.text || w.label_color() == theme.text_dim;
        return (w.color() != theme.bg || !label_ok).then(|| {
            format!(
                "{path}: check/radio button color {:?} / label {:?} != dialog bg {:?} / text {:?}",
                w.color().to_rgb(),
                w.label_color().to_rgb(),
                theme.bg.to_rgb(),
                theme.text.to_rgb()
            )
        });
    }
    fltk::button::Button::from_dyn_widget(w)?;
    let looks = [
        ("button()", theme.button_bg, theme.text),
        // A panel header's refresh or close glyph (T0179).
        ("style_icon_button()", theme.bg, theme.text),
        ("secondary_button()", theme.secondary_button_bg, theme.text),
        ("warning_button()", theme.button_bg, theme.warning_text()),
        ("success_button()", theme.button_bg, theme.success_text()),
    ];
    let matches = w.frame() == FrameType::RFlatBox
        && looks
            .iter()
            .any(|(_, bg, label)| w.color() == *bg && w.label_color() == *label);
    (!matches).then(|| {
        format!(
            "{path}: button frame {:?}, color {:?}, label {:?} is not a themed button",
            w.frame(),
            w.color().to_rgb(),
            w.label_color().to_rgb()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: Rect = Rect::new(100, 50, 60, 20); // the widget
    const P: Rect = Rect::new(0, 0, 400, 300); // its parent

    #[test]
    fn outside_label_rect_sides() {
        let t = (40, 14);
        // Left (Input's default): right-aligned 3 px left, centered.
        assert_eq!(
            outside_label_rect(W, P, ALIGN_LEFT, t),
            Some(Rect::new(57, 53, 40, 14))
        );
        // Right: 3 px right of the widget, centered.
        assert_eq!(
            outside_label_rect(W, P, ALIGN_RIGHT, t),
            Some(Rect::new(163, 53, 40, 14))
        );
        // Top / bottom: centered over / under the widget.
        assert_eq!(
            outside_label_rect(W, P, ALIGN_TOP, t),
            Some(Rect::new(110, 36, 40, 14))
        );
        assert_eq!(
            outside_label_rect(W, P, ALIGN_BOTTOM, t),
            Some(Rect::new(110, 70, 40, 14))
        );
        // Top-left / bottom-right: flush with that widget edge.
        assert_eq!(
            outside_label_rect(W, P, ALIGN_TOP | ALIGN_LEFT, t),
            Some(Rect::new(100, 36, 40, 14))
        );
        assert_eq!(
            outside_label_rect(W, P, ALIGN_BOTTOM | ALIGN_RIGHT, t),
            Some(Rect::new(120, 70, 40, 14))
        );
        // FLTK's LEFT_TOP etc.: beside the widget, at its top / bottom.
        assert_eq!(
            outside_label_rect(W, P, ALIGN_LEFT_TOP, t),
            Some(Rect::new(57, 50, 40, 14))
        );
        assert_eq!(
            outside_label_rect(W, P, ALIGN_RIGHT_BOTTOM, t),
            Some(Rect::new(163, 56, 40, 14))
        );
    }

    #[test]
    fn outside_label_rect_skips_inside_and_centered() {
        assert_eq!(
            outside_label_rect(W, P, ALIGN_LEFT | ALIGN_INSIDE, (40, 14)),
            None
        );
        assert_eq!(outside_label_rect(W, P, 0, (40, 14)), None);
    }

    #[test]
    fn outside_label_rect_spills_and_collides() {
        // A 120 px left label next to a widget at x=100 starts at -23:
        // outside the parent, and over a sibling sitting at x=0..50.
        let r = outside_label_rect(W, P, ALIGN_LEFT, (120, 14)).unwrap();
        assert_eq!(r.x, 100 - 3 - 120);
        assert!(!P.contains(&r));
        assert!(r.intersects(&Rect::new(0, 50, 50, 20)));
        assert!(
            !r.intersects(&Rect::new(0, 80, 50, 20)),
            "a row below is untouched"
        );
    }
}
