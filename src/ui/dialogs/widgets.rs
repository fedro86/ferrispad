//! Themed dialog widgets (T0105): the only way dialogs create their inputs,
//! choices, check and radio buttons, buttons, lists and text views.
//!
//! Every constructor sets every themed property, so no dialog can forget one
//! (the Large Files inputs in Settings once selected text in FLTK's default
//! navy and drew a black cursor on a dark field). Inputs, text views and
//! lists share one selection color, [`DialogTheme::list_selection_bg`]
//! (T0097), registered with FerrisPad's contrast rule so the selected text is
//! drawn readable on it. A source-guard test keeps raw constructors and
//! per-widget selection/cursor colors out of the dialogs.
//!
//! The constructors return default-placed widgets, so call sites keep their
//! layout: `theme.input().with_pos(x, y).with_size(w, h)`.

use fltk::{
    browser::HoldBrowser,
    button::{Button, CheckButton, RadioRoundButton},
    enums::{Color, Event, FrameType, Key},
    group::{ColorChooser, Group, Tabs},
    input::{Input, IntInput},
    menu::{Choice, MenuButton},
    misc::Progress,
    prelude::*,
    text::{TextDisplay, TextEditor},
};

use std::cell::Cell;
use std::ffi::{c_int, c_uint};
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::sync::Once;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use super::DialogTheme;
use crate::ui::color::{ThemeRgb, fill_under_white, fltk_rgb, push_to_contrast};

/// FLTK box type of every themed text field, text view and list (T0105): a
/// flat fill in the widget's color with a 1 px border in its theme's
/// [`DialogTheme::input_border`]. FLTK passes a box-drawing function only the
/// fill color, so the border is looked up from that color (see
/// [`input_border_for`]); FLTK's own `BORDER_BOX` would draw it black.
pub const INPUT_FRAME: FrameType = FrameType::FreeBoxType;

// fill → border pairs registered by the themes in use (a theme switch adds
// one; four slots hold the light and dark dialogs side by side). Packed as
// `PRESENT | fill << 24 | border`, atomics so the C drawing callback reads
// them without locks or panics.
static INPUT_BORDERS: [AtomicU64; 4] = [
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
];
static NEXT_BORDER_SLOT: AtomicUsize = AtomicUsize::new(0);
const PRESENT: u64 = 1 << 48;

fn pack_rgb((r, g, b): (u8, u8, u8)) -> u64 {
    u64::from(r) << 16 | u64::from(g) << 8 | u64::from(b)
}

fn unpack_rgb(bits: u64) -> (u8, u8, u8) {
    ((bits >> 16) as u8, (bits >> 8) as u8, bits as u8)
}

/// Remember that a field filled with `fill` gets a `border` border.
fn register_input_border(fill: (u8, u8, u8), border: (u8, u8, u8)) {
    let entry = PRESENT | pack_rgb(fill) << 24 | pack_rgb(border);
    if INPUT_BORDERS
        .iter()
        .any(|slot| slot.load(Ordering::Relaxed) == entry)
    {
        return;
    }
    let slot = NEXT_BORDER_SLOT.fetch_add(1, Ordering::Relaxed) % INPUT_BORDERS.len();
    INPUT_BORDERS[slot].store(entry, Ordering::Relaxed);
}

/// The border registered for a field filled with `fill`, if any. Keyed by
/// the fill alone: two themes with the same `input_bg` but different dialog
/// backgrounds would share the first registered border. The current
/// derivation never maps two dialog backgrounds to one `input_bg`.
pub fn input_border_for(fill: Color) -> Option<Color> {
    let fill = pack_rgb(fill.to_rgb());
    INPUT_BORDERS.iter().find_map(|slot| {
        let entry = slot.load(Ordering::Relaxed);
        (entry & PRESENT != 0 && (entry >> 24) & 0xFF_FFFF == fill).then(|| {
            let (r, g, b) = unpack_rgb(entry & 0xFF_FFFF);
            fltk_rgb(r, g, b)
        })
    })
}

/// FLTK's box-drawing callback for [`INPUT_FRAME`], with FLTK's C signature
/// `void (*)(int x, int y, int w, int h, Fl_Color c)`. It runs inside C
/// drawing code: plain drawing and atomic loads only, and being `extern "C"`
/// a panic would abort rather than unwind into FLTK.
extern "C" fn draw_input_frame(x: c_int, y: c_int, w: c_int, h: c_int, c: c_uint) {
    let fill = Color::from_rgbi(c);
    fltk::draw::draw_rect_fill(x, y, w, h, fill);
    // An unregistered fill (e.g. FLTK's inactive variant of a field) still
    // gets a border, derived from the fill itself (3:1 against it).
    let border = input_border_for(fill).unwrap_or_else(|| {
        let fill = ThemeRgb::from_fltk(fill);
        push_to_contrast(fill, fill, 3.0, fill.brightness() < 128).to_fltk()
    });
    fltk::draw::set_draw_color(border);
    fltk::draw::draw_rect(x, y, w, h);
}

/// Register [`draw_input_frame`] for [`INPUT_FRAME`] once.
fn install_input_frame() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        // SAFETY: `draw_input_frame` has exactly the C signature FLTK expects
        // (`Fl_Box_Draw_F`), captures nothing and does not unwind; the frame
        // insets (1, 1, 2, 2) are those of FLTK's BORDER_BOX. Registered
        // directly rather than via `app::set_frame_type_cb`, which transmutes
        // a Rust-ABI fn pointer into the C one (as `ui::contrast::install`).
        unsafe {
            fltk_sys::fl::Fl_set_box_type_cb(
                INPUT_FRAME.as_i32(),
                Some(draw_input_frame),
                1,
                1,
                2,
                2,
            )
        };
    });
}

impl DialogTheme {
    /// The colors every text field shares: input background, text and cursor
    /// in the text color, and the shared, contrast-registered selection.
    /// Panels restyle their own fields with it on a theme change (T0179).
    pub fn style_text_field<I: InputExt>(&self, field: &mut I) {
        field.set_color(self.input_bg);
        field.set_text_color(self.text);
        field.set_cursor_color(self.text);
        field.set_selection_color(self.list_selection_bg);
        field.set_label_color(self.text);
        self.set_input_frame(field);
        crate::ui::contrast::register_list_selection(self.list_selection_bg.to_rgb());
    }

    /// [`INPUT_FRAME`] with this theme's border for a field filled with
    /// `input_bg`.
    fn set_input_frame<W: WidgetExt>(&self, widget: &mut W) {
        install_input_frame();
        register_input_border(self.input_bg.to_rgb(), self.input_border.to_rgb());
        widget.set_frame(INPUT_FRAME);
    }

    /// A single-line text input.
    pub fn input(&self) -> Input {
        let mut input = Input::default();
        self.style_text_field(&mut input);
        input
    }

    /// A read-only text input (e.g. the Settings Font field, chosen through a
    /// picker): input colors, its text still selectable for copying, and no
    /// caret, since nothing can be typed there.
    pub fn readonly_input(&self) -> Input {
        let mut input = self.input();
        input.set_readonly(true);
        input.set_cursor_color(self.input_bg);
        input
    }

    /// An integer-only text input.
    pub fn int_input(&self) -> IntInput {
        let mut input = IntInput::default();
        self.style_text_field(&mut input);
        input
    }

    /// An integer field limited to `range`, showing `value` (T0145). While
    /// the user types, any digits are accepted and the field is never
    /// rewritten, so "18" can be typed as "1", "8". The range is applied
    /// when the value is committed: on leaving the field, on Enter, and
    /// when the dialog reads it with [`RangedIntInput::commit`].
    pub fn ranged_int_input(&self, range: RangeInclusive<u32>, value: u32) -> RangedIntInput {
        let mut input = self.int_input();
        let value = value.clamp(*range.start(), *range.end());
        input.set_value(&value.to_string());
        let field = RangedIntInput {
            input: input.clone(),
            range,
            last: Rc::new(Cell::new(value)),
        };
        let mut on_commit = field.clone();
        // FLTK's own handler runs first (fltk-rs calls it before this one),
        // so typing is unchanged. Returning false never consumes Enter: the
        // dialog's default button still gets it, and commits too.
        input.handle(move |_, event| {
            let commit = match event {
                Event::Unfocus => true,
                Event::KeyDown => matches!(fltk::app::event_key(), Key::Enter | Key::KPEnter),
                _ => false,
            };
            if commit {
                on_commit.commit();
            }
            false
        });
        field
    }

    /// A multi-line text view or editor (`TextDisplay` / `TextEditor`): the
    /// same colors as an input.
    fn style_text_view<D: DisplayExt>(&self, view: &mut D) {
        view.set_color(self.input_bg);
        view.set_text_color(self.text);
        view.set_cursor_color(self.text);
        view.set_selection_color(self.list_selection_bg);
        view.set_label_color(self.text);
        self.set_input_frame(view);
        crate::ui::contrast::register_list_selection(self.list_selection_bg.to_rgb());
    }

    /// A read-only multi-line text view.
    pub fn text_display(&self) -> TextDisplay {
        let mut view = TextDisplay::default();
        self.style_text_view(&mut view);
        view
    }

    /// An editable multi-line text view.
    pub fn text_editor(&self) -> TextEditor {
        let mut view = TextEditor::default();
        self.style_text_view(&mut view);
        view
    }

    /// The highlighted row of a menu on `menu_bg`: the button color where it
    /// is clear enough ([`crate::ui::theme::menu_highlight`]).
    pub fn menu_highlight(&self, menu_bg: Color) -> Color {
        let (menu, base) = (menu_bg, self.button_bg);
        crate::ui::theme::menu_highlight(ThemeRgb::from_fltk(menu), ThemeRgb::from_fltk(base))
            .to_fltk()
    }

    /// The text of a menu on `menu_bg`: the dialog's, where it reads.
    pub fn menu_text(&self, menu_bg: Color) -> Color {
        crate::ui::contrast::readable_on(self.text, menu_bg)
    }

    /// A drop-down choice: input colors and a [`Self::menu_highlight`].
    pub fn choice(&self) -> Choice {
        let mut choice = Choice::default();
        choice.set_color(self.input_bg);
        choice.set_text_color(self.menu_text(self.input_bg));
        choice.set_selection_color(self.menu_highlight(self.input_bg));
        choice.set_label_color(self.text);
        choice
    }

    /// A check button on the dialog background. Its mark keeps FLTK's own
    /// color: the box interior is FLTK's white `BACKGROUND2`, on which a
    /// theme color could read poorly (the button color did, in light themes).
    pub fn check_button(&self) -> CheckButton {
        let mut check = CheckButton::default();
        check.set_color(self.bg);
        check.set_label_color(self.text);
        check
    }

    /// A round radio button on the dialog background (mark as for
    /// [`Self::check_button`]).
    pub fn radio(&self) -> RadioRoundButton {
        let mut radio = RadioRoundButton::default();
        radio.set_color(self.bg);
        radio.set_label_color(self.text);
        radio
    }

    /// A progress bar: input-colored track, button-colored fill.
    pub fn progress(&self) -> Progress {
        let mut progress = Progress::default();
        progress.set_frame(FrameType::FlatBox);
        progress.set_color(self.input_bg);
        progress.set_selection_color(self.button_bg);
        progress.set_label_color(self.text);
        progress
    }

    /// Tabs: flat frame (so the GTK scheme cannot override the colors),
    /// inactive tabs in the row color, the active one in `tab_active_bg`.
    pub fn style_tabs(&self, tabs: &mut Tabs) {
        tabs.set_frame(FrameType::FlatBox);
        tabs.set_color(self.row_bg);
        tabs.set_selection_color(self.tab_active_bg);
    }

    /// FLTK's color chooser and its own parts (mode choice, value fields,
    /// hue and value boxes).
    pub fn style_color_chooser(&self, chooser: &mut ColorChooser) {
        chooser.set_color(self.bg);
        for i in 0..chooser.children() {
            if let Some(mut part) = chooser.child(i) {
                part.set_color(self.input_bg);
                part.set_label_color(self.text);
                // The value fields select text like every other input; the
                // mode choice highlights its menu like every other choice.
                let field = fltk::valuator::ValueInput::from_dyn_widget(&part).is_some();
                part.set_selection_color(if field {
                    self.list_selection_bg
                } else {
                    self.menu_highlight(self.input_bg)
                });
            }
        }
        crate::ui::contrast::register_list_selection(self.list_selection_bg.to_rgb());
    }

    /// The text-field colors (background, text, cursor, shared selection)
    /// for an input FLTK builds itself, e.g. the file chooser's filename
    /// field; its frame is left alone.
    pub(crate) fn style_foreign_input<I: InputExt>(&self, field: &mut I) {
        field.set_color(self.input_bg);
        field.set_text_color(self.text);
        field.set_cursor_color(self.text);
        field.set_selection_color(self.list_selection_bg);
        crate::ui::contrast::register_list_selection(self.list_selection_bg.to_rgb());
    }

    /// A section header bar (a group, flat, in the button color).
    pub fn header_bar(&self) -> Group {
        let mut bar = Group::default();
        bar.set_frame(FrameType::FlatBox);
        bar.set_color(self.button_bg);
        bar
    }

    /// A menu button FLTK builds itself (the file chooser's): the secondary
    /// button color and a [`Self::menu_highlight`].
    pub(crate) fn style_foreign_menu_button(&self, menu: &mut MenuButton) {
        self.style_foreign_menu(menu);
        menu.set_color(self.secondary_button_bg);
        menu.set_text_color(self.menu_text(self.secondary_button_bg));
        menu.set_selection_color(self.menu_highlight(self.secondary_button_bg));
    }

    /// A menu FLTK builds itself (the file chooser's): input colors and a
    /// [`Self::menu_highlight`].
    pub(crate) fn style_foreign_menu<M: MenuExt>(&self, menu: &mut M) {
        menu.set_color(self.input_bg);
        menu.set_text_color(self.menu_text(self.input_bg));
        menu.set_selection_color(self.menu_highlight(self.input_bg));
    }

    /// Give a dialog list (a browser) the shared list colors: `input_bg`
    /// background and the readable selected row of [`Self::list_selection`],
    /// registered with FerrisPad's contrast rule so FLTK draws the selected
    /// row's text in `list_selection_text` (T0097).
    pub fn style_list<B: WidgetExt>(&self, list: &mut B) {
        list.set_color(self.input_bg);
        list.set_selection_color(self.list_selection_bg);
        crate::ui::contrast::register_list_selection(self.list_selection_bg.to_rgb());
    }

    /// A flat dialog button in `bg` with a `label_color` label.
    fn flat_button(&self, bg: Color, label_color: Color) -> Button {
        let mut button = Button::default();
        button.set_frame(FrameType::RFlatBox);
        button.set_color(bg);
        button.set_label_color(label_color);
        button
    }

    /// A push button (OK, Save, Find, …): flat, in the button color.
    pub fn button(&self) -> Button {
        self.flat_button(self.button_bg, self.text)
    }

    /// A secondary push button (Cancel, Close): flat, a subtle step off the
    /// dialog background, with the normal text color (a dimmed label would
    /// make an active button look disabled).
    pub fn secondary_button(&self) -> Button {
        self.flat_button(self.secondary_button_bg, self.text)
    }

    /// A push button whose action needs care (e.g. "Install Anyway"): the
    /// button color with a [`Self::warning_text`] label.
    pub fn warning_button(&self) -> Button {
        self.flat_button(self.button_bg, self.warning_text())
    }

    /// A push button offering an update (the Plugin Manager's "Update"): the
    /// button color with a [`Self::success_text`] label.
    pub fn success_button(&self) -> Button {
        self.flat_button(self.button_bg, self.success_text())
    }

    /// Success (update available) text color, readable on the button color in
    /// dark and light themes.
    pub fn success_text(&self) -> Color {
        if self.is_dark() {
            fltk_rgb(100, 200, 100)
        } else {
            fltk_rgb(40, 140, 40)
        }
    }

    /// Warning text color, readable on the dialog in dark and light themes.
    pub fn warning_text(&self) -> Color {
        if self.is_dark() {
            fltk_rgb(220, 180, 80)
        } else {
            fltk_rgb(180, 120, 20)
        }
    }

    /// A single-selection list (see [`DialogTheme::style_list`]).
    pub fn list(&self) -> HoldBrowser {
        let mut list = HoldBrowser::default();
        self.style_framed_list(&mut list);
        list
    }

    /// [`Self::style_list`] plus the input frame: the look of
    /// [`Self::list`], for a list a panel built before it knew its theme
    /// (T0179).
    pub fn style_framed_list<B: WidgetExt>(&self, list: &mut B) {
        self.style_list(list);
        self.set_input_frame(list);
    }

    /// A small icon button in a panel's header bar (refresh, close): flat on
    /// the dialog background, its glyph in the text color (T0179).
    pub fn style_icon_button<B: ButtonExt>(&self, button: &mut B) {
        button.set_frame(FrameType::RFlatBox);
        button.set_color(self.bg);
        button.set_label_color(self.text);
    }

    /// A status bar's colors (the diagnostics panel's header): white text on
    /// the status's color, darkened just enough for the white to read
    /// (4.5:1). The hue stays; only a color too light for white (the
    /// warning's orange) gets a deeper tone (T0179, the user's choice).
    pub fn status_bar(&self, status: Status) -> (Color, Color) {
        let bg = status_bar_bg(status);
        (fltk_rgb(bg.0, bg.1, bg.2), Color::White)
    }

    /// Text in a status's color that reads (4.5:1) on `on`, such as a
    /// diagnostic's line in the diagnostics panel: the status color,
    /// lightened on a dark background or darkened on a light one until it
    /// reaches the contrast (T0179).
    pub fn status_text(&self, status: Status, on: Color) -> Color {
        let base = match status {
            Status::Hint => ThemeRgb::from_fltk(self.text_dim),
            _ => ThemeRgb::from_tuple(status.color()),
        };
        let on = ThemeRgb::from_fltk(on);
        push_to_contrast(base, on, 4.5, on.brightness() < 128).to_fltk()
    }
}

/// What a status shows (T0179): the diagnostics panel's header and its
/// entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Everything passed.
    Success,
    /// At least one error.
    Error,
    /// A warning.
    Warning,
    /// Information.
    Info,
    /// A hint, the least of them: drawn in the dimmed text color.
    Hint,
}

impl Status {
    /// The status's own color: green, red, orange, blue. A hint has none of
    /// its own (grey).
    fn color(self) -> (u8, u8, u8) {
        match self {
            Status::Success => (46, 125, 50),
            Status::Error => (198, 40, 40),
            Status::Warning => (245, 124, 0),
            Status::Info => (25, 118, 210),
            Status::Hint => (117, 117, 117),
        }
    }
}

/// The background of a status bar under white text: the status's color,
/// darkened just enough for white ([`fill_under_white`]).
fn status_bar_bg(status: Status) -> (u8, u8, u8) {
    fill_under_white(ThemeRgb::from_tuple(status.color()), 4.5).to_tuple()
}

/// The value a ranged number field stands for (T0145): its text, clamped to
/// `range`. An empty or unreadable text stands for `previous`, the last
/// committed value; a number too long to parse stands for the upper bound.
pub fn committed_number(text: &str, range: &RangeInclusive<u32>, previous: u32) -> u32 {
    let (lo, hi) = (*range.start(), *range.end());
    let text = text.trim();
    match text.parse::<i64>() {
        Ok(v) => u32::try_from(v.clamp(i64::from(lo), i64::from(hi))).unwrap_or(lo),
        Err(_) if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) => hi,
        Err(_) => previous.clamp(lo, hi),
    }
}

/// The value a live preview shows while the user types (T0145): like
/// [`committed_number`], except that a number below the range is most
/// likely the first digits of a longer one ("1" on the way to "18"), so it
/// keeps showing `previous` instead of flashing the lower bound.
pub fn preview_number(text: &str, range: &RangeInclusive<u32>, previous: u32) -> u32 {
    match text.trim().parse::<i64>() {
        Ok(v) if v < i64::from(*range.start()) => previous.clamp(*range.start(), *range.end()),
        _ => committed_number(text, range, previous),
    }
}

/// An integer field with a range, built by [`DialogTheme::ranged_int_input`]:
/// the typed text stays as typed until it is committed.
#[derive(Clone)]
pub struct RangedIntInput {
    input: IntInput,
    range: RangeInclusive<u32>,
    /// The last committed value, which an emptied field returns to.
    last: Rc<Cell<u32>>,
}

impl RangedIntInput {
    /// Place the field (the constructors' `with_pos` layout style).
    pub fn with_pos(mut self, x: i32, y: i32) -> Self {
        self.input = self.input.with_pos(x, y);
        self
    }

    /// Size the field.
    pub fn with_size(mut self, w: i32, h: i32) -> Self {
        self.input = self.input.with_size(w, h);
        self
    }

    /// The FLTK field, for a callback or a layout check.
    pub fn input(&self) -> IntInput {
        self.input.clone()
    }

    /// The value the field stands for now, without rewriting it: what a
    /// commit would write.
    pub fn value(&self) -> u32 {
        committed_number(&self.input.value(), &self.range, self.last.get())
    }

    /// The value a live preview shows now (see [`preview_number`]).
    pub fn preview_value(&self) -> u32 {
        preview_number(&self.input.value(), &self.range, self.last.get())
    }

    /// Commit the typed text: the field shows the value it stands for, which
    /// becomes the one an emptied field returns to.
    pub fn commit(&mut self) -> u32 {
        let value = self.value();
        let shown = value.to_string();
        if self.input.value() != shown {
            self.input.set_value(&shown);
        }
        self.last.set(value);
        value
    }

    /// Show `value` (clamped) as the committed value.
    pub fn set(&mut self, value: u32) {
        let value = value.clamp(*self.range.start(), *self.range.end());
        self.input.set_value(&value.to_string());
        self.last.set(value);
    }
}

#[cfg(test)]
mod tests {
    use super::{Status, committed_number, preview_number, status_bar_bg};
    use crate::ui::color::wcag_contrast;

    /// T0179: a status bar keeps white text. Its color reads under white
    /// (4.5:1), keeps its own color when that already reads, and a color
    /// that did not (the warning's orange) is darkened only just enough.
    #[test]
    fn status_bar_keeps_white_text_on_a_just_deep_enough_color() {
        const WHITE: (u8, u8, u8) = (255, 255, 255);
        for status in [
            Status::Success,
            Status::Error,
            Status::Warning,
            Status::Info,
            Status::Hint,
        ] {
            let own = status.color();
            let bg = status_bar_bg(status);
            let contrast = wcag_contrast(bg, WHITE);
            assert!(
                contrast >= 4.5,
                "{status:?}: white on {bg:?} is {contrast:.2}:1"
            );
            if wcag_contrast(own, WHITE) >= 4.5 {
                assert_eq!(bg, own, "{status:?} already reads: unchanged");
            } else {
                // One shade lighter no longer reads: no deeper than needed.
                let lighter = (
                    bg.0.saturating_add(2),
                    bg.1.saturating_add(2),
                    bg.2.saturating_add(2),
                );
                assert!(
                    wcag_contrast(lighter, WHITE) < 4.5,
                    "{status:?}: {bg:?} is darker than needed"
                );
                // Same hue: the channels keep their order.
                assert!(
                    bg.0 > bg.1 && bg.1 >= bg.2,
                    "{status:?}: {bg:?} lost its hue"
                );
            }
        }
    }

    /// T0145: a live preview keeps the last value while the typed text is
    /// below the range, the prefix of a longer number.
    #[test]
    fn ranged_number_preview_keeps_the_last_value_for_a_prefix() {
        let range = 6..=96;
        let preview = |text: &str| preview_number(text, &range, 14);
        assert_eq!(preview("1"), 14, "\"1\" on the way to \"18\"");
        assert_eq!(preview("0"), 14);
        assert_eq!(preview("-5"), 14);
        assert_eq!(preview("18"), 18);
        assert_eq!(preview("6"), 6);
        assert_eq!(preview("200"), 96, "above the range: the upper bound");
        assert_eq!(preview(""), 14);
        assert_eq!(preview("abc"), 14);
    }

    /// T0145: what a Font Size field (6–96) commits for a typed text.
    #[test]
    fn ranged_number_commits_the_text_clamped_to_the_range() {
        let range = 6..=96;
        let commit = |text: &str| committed_number(text, &range, 14);
        assert_eq!(commit("18"), 18);
        assert_eq!(commit(" 18 "), 18);
        assert_eq!(commit("6"), 6);
        assert_eq!(commit("96"), 96);
        assert_eq!(commit("1"), 6, "below the range: the lower bound");
        assert_eq!(commit("0"), 6);
        assert_eq!(commit("-5"), 6);
        assert_eq!(commit("200"), 96, "above the range: the upper bound");
        assert_eq!(commit("99999999999999999999999"), 96, "too long to parse");
        assert_eq!(commit(""), 14, "empty: the previous value");
        assert_eq!(commit("abc"), 14, "unreadable: the previous value");
        assert_eq!(commit("-"), 14);
        assert_eq!(
            committed_number("", &range, 200),
            96,
            "the previous value is clamped too"
        );
    }

    /// T0105: dialogs build their themed widgets only through this module,
    /// so none can forget a themed property again. Outside it, the dialog
    /// sources (and the themed file chooser) must not construct these
    /// widgets raw nor set a selection or cursor color by hand.
    #[test]
    fn dialogs_build_widgets_only_through_the_components() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut files: Vec<_> = std::fs::read_dir(root.join("dialogs"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "rs") && !p.ends_with("widgets.rs"))
            .collect();
        files.push(root.join("file_dialogs.rs"));
        // Any FLTK widget a user can select in or click, built raw…
        let constructor = regex_lite::Regex::new(
            r"\b\w*(Input|Output|Browser|Choice|Button|Display|Editor|Progress|Spinner)::(new|default)\(",
        )
        .unwrap();
        // …or styled by hand.
        let hand_styled = [
            ".set_selection_color(",
            ".set_cursor_color(",
            "button_bg)",
            "set_frame(FrameType::RFlatBox)",
        ];
        let mut hits = Vec::new();
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            // The tests module and comments may name these freely. Only the
            // `mod tests` block is cut, so a `#[cfg(test)]` item elsewhere in
            // the file does not end the scan.
            let code = text.split("#[cfg(test)]\nmod tests").next().unwrap_or("");
            for (n, line) in code.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                if let Some(m) = constructor.find(line) {
                    hits.push(format!("{}:{}: {}", file.display(), n + 1, m.as_str()));
                } else if let Some(pattern) = hand_styled.iter().find(|p| line.contains(*p)) {
                    hits.push(format!("{}:{}: {pattern}", file.display(), n + 1));
                }
            }
        }
        assert!(
            hits.is_empty(),
            "use the DialogTheme components (ui::dialogs::widgets):\n{}",
            hits.join("\n")
        );
    }
}
