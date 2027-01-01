use crate::ui::color::fltk_rgb;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use fltk::{
    app::Sender,
    draw,
    enums::{Align, Color, Event, Font, Shortcut},
    menu::{MenuButton, MenuFlag},
    prelude::*,
    widget::Widget,
};

use super::color::ThemeRgb;
use super::corner_coverage::{RoundedBox, draw_rounded_box};
use super::theme::{PanelTheme, Themeable, diff_tab_tint_from_bg};
use crate::app::{Document, DocumentId, GroupColor, GroupId, Message, TabGroup};
use crate::ui::menu::escape_menu_item;

// The geometry follows the editor mock on ferrispad.com (T0127), whose
// Tailwind classes are exact CSS pixels. Colours stay the theme's.

pub use crate::app::domain::settings::{DEFAULT_TAB_FONT_SIZE, TAB_FONT_SIZE_RANGE};
/// The size T0127's geometry was drawn at: every value below is the mock's
/// at this size, and scales with the text from it.
const BASE_FONT_SIZE: i32 = 11;

/// `px` at `BASE_FONT_SIZE`, scaled to `size`, rounded to the nearest pixel.
const fn scaled(px: i32, size: i32) -> i32 {
    (px * size + BASE_FONT_SIZE / 2) / BASE_FONT_SIZE
}

/// Every size of the tab bar, derived from its text size (T0147). At
/// `BASE_FONT_SIZE` (11 pt) these are T0127's values, the editor mock on
/// ferrispad.com, whose Tailwind classes are exact CSS pixels. Colours stay
/// the theme's. Rows are counted from the bar's top, gap included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabBarMetrics {
    /// The text size it was derived from.
    pub text_size: i32,
    /// Space between the menu bar and the bar's tallest item: the mock's bar
    /// sits right under its menu, which the user found too tight, so the bar
    /// keeps master's few pixels above its items. Not scaled: it is a gap
    /// under the menu, not part of the items.
    pub bar_top_gap: i32,
    /// The mock's bar: as tall as its tallest item, a collapsed group chip.
    pub items_height: i32,
    /// The whole bar: the top gap, then the items.
    pub bar_height: i32,
    /// Space before the first item (`pl-1`).
    pub bar_pad_left: i32,
    /// A tab starts 1 px below the items' top and reaches the bar's bottom.
    pub tab_top: i32,
    /// Horizontal padding inside a tab (`px-2`).
    pub tab_h_padding: i32,
    /// Top corners of a tab (`rounded-t-sm`).
    pub tab_corner_radius: i32,
    /// Between two tabs or chips (`ml-0.5`).
    pub tab_gap: i32,
    pub tab_font_size: i32,
    /// The tab label's baseline.
    pub tab_baseline: i32,
    /// The floor a tab shrinks to before the bar scrolls.
    pub min_tab_width: i32,
    /// The close mark: a `×` after the label (`ml-1`).
    pub close_gap: i32,
    pub close_font_size: i32,
    pub close_baseline: i32,
    /// The square that takes the close click, centred on the mark.
    pub close_box: i32,
    pub close_box_top: i32,
    /// How far the box reaches past the tab's right padding, so that it is
    /// centred on the mark at every size.
    pub close_box_overhang: i32,
    /// The hover square drawn behind the mark, clear of the label.
    pub close_hover_pad: i32,
    pub close_hover_top: i32,
    pub close_hover_height: i32,
    /// The dot of unsaved changes, drawn in the close mark's place (T0154):
    /// its diameter, about the old "●" glyph's (8 px at 13 pt).
    pub dirty_dot_size: i32,
    /// The group colour under a grouped tab, inside it (`border-b-[3px]`).
    pub group_underline: i32,
    /// Group chips and pills: bold white text.
    pub group_font_size: i32,
    /// Horizontal padding of a chip or pill (`px-3`).
    pub chip_h_padding: i32,
    /// Top corners of a collapsed group chip (`rounded-t`).
    pub chip_corner_radius: i32,
    /// The baseline of chip and pill text.
    pub chip_baseline: i32,
    /// An expanded group's pill: from its neighbours (`ml-1`), its height,
    /// above the bar's bottom (`mb-1`), fully rounded (`rounded-lg`).
    pub pill_gap: i32,
    pub pill_height: i32,
    pub pill_bottom_gap: i32,
    pub pill_corner_radius: i32,
    /// Unnamed groups show a dot instead of a name.
    pub group_dot_radius: i32,
    pub group_dot_gap: i32,
    /// The new-tab button: a circle from the right edge (`mr-2`) and above
    /// the bottom (`mb-0.5`), with a bold `+`.
    pub plus_size: i32,
    pub plus_right_gap: i32,
    pub plus_bottom_gap: i32,
    /// The least space between the last item and the button.
    pub plus_left_gap: i32,
    pub plus_font_size: i32,
    pub scroll_arrow_width: i32,
    /// The widest the diff tab gets (T0143). Its title comes from a plugin
    /// or an agent and can be any length; past this it ends in an ellipsis,
    /// as a shrunk tab does.
    pub diff_tab_max_width: i32,
    pub scroll_arrow_margin: i32,
}

/// The tab bar's sizes at text size `size` (T0147): one pure function, so
/// every part keeps its proportion and `metrics(11)` is T0127's bar.
pub const fn metrics(size: i32) -> TabBarMetrics {
    let bar_top_gap = 4;
    let items_height = scaled(29, size);
    TabBarMetrics {
        text_size: size,
        bar_top_gap,
        items_height,
        bar_height: bar_top_gap + items_height,
        bar_pad_left: scaled(4, size),
        tab_top: bar_top_gap + 1,
        tab_h_padding: scaled(8, size),
        tab_corner_radius: scaled(2, size),
        tab_gap: scaled(2, size),
        tab_font_size: size,
        tab_baseline: bar_top_gap + scaled(17, size),
        min_tab_width: scaled(60, size),
        close_gap: scaled(4, size),
        close_font_size: scaled(10, size),
        close_baseline: bar_top_gap + scaled(18, size),
        close_box: scaled(14, size),
        close_box_top: bar_top_gap + scaled(8, size),
        close_box_overhang: scaled(4, size),
        close_hover_pad: scaled(2, size),
        close_hover_top: bar_top_gap + scaled(10, size),
        close_hover_height: scaled(9, size),
        dirty_dot_size: scaled(7, size),
        group_underline: scaled(3, size),
        group_font_size: size,
        chip_h_padding: scaled(12, size),
        chip_corner_radius: scaled(4, size),
        chip_baseline: bar_top_gap + scaled(18, size),
        pill_gap: scaled(4, size),
        pill_height: scaled(21, size),
        pill_bottom_gap: scaled(4, size),
        pill_corner_radius: scaled(8, size),
        group_dot_radius: scaled(5, size),
        group_dot_gap: scaled(4, size),
        plus_size: scaled(20, size),
        plus_right_gap: scaled(8, size),
        plus_bottom_gap: scaled(2, size),
        plus_left_gap: scaled(8, size),
        plus_font_size: scaled(12, size),
        scroll_arrow_width: scaled(24, size),
        diff_tab_max_width: scaled(220, size),
        scroll_arrow_margin: scaled(6, size),
    }
}

thread_local! {
    /// The live metrics, for the layouts outside the bar that follow its
    /// height (the main window, the split view, the file tree's header).
    /// UI-thread state: FLTK widgets live on one thread.
    static CURRENT: std::cell::Cell<TabBarMetrics> =
        const { std::cell::Cell::new(metrics(DEFAULT_TAB_FONT_SIZE as i32)) };
}

/// The live metrics (T0147).
pub fn current_metrics() -> TabBarMetrics {
    CURRENT.with(|m| m.get())
}

/// The tab bar's height now (T0147), in place of the old `TAB_BAR_HEIGHT`.
pub fn bar_height() -> i32 {
    current_metrics().bar_height
}

/// The metrics for the setting's value, clamped to its range (T0147).
pub fn metrics_for_setting(size: u32) -> TabBarMetrics {
    let size = size.clamp(*TAB_FONT_SIZE_RANGE.start(), *TAB_FONT_SIZE_RANGE.end());
    metrics(size as i32)
}

/// Set the tab bar's text size, clamped to the setting's range, before the
/// bar is built or when Settings is saved (T0147). A bar already built takes
/// it through [`TabBar::apply_text_size`].
pub fn set_text_size(size: u32) -> TabBarMetrics {
    let m = metrics_for_setting(size);
    CURRENT.with(|c| c.set(m));
    m
}

/// The close mark.
const CLOSE_GLYPH: &str = "\u{00d7}";

struct TabInfo {
    id: DocumentId,
    display_name: String,
    is_dirty: bool,
    group_id: Option<GroupId>,
}

#[derive(Clone)]
struct GroupInfo {
    id: GroupId,
    name: String,
    color: GroupColor,
    collapsed: bool,
}

struct DiffTabInfo {
    session_id: u32,
    title: String,
    is_active: bool,
}

#[derive(Clone)]
enum LayoutItem {
    Tab {
        index: usize,
        x: i32,
        width: i32,
    },
    GroupLabel {
        group_id: GroupId,
        x: i32,
        width: i32,
    },
    CollapsedChip {
        group_id: GroupId,
        x: i32,
        width: i32,
        count: usize,
        name: String,
        color: GroupColor,
    },
    DiffTab {
        x: i32,
        width: i32,
    },
    PlusButton {
        x: i32,
    },
    ScrollLeft {
        x: i32,
        enabled: bool,
    },
    ScrollRight {
        x: i32,
        enabled: bool,
    },
}

/// What the pointer is over. Also the tab bar's whole hover state: the item
/// stored in `TabBarState::hover` is the one drawn highlighted.
#[derive(Debug, Clone, Copy, PartialEq)]
enum HitResult {
    Tab { index: usize, is_close: bool },
    GroupLabel(GroupId),
    CollapsedChip(GroupId),
    DiffTab { is_close: bool },
    PlusButton,
    ScrollLeft,
    ScrollRight,
    None,
}

/// Replace the hover state with `hit`. Returns true when it changed, i.e. the
/// tab bar needs a redraw.
fn update_hover(hover: &mut HitResult, hit: HitResult) -> bool {
    if *hover == hit {
        return false;
    }
    *hover = hit;
    true
}

#[derive(Clone, Copy, PartialEq)]
enum DragSource {
    Tab(usize),     // dragging a single tab
    Group(GroupId), // dragging a collapsed group chip
}

#[derive(Clone, Copy, PartialEq)]
enum DragTarget {
    OnTab(usize),              // center zone → will group
    InsertAt(usize),           // edge zone → will reorder (index = insertion point)
    OnCollapsedGroup(GroupId), // dropping onto a collapsed group chip → join that group
}

struct TabBarState {
    tabs: Vec<TabInfo>,
    /// The document in front, or behind the diff tab when that one is active.
    active_id: Option<DocumentId>,
    groups: Vec<GroupInfo>,
    layout: Vec<LayoutItem>,
    is_dark: bool,
    /// Editor background color from syntax theme
    theme_bg: ThemeRgb,
    /// Item under the pointer (`HitResult::None` when nothing is hovered)
    hover: HitResult,
    /// Last pointer position over the bar, relative to the widget's top-left
    /// corner, as seen by the last Move/Drag/Push. `None` once the pointer has
    /// left the bar. Lets a relayout recompute `hover` without a new event.
    pointer: Option<(i32, i32)>,
    diff_tab: Option<DiffTabInfo>,
    drag_source: Option<DragSource>,
    drag_target: Option<DragTarget>,
    sender: Sender<Message>,
    widget_w: i32,
    /// Index of first visible layout item (for scroll)
    scroll_offset: usize,
    /// Total number of scrollable items (tabs + collapsed chips)
    total_items: usize,
    /// Number of items visible in current layout
    visible_items: usize,
    /// Raw pointer to a pre-created MenuButton for context menus (Wayland-friendly)
    ctx_menu_ptr: fltk::app::WidgetPtr,
    /// Text measure used by the layout (FLTK's, or a fake in tests)
    measure: Measure,
    /// The bar's sizes, from its text size (T0147).
    metrics: TabBarMetrics,
}

impl TabBarState {
    /// Whether `tab` is drawn as active: the one rule for it (T0269). While
    /// the diff tab is the active one, no document's tab is.
    fn is_active(&self, tab: &TabInfo) -> bool {
        self.active_id == Some(tab.id) && !self.diff_tab.as_ref().is_some_and(|dt| dt.is_active)
    }
}

pub struct TabBar {
    pub widget: Widget,
    state: Rc<RefCell<TabBarState>>,
}

impl TabBar {
    pub fn new(x: i32, y: i32, w: i32, sender: Sender<Message>) -> Self {
        // Pre-create a hidden MenuButton for context menus.
        // Parented to the current group (main window) so Wayland's
        // xdg_positioner can anchor popups to the correct surface.
        let mut ctx_menu = MenuButton::new(1, 1, 1, 1, None);
        ctx_menu.hide();
        let ctx_menu_ptr = ctx_menu.as_widget_ptr();

        let state = Rc::new(RefCell::new(TabBarState {
            tabs: Vec::new(),
            active_id: None,
            groups: Vec::new(),
            layout: Vec::new(),
            is_dark: false,
            theme_bg: ThemeRgb::new(255, 255, 255), // Default to white
            hover: HitResult::None,
            pointer: None,
            diff_tab: None,
            drag_source: None,
            drag_target: None,
            sender,
            widget_w: w,
            scroll_offset: 0,
            total_items: 0,
            visible_items: 0,
            ctx_menu_ptr,
            measure: fltk_measure,
            metrics: current_metrics(),
        }));

        let mut widget = Widget::new(x, y, w, current_metrics().bar_height, None);

        let draw_state = state.clone();
        widget.draw(move |wid| {
            let st = draw_state.borrow();
            draw_tab_bar(wid, &st);
        });

        let handle_state = state.clone();
        widget.handle(move |wid, event| handle_tab_bar(wid, event, &handle_state));

        // Relay out inside FLTK's resize itself, not from a queued Message:
        // during a macOS live resize the main loop does not run until the
        // mouse is released (T0142).
        let resize_state = state.clone();
        widget.resize_callback(move |wid, _x, _y, w, _h| follow_width(&resize_state, wid, w));

        Self { widget, state }
    }

    pub fn rebuild(
        &mut self,
        documents: &[Document],
        groups: &[TabGroup],
        active_id: Option<DocumentId>,
        _sender: &Sender<Message>,
        is_dark: bool,
        theme_bg: (u8, u8, u8),
    ) {
        let mut st = self.state.borrow_mut();
        st.is_dark = is_dark;
        st.theme_bg = ThemeRgb::from_tuple(theme_bg);
        st.widget_w = self.widget.w();
        st.tabs.clear();
        st.groups.clear();
        st.active_id = active_id;
        let labels = crate::app::controllers::tabs::tab_labels(documents);
        for (doc, label) in documents.iter().zip(labels) {
            st.tabs.push(TabInfo {
                id: doc.id,
                display_name: label,
                is_dirty: doc.is_dirty(),
                group_id: doc.group_id,
            });
        }
        for g in groups {
            st.groups.push(GroupInfo {
                id: g.id,
                name: g.name.clone(),
                color: g.color,
                collapsed: g.collapsed,
            });
        }
        relayout(&mut st);
        drop(st);
        self.widget.redraw();
    }
}

/// Lay the tabs out for a widget now `new_w` wide (T0142). Cheap when the
/// width did not change. Skipped when the state is borrowed elsewhere: a
/// resize can come from inside another relayout, and the next resize, or
/// `rebuild`, catches up.
fn follow_width(state: &RefCell<TabBarState>, widget: &mut Widget, new_w: i32) {
    let Ok(mut st) = state.try_borrow_mut() else {
        return;
    };
    if new_w == st.widget_w {
        return;
    }
    st.widget_w = new_w;
    // Clamp scroll offset if window got larger
    let max_offset = st.total_items.saturating_sub(1);
    if st.scroll_offset > max_offset {
        st.scroll_offset = max_offset;
    }
    relayout(&mut st);
    drop(st);
    widget.redraw();
}

/// Recompute the layout and the hover state that depends on it: the hover is
/// re-hit-tested at the last known pointer position against the new layout,
/// so it always names what is under the pointer now, never what was there
/// before (T0051). A pointer outside the bar means no hover.
fn relayout(st: &mut TabBarState) {
    compute_layout(st);
    let hit = st.pointer.map_or(HitResult::None, |(mx, my)| {
        hit_test_layout(&st.metrics, &st.layout, 0, mx, my)
    });
    update_hover(&mut st.hover, hit);
}

impl Themeable for TabBar {
    fn apply_theme(&mut self, panel_theme: PanelTheme) {
        let PanelTheme {
            is_dark,
            bg: theme_bg,
        } = panel_theme;
        let mut st = self.state.borrow_mut();
        st.is_dark = is_dark;
        st.theme_bg = ThemeRgb::from_tuple(theme_bg);
        let ctx_ptr = st.ctx_menu_ptr;
        drop(st);

        // Style context menu to match the main menu bar
        let mc = super::theme::menu_colors_from_bg(theme_bg);
        let mut ctx_menu = unsafe { MenuButton::from_widget_ptr(ctx_ptr) };
        ctx_menu.set_frame(fltk::enums::FrameType::FlatBox);
        ctx_menu.set_down_frame(fltk::enums::FrameType::FlatBox);
        ctx_menu.set_text_size(fltk::app::font_size());
        ctx_menu.set_color(mc.color);
        ctx_menu.set_text_color(mc.text_color);
        ctx_menu.set_selection_color(mc.selection_color);

        self.widget.redraw();
    }
}

impl TabBar {
    /// Ensure the active tab is visible by adjusting scroll offset.
    /// Call this after TabSwitch to auto-scroll to the active tab.
    pub fn ensure_active_visible(&mut self, active_id: Option<DocumentId>) {
        let Some(active_id) = active_id else { return };

        let mut st = self.state.borrow_mut();

        // Find the scrollable item index for this tab
        let mut scrollable_idx = 0;
        let mut i = 0;
        let mut current_group: Option<GroupId> = None;

        while i < st.tabs.len() {
            let tab_group = st.tabs[i].group_id;

            if tab_group != current_group {
                current_group = tab_group;

                if let Some(gid) = tab_group
                    && let Some(ginfo) = st.groups.iter().find(|g| g.id == gid)
                    && ginfo.collapsed
                {
                    // This is a collapsed group - count all tabs in it
                    let count = st.tabs[i..]
                        .iter()
                        .take_while(|t| t.group_id == Some(gid))
                        .count();
                    // Check if active tab is in this collapsed group
                    let in_group = st.tabs[i..i + count].iter().any(|t| t.id == active_id);
                    if in_group {
                        // Scroll to show this collapsed chip
                        if scrollable_idx < st.scroll_offset {
                            st.scroll_offset = scrollable_idx;
                        } else if scrollable_idx >= st.scroll_offset + st.visible_items
                            && st.visible_items > 0
                        {
                            st.scroll_offset = scrollable_idx.saturating_sub(st.visible_items - 1);
                        }
                        relayout(&mut st);
                        drop(st);
                        self.widget.redraw();
                        return;
                    }
                    scrollable_idx += 1;
                    i += count;
                    continue;
                }
            }

            // Check if this is the active tab
            if st.tabs[i].id == active_id {
                // Scroll to show this tab
                if scrollable_idx < st.scroll_offset {
                    st.scroll_offset = scrollable_idx;
                } else if scrollable_idx >= st.scroll_offset + st.visible_items
                    && st.visible_items > 0
                {
                    st.scroll_offset = scrollable_idx.saturating_sub(st.visible_items - 1);
                }
                relayout(&mut st);
                drop(st);
                self.widget.redraw();
                return;
            }

            scrollable_idx += 1;
            i += 1;
        }
    }

    /// Handle window resize - recalculate layout
    /// The width the tabs were last laid out for (T0142): equal to the
    /// widget's width once a resize has been followed. -1 while the state is
    /// borrowed.
    /// The narrowest this bar can be without hiding its one tab (T0143):
    /// `bar_min_width` with the current diff tab, if any.
    pub fn min_width(&self) -> i32 {
        self.state
            .try_borrow()
            .map_or(bar_min_width(&current_metrics(), 0), |st| {
                let diff = st.diff_tab.as_ref().map_or(0, |dt| {
                    natural_tab_width(&st.metrics, &dt.title, st.measure)
                });
                bar_min_width(&st.metrics, diff)
            })
    }

    pub fn layout_width(&self) -> i32 {
        self.state.try_borrow().map_or(-1, |st| st.widget_w)
    }

    /// Lay the tabs out for the widget's width. The widget's resize callback
    /// does it on every resize (T0142); this is for a caller that changed the
    /// width some other way.
    pub fn handle_resize(&mut self) {
        let w = self.widget.w();
        follow_width(&self.state, &mut self.widget, w);
    }

    /// Take the live metrics after the text size changed (T0147): the
    /// layout, the drawing and the hit test use them, and the bar's height
    /// in its Flex column follows at once.
    pub fn apply_text_size(&mut self) {
        let m = current_metrics();
        if let Ok(mut st) = self.state.try_borrow_mut() {
            st.metrics = m;
            relayout(&mut st);
        }
        match self
            .widget
            .parent()
            .and_then(|p| fltk::group::Flex::from_dyn_widget(&p))
        {
            Some(mut flex) => {
                flex.fixed(&self.widget, m.bar_height);
                flex.recalc();
            }
            None => {
                let (w, x, y) = (self.widget.w(), self.widget.x(), self.widget.y());
                self.widget.resize(x, y, w, m.bar_height);
            }
        }
        self.widget.redraw();
    }

    /// Set or update the diff tab in the tab bar
    pub fn set_diff_tab(&mut self, session_id: u32, title: &str, is_active: bool) {
        let mut st = self.state.borrow_mut();
        st.diff_tab = Some(DiffTabInfo {
            session_id,
            title: title.to_string(),
            is_active,
        });
        relayout(&mut st);
        drop(st);
        self.widget.redraw();
    }

    /// Clear (remove) the diff tab from the tab bar
    pub fn clear_diff_tab(&mut self) {
        let mut st = self.state.borrow_mut();
        if st.diff_tab.is_some() {
            st.diff_tab = None;
            relayout(&mut st);
            drop(st);
            self.widget.redraw();
        }
    }

    /// Get the session ID of the diff tab, if present
    pub fn diff_tab_session_id(&self) -> Option<u32> {
        self.state
            .borrow()
            .diff_tab
            .as_ref()
            .map(|dt| dt.session_id)
    }

    /// Check if the diff tab is currently active
    pub fn is_diff_tab_active(&self) -> bool {
        self.state
            .borrow()
            .diff_tab
            .as_ref()
            .is_some_and(|dt| dt.is_active)
    }
}

// --- Layout computation ---

/// Width in px of `text` drawn in `font` at `size`. The layout takes it as a
/// function, so it stays pure: unit tests pass a fake that needs no display.
type Measure = fn(&str, Font, i32) -> i32;

/// The real measure: FLTK's width of the text, as `draw::draw_text` draws it
/// (no `@` symbols).
fn fltk_measure(text: &str, font: Font, size: i32) -> i32 {
    draw::set_font(font, size);
    draw::width(text).ceil() as i32
}

/// A tab's own width: its label and close mark, with the mock's padding.
fn natural_tab_width(m: &TabBarMetrics, label: &str, measure: Measure) -> i32 {
    let label_w = measure(label, Font::Helvetica, m.tab_font_size);
    let close_w = measure(CLOSE_GLYPH, Font::Helvetica, m.close_font_size);
    m.tab_h_padding + label_w + m.close_gap + close_w + m.tab_h_padding
}

/// The expanded group's pill: its name, or a dot for an unnamed group.
fn group_label_width(m: &TabBarMetrics, name: &str, measure: Measure) -> i32 {
    let inner = if name.is_empty() {
        m.group_dot_radius * 2
    } else {
        measure(name, Font::HelveticaBold, m.group_font_size)
    };
    inner + m.chip_h_padding * 2
}

/// The collapsed group's chip text: "name (count)", or "(count)" after a dot.
fn collapsed_chip_text(name: &str, count: usize) -> String {
    if name.is_empty() {
        format!("({count})")
    } else {
        format!("{name} ({count})")
    }
}

fn collapsed_chip_width(m: &TabBarMetrics, name: &str, count: usize, measure: Measure) -> i32 {
    let text_w = measure(
        &collapsed_chip_text(name, count),
        Font::HelveticaBold,
        m.group_font_size,
    );
    let dot = if name.is_empty() {
        m.group_dot_radius * 2 + m.group_dot_gap
    } else {
        0
    };
    m.chip_h_padding * 2 + dot + text_w
}

/// The widest a tab may be so that every tab, at `min(own width, cap)`,
/// fits in `budget` px. `i32::MAX` when they all fit at their own width.
/// Narrow tabs keep their width; only the widest ones give some up.
fn fit_cap(naturals: &[i32], budget: i32) -> i32 {
    let mut sorted = naturals.to_vec();
    sorted.sort_unstable();
    let mut remaining = budget;
    for (k, width) in sorted.iter().enumerate() {
        let share = remaining / (sorted.len() - k) as i32;
        if *width > share {
            return share;
        }
        remaining -= width;
    }
    i32::MAX
}

/// A scrollable item (tab or collapsed group chip) for overflow calculation
#[derive(Clone)]
struct ScrollableItem {
    layout_item: LayoutItem,
    /// A tab's own width (fit to its label), or the chip's width
    width: i32,
    /// Whether this is a tab (true) or collapsed chip (false)
    is_tab: bool,
    /// The expanded group's pill that precedes this tab (if any)
    group_label: Option<LayoutItem>,
    /// Width of the pill (0 without one)
    group_label_width: i32,
}

impl ScrollableItem {
    /// Space before the item when another item precedes it: the mock puts
    /// 4 px before a pill and 2 px between tabs and chips.
    fn lead(&self, m: &TabBarMetrics) -> i32 {
        if self.group_label.is_some() {
            m.pill_gap
        } else {
            m.tab_gap
        }
    }

    /// The item's fixed width: everything but a tab's own body (its pill and
    /// the gap after it, or a chip's whole width).
    fn fixed_width(&self, m: &TabBarMetrics) -> i32 {
        let pill = if self.group_label.is_some() {
            self.group_label_width + m.pill_gap
        } else {
            0
        };
        if self.is_tab { pill } else { pill + self.width }
    }
}

/// Fixed width of a run of items: their pills, chips and the gaps between
/// them (the first item's lead is not counted).
fn fixed_run_width(m: &TabBarMetrics, items: &[ScrollableItem]) -> i32 {
    items
        .iter()
        .enumerate()
        .map(|(k, item)| item.fixed_width(m) + if k > 0 { item.lead(m) } else { 0 })
        .sum()
}

/// Own widths of the tabs in a run.
fn tab_naturals(items: &[ScrollableItem]) -> Vec<i32> {
    items.iter().filter(|i| i.is_tab).map(|i| i.width).collect()
}

fn compute_layout(st: &mut TabBarState) {
    st.layout.clear();
    let widget_w = st.widget_w;
    let measure = st.measure;

    if st.tabs.is_empty() && st.diff_tab.is_none() {
        // The + button only where it fits (T0143).
        if st.metrics.bar_pad_left + st.metrics.plus_size <= widget_w {
            st.layout.push(LayoutItem::PlusButton {
                x: st.metrics.bar_pad_left,
            });
        }
        st.total_items = 0;
        st.visible_items = 0;
        st.scroll_offset = 0;
        return;
    }

    // First pass: build scrollable items (tabs + collapsed chips) with their group labels
    let mut scrollable_items: Vec<ScrollableItem> = Vec::new();
    let mut current_group: Option<GroupId> = None;
    let mut i = 0;

    while i < st.tabs.len() {
        let tab_group = st.tabs[i].group_id;

        let mut grp_label: Option<LayoutItem> = None;
        let mut grp_label_w: i32 = 0;

        if tab_group != current_group {
            current_group = tab_group;

            if let Some(gid) = tab_group
                && let Some(ginfo) = st.groups.iter().find(|g| g.id == gid)
            {
                if ginfo.collapsed {
                    // Collapsed group is a single scrollable item
                    let count = st.tabs[i..]
                        .iter()
                        .take_while(|t| t.group_id == Some(gid))
                        .count();
                    let cw = collapsed_chip_width(&st.metrics, &ginfo.name, count, measure);
                    scrollable_items.push(ScrollableItem {
                        layout_item: LayoutItem::CollapsedChip {
                            group_id: gid,
                            x: 0,
                            width: cw,
                            count,
                            name: ginfo.name.clone(),
                            color: ginfo.color,
                        },
                        width: cw,
                        is_tab: false,
                        group_label: None,
                        group_label_width: 0,
                    });
                    i += count;
                    continue;
                } else {
                    // Group label precedes the first tab of this group
                    let lw = group_label_width(&st.metrics, &ginfo.name, measure);
                    grp_label = Some(LayoutItem::GroupLabel {
                        group_id: gid,
                        x: 0,
                        width: lw,
                    });
                    grp_label_w = lw;
                }
            }
        }

        // Tab is a scrollable item, as wide as its label
        scrollable_items.push(ScrollableItem {
            layout_item: LayoutItem::Tab {
                index: i,
                x: 0,
                width: 0,
            },
            width: natural_tab_width(&st.metrics, &st.tabs[i].display_name, measure),
            is_tab: true,
            group_label: grp_label,
            group_label_width: grp_label_w,
        });
        i += 1;
    }

    st.total_items = scrollable_items.len();

    // The diff tab (if present) sits before the + button, at its own width
    // up to st.metrics.diff_tab_max_width.
    let diff_tab_width = st.diff_tab.as_ref().map_or(0, |dt| {
        natural_tab_width(&st.metrics, &dt.title, measure).min(st.metrics.diff_tab_max_width)
    });
    let diff_tab_space = if diff_tab_width > 0 {
        diff_tab_width + st.metrics.tab_gap
    } else {
        0
    };

    // Space kept on the right for the + button (and the diff tab)
    let plus_btn_space = st.metrics.plus_left_gap
        + st.metrics.plus_size
        + st.metrics.plus_right_gap
        + diff_tab_space;

    // Scroll when the tabs do not fit even at the floor width
    let floor_width = fixed_run_width(&st.metrics, &scrollable_items)
        + tab_naturals(&scrollable_items)
            .iter()
            .map(|w| (*w).min(st.metrics.min_tab_width))
            .sum::<i32>();
    let needs_scroll = st.metrics.bar_pad_left + floor_width + plus_btn_space > widget_w;

    let arrow_slot = st.metrics.scroll_arrow_margin
        + st.metrics.scroll_arrow_width
        + st.metrics.scroll_arrow_margin;
    let start_x = if needs_scroll {
        arrow_slot
    } else {
        st.metrics.bar_pad_left
    };
    let right_arrow_space = if needs_scroll { arrow_slot } else { 0 };

    // Clamp scroll_offset to valid range
    // If scrolling is no longer needed, reset to 0 to show all tabs
    if !needs_scroll {
        st.scroll_offset = 0;
    } else if st.scroll_offset >= scrollable_items.len() {
        st.scroll_offset = scrollable_items.len().saturating_sub(1);
    }

    // Width available for the items (between the arrows and the + button).
    // Below zero the bar is too narrow even for its arrows: then it shows
    // neither arrows nor tabs, never one over another (T0143).
    let available = widget_w - start_x - right_arrow_space - plus_btn_space;
    let arrows_fit = !needs_scroll || available >= 0;

    // The cap on a tab's width: every tab fits at min(own, cap), the
    // widest tabs giving up width first. When scrolling, the cap is for
    // the run from scroll_offset, and never below the floor.
    let run = &scrollable_items[st.scroll_offset..];
    let cap = fit_cap(
        &tab_naturals(run),
        available - fixed_run_width(&st.metrics, run),
    );
    let cap = if needs_scroll {
        cap.max(st.metrics.min_tab_width)
    } else {
        cap
    };
    let width_of = |item: &ScrollableItem| {
        if item.is_tab {
            item.width.min(cap)
        } else {
            item.width
        }
    };

    // How many items of the run fit. None may: a bar narrower than its
    // minimum (a window manager that ignores the window's size range) shows
    // no tab rather than draw one under an arrow (T0143).
    let visible_count = if !arrows_fit {
        0
    } else if needs_scroll {
        let mut count = 0;
        let mut used = 0;
        for (k, item) in run.iter().enumerate() {
            let lead = if k > 0 { item.lead(&st.metrics) } else { 0 };
            let item_w =
                lead + item.fixed_width(&st.metrics) + if item.is_tab { width_of(item) } else { 0 };
            if used + item_w > available {
                break;
            }
            used += item_w;
            count += 1;
        }
        count
    } else {
        scrollable_items.len()
    };

    st.visible_items = visible_count;

    // Add scroll left arrow if needed
    if needs_scroll && arrows_fit {
        st.layout.push(LayoutItem::ScrollLeft {
            x: st.metrics.scroll_arrow_margin,
            enabled: st.scroll_offset > 0,
        });
    }

    // Add visible items
    let mut cursor_x = start_x;
    for (k, item) in scrollable_items
        .iter()
        .skip(st.scroll_offset)
        .take(visible_count)
        .enumerate()
    {
        if k > 0 {
            cursor_x += item.lead(&st.metrics);
        }

        // Add group label if present
        if let Some(LayoutItem::GroupLabel {
            group_id, width, ..
        }) = &item.group_label
        {
            st.layout.push(LayoutItem::GroupLabel {
                group_id: *group_id,
                x: cursor_x,
                width: *width,
            });
            cursor_x += *width + st.metrics.pill_gap;
        }

        // Add the item itself
        let width = width_of(item);
        match &item.layout_item {
            LayoutItem::Tab { index, .. } => {
                st.layout.push(LayoutItem::Tab {
                    index: *index,
                    x: cursor_x,
                    width,
                });
            }
            LayoutItem::CollapsedChip {
                group_id,
                count,
                name,
                color,
                ..
            } => {
                st.layout.push(LayoutItem::CollapsedChip {
                    group_id: *group_id,
                    x: cursor_x,
                    width,
                    count: *count,
                    name: name.clone(),
                    color: *color,
                });
            }
            _ => {}
        }
        cursor_x += width;
    }

    // Add scroll right arrow if needed - anchored to the right side
    if needs_scroll && arrows_fit {
        let can_scroll_right = st.scroll_offset + visible_count < scrollable_items.len();
        let right_arrow_x = widget_w
            - plus_btn_space
            - st.metrics.scroll_arrow_width
            - st.metrics.scroll_arrow_margin;
        st.layout.push(LayoutItem::ScrollRight {
            x: right_arrow_x,
            enabled: can_scroll_right,
        });
    }

    // The left edge free for the diff tab and the + button: after the left
    // arrow when it is shown, else after the left padding.
    let left_free = if needs_scroll && arrows_fit {
        arrow_slot
    } else {
        st.metrics.bar_pad_left
    };

    // Diff tab (if present) anchored before plus button, where it fits
    if diff_tab_width > 0 {
        let diff_x = widget_w
            - st.metrics.plus_right_gap
            - st.metrics.plus_size
            - st.metrics.plus_left_gap
            - diff_tab_width;
        if diff_x >= left_free {
            st.layout.push(LayoutItem::DiffTab {
                x: diff_x,
                width: diff_tab_width,
            });
        }
    }

    // Plus button anchored to the right edge, where it fits
    let plus_x = widget_w - st.metrics.plus_size - st.metrics.plus_right_gap;
    if plus_x >= left_free {
        st.layout.push(LayoutItem::PlusButton { x: plus_x });
    }
}

/// The narrowest a tab bar can be and still show its two scroll arrows, one
/// tab at `MIN_TAB_WIDTH`, and its buttons: the diff tab, `diff_tab_width`
/// wide (0 for none), and +. Below it, the bar drops tabs, then arrows, then
/// buttons from view rather than overlap them (T0143).
pub fn bar_min_width(m: &TabBarMetrics, diff_tab_width: i32) -> i32 {
    let arrow_slot = m.scroll_arrow_margin + m.scroll_arrow_width + m.scroll_arrow_margin;
    let diff_tab_space = if diff_tab_width > 0 {
        diff_tab_width.min(m.diff_tab_max_width) + m.tab_gap
    } else {
        0
    };
    2 * arrow_slot
        + m.min_tab_width
        + m.plus_left_gap
        + m.plus_size
        + m.plus_right_gap
        + diff_tab_space
}

// --- Hit-testing ---

/// Left edge of a tab's close box, `x` and `width` being the tab's. The box
/// sits where the mark is drawn: its centre is the mark's centre for a
/// 6 px mark, and it covers a wider or narrower one too.
fn close_box_x(m: &TabBarMetrics, x: i32, width: i32) -> i32 {
    x + width - m.tab_h_padding + m.close_box_overhang - m.close_box
}

fn in_close_box(m: &TabBarMetrics, x: i32, width: i32, wy: i32, mx: i32, my: i32) -> bool {
    let bx = close_box_x(m, x, width);
    let by = wy + m.close_box_top;
    mx >= bx && mx < bx + m.close_box && my >= by && my < by + m.close_box
}

fn hit_test_layout(
    m: &TabBarMetrics,
    items: &[LayoutItem],
    wy: i32,
    mx: i32,
    my: i32,
) -> HitResult {
    if my < wy || my >= wy + m.bar_height {
        return HitResult::None;
    }

    for item in items {
        match item {
            LayoutItem::Tab { index, x, width } => {
                if mx >= *x && mx < *x + *width {
                    return HitResult::Tab {
                        index: *index,
                        is_close: in_close_box(m, *x, *width, wy, mx, my),
                    };
                }
            }
            LayoutItem::GroupLabel { group_id, x, width } => {
                if mx >= *x && mx < *x + *width {
                    return HitResult::GroupLabel(*group_id);
                }
            }
            LayoutItem::CollapsedChip {
                group_id, x, width, ..
            } => {
                if mx >= *x && mx < *x + *width {
                    return HitResult::CollapsedChip(*group_id);
                }
            }
            LayoutItem::DiffTab { x, width } => {
                if mx >= *x && mx < *x + *width {
                    return HitResult::DiffTab {
                        is_close: in_close_box(m, *x, *width, wy, mx, my),
                    };
                }
            }
            LayoutItem::PlusButton { x } => {
                if mx >= *x && mx < *x + m.plus_size {
                    return HitResult::PlusButton;
                }
            }
            LayoutItem::ScrollLeft { x, .. } => {
                if mx >= *x && mx < *x + m.scroll_arrow_width {
                    return HitResult::ScrollLeft;
                }
            }
            LayoutItem::ScrollRight { x, .. } => {
                if mx >= *x && mx < *x + m.scroll_arrow_width {
                    return HitResult::ScrollRight;
                }
            }
        }
    }
    HitResult::None
}

// --- Colors ---

/// Theme colors for tab bar and menu bar styling.
pub struct ThemeColors {
    pub bar_bg: Color,
    pub active_bg: Color,
    pub inactive_bg: Color,
    pub active_text: Color,
    pub inactive_text: Color,
    pub close_hover_bg: Color,
    /// The new-tab button's ring: a step from the editor background, like
    /// the gutter (dark themes) or a shade darker (light themes).
    pub border: Color,
}

/// Calculate tab bar colors based on the editor's syntax theme background.
/// - Active tab: matches editor background (seamless transition)
/// - Bar background: slightly darker/lighter than editor
/// - Inactive tab: between active and bar background
///
/// Also used by menu bar styling to maintain visual consistency.
pub fn theme_colors_from_bg(theme_bg: &ThemeRgb) -> ThemeColors {
    let is_dark = theme_bg.brightness() < 128;

    // Active tab = editor background (creates seamless connection)
    let active_bg = theme_bg.to_fltk();

    // Bar background: darken for light themes, darken more for dark themes
    let bar_bg_rgb = if is_dark {
        theme_bg.darken(0.65) // Darker than editor
    } else {
        theme_bg.darken(0.85) // Slightly darker
    };
    let bar_bg = bar_bg_rgb.to_fltk();

    // Inactive tab: blend between active (editor) and bar background
    let inactive_bg_rgb = theme_bg.blend(&bar_bg_rgb, 0.5);
    let inactive_bg = inactive_bg_rgb.to_fltk();

    // Text colors based on brightness. An inactive tab's dim title reads
    // (4.5:1) on its tab, lightened just enough on a dark theme (T0179).
    let (active_text, inactive_text) = if is_dark {
        let dim = crate::ui::color::push_to_contrast(
            ThemeRgb::new(140, 140, 140),
            inactive_bg_rgb,
            4.5,
            true,
        );
        (fltk_rgb(230, 230, 230), dim.to_fltk())
    } else {
        (fltk_rgb(0, 0, 0), fltk_rgb(80, 80, 80))
    };

    // Close button hover: slightly different from inactive
    let close_hover_bg = if is_dark {
        theme_bg.lighten(0.15).to_fltk()
    } else {
        theme_bg.darken(0.78).to_fltk()
    };

    let border = if is_dark {
        theme_bg.lighten(0.07).to_fltk()
    } else {
        theme_bg.darken(0.77).to_fltk()
    };

    ThemeColors {
        bar_bg,
        active_bg,
        inactive_bg,
        active_text,
        inactive_text,
        close_hover_bg,
        border,
    }
}

// --- Truncation ---

/// `text` cut to `max_width` px at the tab font, with an ellipsis when it
/// had to be cut.
fn truncate_to_fit(m: &TabBarMetrics, text: &str, max_width: i32, measure: Measure) -> String {
    if max_width <= 0 {
        return String::new();
    }
    let width = |t: &str| measure(t, Font::Helvetica, m.tab_font_size);
    if width(text) <= max_width {
        return text.to_string();
    }

    let ellipsis = "...";
    if width(ellipsis) >= max_width {
        return ellipsis.to_string();
    }

    let chars: Vec<char> = text.chars().collect();
    for len in (1..chars.len()).rev() {
        let candidate: String = chars[..len].iter().collect();
        let full = format!("{candidate}{ellipsis}");
        if width(&full) <= max_width {
            return full;
        }
    }
    ellipsis.to_string()
}

// --- Drawing ---

/// A box with its two top corners rounded (radius `r`), over `under`: a
/// tab, a collapsed chip. The corners are T0157's (`corner_coverage`).
fn draw_rounded_top_rect(x: i32, y: i32, w: i32, h: i32, r: i32, color: Color, under: Color) {
    let b = RoundedBox {
        x,
        y,
        w,
        h,
        r,
        round_bottom: false,
    };
    draw_rounded_box(b, color, under);
}

/// A box with its four corners rounded (radius `r`), over `under`: a group
/// pill, the close mark's hover square, a scroll arrow.
fn draw_rounded_rect(x: i32, y: i32, w: i32, h: i32, r: i32, color: Color, under: Color) {
    let b = RoundedBox {
        x,
        y,
        w,
        h,
        r,
        round_bottom: true,
    };
    draw_rounded_box(b, color, under);
}

fn group_color_to_fltk(gc: GroupColor, is_dark: bool) -> Color {
    group_fill(gc, is_dark, false)
}

/// The fill of a group's pill, its collapsed chip and its tabs' underline,
/// under the group name's white text (T0180). The group's own color, as
/// it always was: the user chose to keep the original colors, so some
/// (yellow, orange) stay below 4.5:1 for the white name. Under the pointer
/// it is a slightly deeper tone of it (×0.85); it used to be +30 lighter,
/// which made the white name harder to read.
pub fn group_fill(gc: GroupColor, is_dark: bool, hovered: bool) -> Color {
    let (r, g, b) = if is_dark {
        gc.to_rgb_dark()
    } else {
        gc.to_rgb()
    };
    let fill = ThemeRgb::new(r, g, b);
    if hovered { fill.darken(0.85) } else { fill }.to_fltk()
}

/// The color of a tab's × (T0180): the tab's own text color while the
/// pointer is on the tab, the dim inactive text otherwise, and the full
/// text color on the hover square when the pointer is on the × itself.
pub fn close_mark_color(
    colors: &ThemeColors,
    tab_text: Color,
    tab_hovered: bool,
    mark_hovered: bool,
) -> Color {
    if mark_hovered {
        colors.active_text
    } else if tab_hovered {
        tab_text
    } else {
        colors.inactive_text
    }
}

/// Draw a tab's background: 1 px below the bar's top down to its bottom,
/// with small rounded top corners, over the bar's colour `under`. Active
/// and inactive tabs share the shape.
fn draw_tab_background(
    m: &TabBarMetrics,
    tx: i32,
    wy: i32,
    wh: i32,
    tab_width: i32,
    bg: Color,
    under: Color,
) {
    draw_rounded_top_rect(
        tx,
        wy + m.tab_top,
        tab_width,
        wh - m.tab_top,
        m.tab_corner_radius,
        bg,
        under,
    );
}

/// Draw a tab's title, truncated to leave room for the close mark.
fn draw_tab_title(m: &TabBarMetrics, label: &str, tx: i32, wy: i32, tab_width: i32, color: Color) {
    let close_w = fltk_measure(CLOSE_GLYPH, Font::Helvetica, m.close_font_size);
    let text_area_width = tab_width - m.tab_h_padding - m.close_gap - close_w - m.tab_h_padding;
    let display_text = truncate_to_fit(m, label, text_area_width, fltk_measure);

    draw::set_draw_color(color);
    draw::set_font(Font::Helvetica, m.tab_font_size);
    draw::draw_text(&display_text, tx + m.tab_h_padding, wy + m.tab_baseline);
}

/// What a tab's close slot shows (T0154).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseSlot {
    /// The `×`.
    Mark,
    /// The `×` on its hover square: the pointer is on the slot.
    HoveredMark,
    /// The dot of unsaved changes, in the `×`'s place.
    DirtyDot,
}

/// A dirty tab shows its dot in the close mark's slot. With the pointer on
/// the slot, any tab shows the mark on its hover square, so a click there
/// closes the tab as before (the unsaved-changes prompt included).
fn close_slot(is_dirty: bool, close_hovered: bool) -> CloseSlot {
    if close_hovered {
        CloseSlot::HoveredMark
    } else if is_dirty {
        CloseSlot::DirtyDot
    } else {
        CloseSlot::Mark
    }
}

/// Where the `×` starts: right after the label's room, `close_w` wide.
fn close_mark_x(m: &TabBarMetrics, tx: i32, tab_width: i32, close_w: i32) -> i32 {
    tx + tab_width - m.tab_h_padding - close_w
}

/// The dirty dot's square: `(x, y, diameter)`, `y` from the bar's top.
/// Centred on the `×`'s slot, and on its hover square.
fn dirty_dot_box(m: &TabBarMetrics, tx: i32, tab_width: i32, close_w: i32) -> (i32, i32, i32) {
    let d = m.dirty_dot_size;
    let x = close_mark_x(m, tx, tab_width, close_w) + (close_w - d) / 2;
    let y = m.close_hover_top + (m.close_hover_height - d) / 2;
    (x, y, d)
}

/// Draw a dirty tab's dot in the close mark's slot: a filled circle, one
/// primitive, in `color` (the tab's label colour, as the dot before the
/// name had: the user's choice, 2026-12-01).
fn draw_dirty_dot(m: &TabBarMetrics, tx: i32, wy: i32, tab_width: i32, color: Color) {
    let close_w = fltk_measure(CLOSE_GLYPH, Font::Helvetica, m.close_font_size);
    let (x, y, d) = dirty_dot_box(m, tx, tab_width, close_w);
    draw::set_draw_color(color);
    draw::draw_pie(x, wy + y, d, d, 0.0, 360.0);
}

/// Draw a tab's close mark, right after the label's room: the hover square
/// when `hover_bg` is set (over the tab's colour `tab_bg`), then the thin
/// `×` in `color`.
fn draw_close_button(
    m: &TabBarMetrics,
    tx: i32,
    wy: i32,
    tab_width: i32,
    hover_bg: Option<Color>,
    tab_bg: Color,
    color: Color,
) {
    let close_w = fltk_measure(CLOSE_GLYPH, Font::Helvetica, m.close_font_size);
    let mark_x = close_mark_x(m, tx, tab_width, close_w);
    if let Some(bg) = hover_bg {
        draw_rounded_rect(
            mark_x - m.close_hover_pad,
            wy + m.close_hover_top,
            close_w + 2 * m.close_hover_pad,
            m.close_hover_height,
            m.tab_corner_radius,
            bg,
            tab_bg,
        );
    }

    draw::set_draw_color(color);
    draw::set_font(Font::Helvetica, m.close_font_size);
    draw::draw_text(CLOSE_GLYPH, mark_x, wy + m.close_baseline);
}

/// Draw a scroll arrow button. A disabled arrow is drawn faded and never
/// highlighted, even while hovered.
fn draw_scroll_arrow(
    m: &TabBarMetrics,
    ax: i32,
    wy: i32,
    glyph: &str,
    enabled: bool,
    is_hover: bool,
    colors: &ThemeColors,
) {
    // 4 px inside the items' rows, below the bar's top gap
    let arrow_h = m.bar_height - m.bar_top_gap - 8;
    let arrow_y = wy + m.bar_top_gap + 4;
    let is_hover = is_hover && enabled;

    let bg = if is_hover {
        colors.close_hover_bg
    } else {
        colors.inactive_bg
    };
    draw_rounded_rect(
        ax,
        arrow_y,
        m.scroll_arrow_width,
        arrow_h,
        4,
        bg,
        colors.bar_bg,
    );

    let text_color = if !enabled {
        fltk_rgb(100, 100, 100)
    } else if is_hover {
        colors.active_text
    } else {
        colors.inactive_text
    };
    draw::set_draw_color(text_color);
    draw::set_font(Font::HelveticaBold, 14);
    draw::draw_text2(
        glyph,
        ax,
        arrow_y,
        m.scroll_arrow_width,
        arrow_h,
        Align::Center,
    );
}

fn draw_tab_bar(wid: &Widget, st: &TabBarState) {
    let wx = wid.x();
    let wy = wid.y();
    let ww = wid.w();
    let wh = wid.h();
    let colors = theme_colors_from_bg(&st.theme_bg);

    // Background
    draw::set_draw_color(colors.bar_bg);
    draw::draw_rectf(wx, wy, ww, wh);

    for item in &st.layout {
        match item {
            LayoutItem::Tab { index, x, width } => {
                let tx = wx + *x;
                let tab_width = *width;
                // Bounds-checked: skip drawing if the layout index is momentarily
                // stale versus the tab vector (T0040, sibling of T0020).
                let Some(tab) = st.tabs.get(*index) else {
                    continue;
                };

                let is_active = st.is_active(tab);
                let bg = if is_active {
                    colors.active_bg
                } else {
                    colors.inactive_bg
                };
                draw_tab_background(&st.metrics, tx, wy, wh, tab_width, bg, colors.bar_bg);

                // Group color underline
                if let Some(gid) = tab.group_id
                    && let Some(ginfo) = st.groups.iter().find(|g| g.id == gid)
                {
                    let gc = group_color_to_fltk(ginfo.color, st.is_dark);
                    draw::set_draw_color(gc);
                    draw::draw_rectf(
                        tx,
                        wy + wh - st.metrics.group_underline,
                        tab_width,
                        st.metrics.group_underline,
                    );
                }

                // Text label
                let text_color = if is_active {
                    colors.active_text
                } else {
                    colors.inactive_text
                };

                draw_tab_title(
                    &st.metrics,
                    &tab.display_name,
                    tx,
                    wy,
                    tab_width,
                    text_color,
                );

                // The close slot: the mark, highlighted while the pointer is on it,
                // or the dot of unsaved changes in its place (T0154)
                let (is_hovered_tab, close_hovered) = match st.hover {
                    HitResult::Tab {
                        index: hovered,
                        is_close,
                    } if hovered == *index => (true, is_close),
                    _ => (false, false),
                };
                // The mark is dim, as in the mock, until the pointer is on its tab
                let close_color =
                    close_mark_color(&colors, text_color, is_hovered_tab, close_hovered);
                match close_slot(tab.is_dirty, close_hovered) {
                    CloseSlot::DirtyDot => {
                        draw_dirty_dot(&st.metrics, tx, wy, tab_width, text_color);
                    }
                    slot => draw_close_button(
                        &st.metrics,
                        tx,
                        wy,
                        tab_width,
                        (slot == CloseSlot::HoveredMark).then_some(colors.close_hover_bg),
                        bg,
                        close_color,
                    ),
                }
            }
            LayoutItem::GroupLabel { group_id, x, width } => {
                let lx = wx + *x;
                let is_hover = st.hover == HitResult::GroupLabel(*group_id);
                if let Some(ginfo) = st.groups.iter().find(|g| g.id == *group_id) {
                    let pill_h = st.metrics.pill_height;
                    let pill_y = wy + wh - st.metrics.pill_bottom_gap - st.metrics.pill_height;

                    // Pill background (a deeper tone on hover)
                    let bg = group_fill(ginfo.color, st.is_dark, is_hover);
                    draw_rounded_rect(
                        lx,
                        pill_y,
                        *width,
                        pill_h,
                        st.metrics.pill_corner_radius,
                        bg,
                        colors.bar_bg,
                    );

                    if ginfo.name.is_empty() {
                        // Draw a white dot in the center
                        let dot_x = lx + *width / 2;
                        let dot_y = pill_y + pill_h / 2;
                        draw::set_draw_color(fltk_rgb(255, 255, 255));
                        draw::draw_pie(
                            dot_x - st.metrics.group_dot_radius,
                            dot_y - st.metrics.group_dot_radius,
                            st.metrics.group_dot_radius * 2,
                            st.metrics.group_dot_radius * 2,
                            0.0,
                            360.0,
                        );
                    } else {
                        // Draw group name
                        draw::set_draw_color(fltk_rgb(255, 255, 255));
                        draw::set_font(Font::HelveticaBold, st.metrics.group_font_size);
                        draw::draw_text(
                            &ginfo.name,
                            lx + st.metrics.chip_h_padding,
                            wy + st.metrics.chip_baseline,
                        );
                    }
                }
            }
            LayoutItem::CollapsedChip {
                group_id,
                x,
                width,
                count,
                name,
                color,
            } => {
                let cx = wx + *x;
                let chip_h = wh - st.metrics.bar_top_gap;
                let chip_y = wy + st.metrics.bar_top_gap;
                let is_hover = st.hover == HitResult::CollapsedChip(*group_id);

                let bg = group_fill(*color, st.is_dark, is_hover);
                draw_rounded_top_rect(
                    cx,
                    chip_y,
                    *width,
                    chip_h,
                    st.metrics.chip_corner_radius,
                    bg,
                    colors.bar_bg,
                );

                // Label: "name (count)", or a dot then "(count)"
                draw::set_draw_color(fltk_rgb(255, 255, 255));
                draw::set_font(Font::HelveticaBold, st.metrics.group_font_size);
                let mut text_x = cx + st.metrics.chip_h_padding;
                if name.is_empty() {
                    let dot_y = chip_y + (chip_h - st.metrics.group_dot_radius * 2) / 2;
                    draw::draw_pie(
                        text_x,
                        dot_y,
                        st.metrics.group_dot_radius * 2,
                        st.metrics.group_dot_radius * 2,
                        0.0,
                        360.0,
                    );
                    text_x += st.metrics.group_dot_radius * 2 + st.metrics.group_dot_gap;
                }
                draw::draw_text(
                    &collapsed_chip_text(name, *count),
                    text_x,
                    wy + st.metrics.chip_baseline,
                );
            }
            LayoutItem::DiffTab { x, width } => {
                if let Some(ref dt) = st.diff_tab {
                    let tx = wx + *x;
                    let tab_width = *width;

                    // Tab background; active matches the editor background
                    // with a subtle accent tint
                    let bg = if dt.is_active {
                        diff_tab_tint_from_bg(st.theme_bg.to_tuple(), st.is_dark)
                    } else {
                        colors.inactive_bg
                    };
                    draw_tab_background(&st.metrics, tx, wy, wh, tab_width, bg, colors.bar_bg);

                    // Text label
                    let text_color = if dt.is_active {
                        colors.active_text
                    } else {
                        colors.inactive_text
                    };
                    draw_tab_title(&st.metrics, &dt.title, tx, wy, tab_width, text_color);

                    // Close button: shown when active or hovered; hovering anywhere
                    // on the diff tab highlights it
                    let is_hover = matches!(st.hover, HitResult::DiffTab { .. });
                    if dt.is_active || is_hover {
                        draw_close_button(
                            &st.metrics,
                            tx,
                            wy,
                            tab_width,
                            is_hover.then_some(colors.close_hover_bg),
                            bg,
                            text_color,
                        );
                    }
                }
            }
            LayoutItem::PlusButton { x } => {
                // A ring in the theme's border colour around the editor
                // background, slightly highlighted while hovered
                let cx = wx + *x;
                let cy = wy + wh - st.metrics.plus_bottom_gap - st.metrics.plus_size;
                let is_hover = st.hover == HitResult::PlusButton;
                let fill = if is_hover {
                    colors.close_hover_bg
                } else {
                    colors.active_bg
                };
                draw::set_draw_color(colors.border);
                draw::draw_pie(
                    cx,
                    cy,
                    st.metrics.plus_size,
                    st.metrics.plus_size,
                    0.0,
                    360.0,
                );
                draw::set_draw_color(fill);
                draw::draw_pie(
                    cx + 1,
                    cy + 1,
                    st.metrics.plus_size - 2,
                    st.metrics.plus_size - 2,
                    0.0,
                    360.0,
                );
                let text_color = if is_hover {
                    colors.active_text
                } else {
                    colors.inactive_text
                };
                draw::set_draw_color(text_color);
                draw::set_font(Font::HelveticaBold, st.metrics.plus_font_size);
                draw::draw_text2(
                    "+",
                    cx,
                    cy,
                    st.metrics.plus_size,
                    st.metrics.plus_size,
                    Align::Center,
                );
            }
            LayoutItem::ScrollLeft { x, enabled } => {
                let is_hover = st.hover == HitResult::ScrollLeft;
                draw_scroll_arrow(
                    &st.metrics,
                    wx + *x,
                    wy,
                    "\u{25c0}",
                    *enabled,
                    is_hover,
                    &colors,
                );
            }
            LayoutItem::ScrollRight { x, enabled } => {
                let is_hover = st.hover == HitResult::ScrollRight;
                draw_scroll_arrow(
                    &st.metrics,
                    wx + *x,
                    wy,
                    "\u{25b6}",
                    *enabled,
                    is_hover,
                    &colors,
                );
            }
        }
    }

    // Draw drop indicator during drag
    if let (Some(_source), Some(ref drag_target)) = (st.drag_source, st.drag_target) {
        match drag_target {
            DragTarget::OnTab(target_idx) => {
                // Highlight the target tab — 50% blend of blue tint over tab background
                if let Some(item) = st
                    .layout
                    .iter()
                    .find(|it| matches!(it, LayoutItem::Tab { index, .. } if index == target_idx))
                    && let LayoutItem::Tab { x, width, .. } = item
                {
                    let is_active = st.tabs.get(*target_idx).is_some_and(|t| st.is_active(t));
                    let bg = if is_active {
                        colors.active_bg
                    } else {
                        colors.inactive_bg
                    };
                    let (br, bg_g, bb) = bg.to_rgb();
                    let (tr, tg, tb) = if st.is_dark {
                        (60u8, 120u8, 220u8)
                    } else {
                        (80u8, 160u8, 255u8)
                    };
                    // 50% blend: (bg + tint) / 2
                    let blended = fltk_rgb(
                        ((br as u16 + tr as u16) / 2) as u8,
                        ((bg_g as u16 + tg as u16) / 2) as u8,
                        ((bb as u16 + tb as u16) / 2) as u8,
                    );
                    draw_tab_background(
                        &st.metrics,
                        wx + *x,
                        wy,
                        wh,
                        *width,
                        blended,
                        colors.bar_bg,
                    );
                }
            }
            DragTarget::InsertAt(pos) => {
                // Draw vertical insertion line at the position
                let indicator_x = if let Some(item) = st
                    .layout
                    .iter()
                    .find(|it| matches!(it, LayoutItem::Tab { index, .. } if index == pos))
                {
                    // Insert before this visible tab
                    if let LayoutItem::Tab { x, .. } = item {
                        Some(wx + *x)
                    } else {
                        None
                    }
                } else if *pos > 0 {
                    // Check if previous tab is visible
                    if let Some(item) = st
                        .layout
                        .iter()
                        .find(|it| matches!(it, LayoutItem::Tab { index, .. } if *index == pos - 1))
                    {
                        if let LayoutItem::Tab { x, width, .. } = item {
                            Some(wx + *x + *width)
                        } else {
                            None
                        }
                    } else {
                        // Target tab is inside a collapsed group — find the chip
                        let target_group = st
                            .tabs
                            .get(*pos)
                            .or_else(|| st.tabs.get(pos - 1))
                            .and_then(|t| t.group_id);
                        target_group.and_then(|gid| {
                            st.layout.iter().find(|it| matches!(it, LayoutItem::CollapsedChip { group_id, .. } if *group_id == gid))
                                .map(|it| if let LayoutItem::CollapsedChip { x, width, .. } = it { wx + *x + *width } else { 0 })
                        })
                    }
                } else {
                    Some(wx)
                };
                if let Some(ix) = indicator_x {
                    let indicator_color = if st.is_dark {
                        fltk_rgb(100, 160, 255)
                    } else {
                        fltk_rgb(30, 100, 220)
                    };
                    draw::set_draw_color(indicator_color);
                    draw::draw_rectf(ix - 1, wy + st.metrics.tab_top, 3, wh - st.metrics.tab_top);
                }
            }
            DragTarget::OnCollapsedGroup(gid) => {
                // Highlight the collapsed chip with a blue tint
                if let Some(item) = st.layout.iter().find(|it| matches!(it, LayoutItem::CollapsedChip { group_id, .. } if group_id == gid))
                    && let LayoutItem::CollapsedChip { x, width, .. } = item {
                        let bg = colors.inactive_bg;
                        let (br, bg_g, bb) = bg.to_rgb();
                        let (tr, tg, tb) = if st.is_dark {
                            (60u8, 120u8, 220u8)
                        } else {
                            (80u8, 160u8, 255u8)
                        };
                        // 50% blend: (bg + tint) / 2
                        let blended = fltk_rgb(
                            ((br as u16 + tr as u16) / 2) as u8,
                            ((bg_g as u16 + tg as u16) / 2) as u8,
                            ((bb as u16 + tb as u16) / 2) as u8,
                        );
                        draw_rounded_top_rect(
                            wx + *x,
                            wy + st.metrics.bar_top_gap,
                            *width,
                            wh - st.metrics.bar_top_gap,
                            st.metrics.chip_corner_radius,
                            blended,
                            colors.bar_bg,
                        );
                    }
            }
        }
    }
}

// --- Context menu ---

/// The "Move to group" menu paths for `groups`, one per group, in order
/// (T0130). Each item reads as the group's name (an unnamed group shows
/// its colour): the name goes through `escape_menu_item`, so `/`, `&`, `@`,
/// `\` and a leading `_` are text, not menu syntax. FLTK merges two items
/// whose paths are equal once every `&` is removed (`compare()` in
/// Fl_Menu_add.cxx), so labels are told apart by that key: a later group
/// whose key is taken gets its colour, ` (Blue)`, or if that is taken too,
/// the lowest free number, ` (2)`.
fn move_to_group_items(groups: &[GroupInfo]) -> Vec<String> {
    let key = |label: &str| label.replace('&', "");
    let mut taken: HashSet<String> = HashSet::new();
    groups
        .iter()
        .map(|ginfo| {
            let named = !ginfo.name.is_empty();
            let base = if named {
                ginfo.name.clone()
            } else {
                ginfo.color.as_str().to_string()
            };
            let with_color = format!("{base} ({})", ginfo.color.as_str());
            let label = if !taken.contains(&key(&base)) {
                base
            } else if named && !taken.contains(&key(&with_color)) {
                with_color
            } else {
                (2..)
                    .map(|n| format!("{base} ({n})"))
                    .find(|candidate| !taken.contains(&key(candidate)))
                    .unwrap_or(base)
            };
            taken.insert(key(&label));
            format!("Move to group/{}", escape_menu_item(&label))
        })
        .collect()
}

/// Build the context menu (adds items) but does NOT call popup().
/// The caller must drop any RefCell borrows before calling popup()
/// because popup() runs a nested event loop that may re-enter the handler.
fn build_context_menu(
    st: &TabBarState,
    tab_index: Option<usize>,
    group_id: Option<GroupId>,
) -> MenuButton {
    let sender = st.sender;
    let mx = fltk::app::event_x();
    let my = fltk::app::event_y();
    // Reuse the pre-created MenuButton (parented to main window) so Wayland's
    // xdg_positioner can anchor the popup to the correct surface.
    let mut menu = unsafe { MenuButton::from_widget_ptr(st.ctx_menu_ptr) };
    menu.clear();
    menu.resize(mx, my, 1, 1);
    let sc = Shortcut::None;
    let fl = MenuFlag::Normal;

    if let Some(tab) = tab_index.and_then(|idx| st.tabs.get(idx)) {
        // Bounds-checked: a stale `tab_index` (tab closed since the hit-test)
        // falls through to the group branch instead of panicking (T0020).
        let tab_id = tab.id;

        if let Some(gid) = tab.group_id {
            menu.add_emit(
                "Remove from group",
                sc,
                fl,
                sender,
                Message::TabGroupRemoveTab(tab_id),
            );
            menu.add_emit("Rename group", sc, fl, sender, Message::TabGroupRename(gid));

            for color in GroupColor::ALL {
                let label = format!("Change color/{}", color.as_str());
                menu.add_emit(&label, sc, fl, sender, Message::TabGroupRecolor(gid, color));
            }

            menu.add_emit("Ungroup all", sc, fl, sender, Message::TabGroupDelete(gid));
            menu.add_emit("Close group", sc, fl, sender, Message::TabGroupClose(gid));
        } else {
            menu.add_emit(
                "Add to new group",
                sc,
                fl,
                sender,
                Message::TabGroupCreate(tab_id),
            );

            for (ginfo, label) in st.groups.iter().zip(move_to_group_items(&st.groups)) {
                menu.add_emit(
                    &label,
                    sc,
                    fl,
                    sender,
                    Message::TabGroupAddTab(tab_id, ginfo.id),
                );
            }
        }
    } else if let Some(gid) = group_id {
        menu.add_emit("Rename group", sc, fl, sender, Message::TabGroupRename(gid));

        for color in GroupColor::ALL {
            let label = format!("Change color/{}", color.as_str());
            menu.add_emit(&label, sc, fl, sender, Message::TabGroupRecolor(gid, color));
        }

        menu.add_emit("Ungroup all", sc, fl, sender, Message::TabGroupDelete(gid));
        menu.add_emit("Close group", sc, fl, sender, Message::TabGroupClose(gid));
    }

    menu
}

// --- Event handling ---

fn handle_tab_bar(wid: &mut Widget, event: Event, state: &Rc<RefCell<TabBarState>>) -> bool {
    match event {
        Event::Push => {
            let mx = fltk::app::event_x() - wid.x();
            let my = fltk::app::event_y();
            if let Ok(mut st) = state.try_borrow_mut() {
                st.pointer = Some((mx, my - wid.y()));
            }
            let st = state.borrow();
            let button = fltk::app::event_button();

            let hit = hit_test_layout(&st.metrics, &st.layout, wid.y(), mx, my);

            match hit {
                HitResult::PlusButton if button == 1 => {
                    let sender = st.sender;
                    drop(st);
                    sender.send(Message::FileNew);
                    true
                }
                HitResult::Tab { index, is_close } => {
                    // The hit index comes from the layout; guard against it being
                    // stale versus the tab vector (a tab closed since layout was
                    // built) so we never index out of bounds (T0020).
                    let Some((tab_id, group_id)) = st.tabs.get(index).map(|t| (t.id, t.group_id))
                    else {
                        return true;
                    };
                    let sender = st.sender;

                    if button == 3 {
                        // Right-click context menu — build menu while borrowed,
                        // then drop borrow before popup() (nested event loop).
                        drop(st);
                        let st2 = state.borrow();
                        let menu = build_context_menu(&st2, Some(index), group_id);
                        drop(st2);
                        menu.popup();
                        return true;
                    }

                    if button == 2 {
                        drop(st);
                        sender.send(Message::TabClose(tab_id));
                    } else if button == 1 {
                        if is_close {
                            drop(st);
                            sender.send(Message::TabClose(tab_id));
                        } else {
                            let mut st_mut = {
                                drop(st);
                                state.borrow_mut()
                            };
                            st_mut.drag_source = Some(DragSource::Tab(index));
                            st_mut.drag_target = None;
                            let sender = st_mut.sender;
                            drop(st_mut);
                            sender.send(Message::TabSwitch(tab_id));
                        }
                    }
                    true
                }
                HitResult::GroupLabel(gid) => {
                    let sender = st.sender;
                    if button == 1 {
                        drop(st);
                        sender.send(Message::TabGroupToggle(gid));
                    } else if button == 3 {
                        drop(st);
                        let st2 = state.borrow();
                        let menu = build_context_menu(&st2, None, Some(gid));
                        drop(st2);
                        menu.popup();
                    }
                    true
                }
                HitResult::CollapsedChip(gid) => {
                    if button == 1 {
                        let mut st_mut = {
                            drop(st);
                            state.borrow_mut()
                        };
                        st_mut.drag_source = Some(DragSource::Group(gid));
                        st_mut.drag_target = None;
                    } else if button == 3 {
                        drop(st);
                        let st2 = state.borrow();
                        let menu = build_context_menu(&st2, None, Some(gid));
                        drop(st2);
                        menu.popup();
                    }
                    true
                }
                HitResult::DiffTab { is_close } if button == 1 => {
                    if let Some(ref dt) = st.diff_tab {
                        let session_id = dt.session_id;
                        let sender = st.sender;
                        drop(st);
                        if is_close {
                            sender.send(Message::SplitViewReject(session_id));
                        } else {
                            sender.send(Message::DiffTabActivate(session_id));
                        }
                    }
                    true
                }
                HitResult::ScrollLeft if button == 1 => {
                    drop(st);
                    let mut st_mut = state.borrow_mut();
                    if st_mut.scroll_offset > 0 {
                        st_mut.scroll_offset -= 1;
                        relayout(&mut st_mut);
                        drop(st_mut);
                        wid.redraw();
                    }
                    true
                }
                HitResult::ScrollRight if button == 1 => {
                    drop(st);
                    let mut st_mut = state.borrow_mut();
                    let max_offset = st_mut.total_items.saturating_sub(st_mut.visible_items);
                    if st_mut.scroll_offset < max_offset {
                        st_mut.scroll_offset += 1;
                        relayout(&mut st_mut);
                        drop(st_mut);
                        wid.redraw();
                    }
                    true
                }
                _ => false,
            }
        }
        Event::Drag => {
            let mut st = state.borrow_mut();
            let source = match st.drag_source {
                Some(s) => s,
                None => return false,
            };
            let mx = fltk::app::event_x() - wid.x();
            let my = fltk::app::event_y();
            st.pointer = Some((mx, my - wid.y()));

            let new_target = match source {
                DragSource::Tab(src_idx) => {
                    match hit_test_layout(&st.metrics, &st.layout, wid.y(), mx, my) {
                        HitResult::Tab { index, .. } if index != src_idx => {
                            if let Some(LayoutItem::Tab { x, width, .. }) = st.layout.iter().find(
                                |it| matches!(it, LayoutItem::Tab { index: i, .. } if *i == index),
                            ) {
                                let relative_x = mx - *x;
                                let left_zone = *width * 25 / 100;
                                let right_zone = *width * 75 / 100;
                                if relative_x < left_zone {
                                    Some(DragTarget::InsertAt(index))
                                } else if relative_x > right_zone {
                                    Some(DragTarget::InsertAt(index + 1))
                                } else {
                                    Some(DragTarget::OnTab(index))
                                }
                            } else {
                                None
                            }
                        }
                        HitResult::CollapsedChip(gid) => {
                            // Check if source tab is not already in this group
                            let src_group = st.tabs.get(src_idx).and_then(|t| t.group_id);
                            if src_group != Some(gid) {
                                Some(DragTarget::OnCollapsedGroup(gid))
                            } else {
                                None
                            }
                        }
                        _ => None,
                    }
                }
                DragSource::Group(src_gid) => {
                    // Groups can only be reordered (InsertAt), not grouped into other tabs
                    match hit_test_layout(&st.metrics, &st.layout, wid.y(), mx, my) {
                        HitResult::Tab { index, .. } => {
                            // Don't allow dropping inside own group
                            let is_own = st
                                .tabs
                                .get(index)
                                .is_some_and(|t| t.group_id == Some(src_gid));
                            if is_own {
                                None
                            } else if let Some(LayoutItem::Tab { x, width, .. }) = st.layout.iter().find(|it| matches!(it, LayoutItem::Tab { index: i, .. } if *i == index)) {
                                let half = *width / 2;
                                if (mx - *x) < half {
                                    Some(DragTarget::InsertAt(index))
                                } else {
                                    Some(DragTarget::InsertAt(index + 1))
                                }
                            } else {
                                None
                            }
                        }
                        HitResult::CollapsedChip(gid) if gid != src_gid => {
                            // Find the first tab index of this collapsed group to use as insert point
                            if let Some(idx) = st.tabs.iter().position(|t| t.group_id == Some(gid))
                            {
                                if let Some(LayoutItem::CollapsedChip { x, width, .. }) = st.layout.iter().find(|it| matches!(it, LayoutItem::CollapsedChip { group_id, .. } if *group_id == gid)) {
                                    let half = *width / 2;
                                    if (mx - *x) < half {
                                        Some(DragTarget::InsertAt(idx))
                                    } else {
                                        // After the last tab of this group
                                        let last = st.tabs.iter().rposition(|t| t.group_id == Some(gid)).unwrap_or(idx);
                                        Some(DragTarget::InsertAt(last + 1))
                                    }
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        }
                        _ => None,
                    }
                }
            };

            if new_target != st.drag_target {
                st.drag_target = new_target;
                drop(st);
                wid.redraw();
            }
            true
        }
        Event::Released => {
            let mut st = state.borrow_mut();
            let source = st.drag_source.take();
            let target = st.drag_target.take();
            drop(st);
            wid.redraw();

            match (source, target) {
                (Some(src), Some(drag_target)) => {
                    let st = state.borrow();
                    let sender = st.sender;
                    match (src, drag_target) {
                        (DragSource::Tab(from), DragTarget::OnTab(target_idx)) => {
                            // Both indices were captured earlier; skip the drag if
                            // the tab vector shrank in between (T0020).
                            if let (Some(source), Some(target)) =
                                (st.tabs.get(from), st.tabs.get(target_idx))
                            {
                                let (source_id, target_id) = (source.id, target.id);
                                drop(st);
                                sender.send(Message::TabGroupByDrag(source_id, target_id));
                            }
                        }
                        (DragSource::Tab(from), DragTarget::InsertAt(to)) => {
                            // Check if we're inserting between tabs of the same group
                            // If so, the dragged tab should join that group
                            let Some(source_tab) = st.tabs.get(from) else {
                                drop(st);
                                return false; // stale source index — abandon drag (T0020)
                            };
                            let source_id = source_tab.id;

                            // Get group of tab before and after insertion point (excluding source)
                            let group_before = if to > 0 && to - 1 != from {
                                st.tabs.get(to - 1).and_then(|t| t.group_id)
                            } else if to > 1 && to - 1 == from {
                                // Skip source, check one more before
                                st.tabs.get(to - 2).and_then(|t| t.group_id)
                            } else {
                                None
                            };

                            let group_after = if to < st.tabs.len() && to != from {
                                st.tabs.get(to).and_then(|t| t.group_id)
                            } else if to + 1 < st.tabs.len() && to == from {
                                // Skip source, check one more after
                                st.tabs.get(to + 1).and_then(|t| t.group_id)
                            } else {
                                None
                            };

                            // Determine target group:
                            // Only join a group if dropping BETWEEN two tabs of the SAME group
                            // Dropping at the edge of a group should NOT auto-join
                            let target_group = match (group_before, group_after) {
                                (Some(gb), Some(ga)) if gb == ga => Some(gb),
                                _ => None,
                            };

                            // Get source group for comparison
                            let source_group = source_tab.group_id;

                            drop(st);

                            if from != to {
                                // Use atomic move+group operation to avoid clamp issues
                                if let Some(target_gid) = target_group {
                                    if source_group != Some(target_gid) {
                                        // Moving to a different group - use atomic operation
                                        sender.send(Message::TabMoveToGroup(
                                            source_id,
                                            to,
                                            Some(target_gid),
                                        ));
                                    } else {
                                        // Same group - just move
                                        sender.send(Message::TabMove(from, to));
                                    }
                                } else {
                                    // No target group
                                    if source_group.is_some() {
                                        // Leaving a group - use atomic operation to remove from group
                                        sender.send(Message::TabMoveToGroup(source_id, to, None));
                                    } else {
                                        // Not in a group, not joining one - simple move
                                        sender.send(Message::TabMove(from, to));
                                    }
                                }
                            }
                        }
                        (DragSource::Tab(from), DragTarget::OnCollapsedGroup(gid)) => {
                            // Dropping a tab onto a collapsed group → add to that group
                            let Some(source_tab) = st.tabs.get(from) else {
                                drop(st);
                                return false; // stale source index — abandon drag (T0020)
                            };
                            let source_id = source_tab.id;
                            // Find the last tab in the target group to insert after it
                            let last_in_group =
                                st.tabs.iter().rposition(|t| t.group_id == Some(gid));
                            let insert_pos = last_in_group.map_or(from, |i| i + 1);
                            drop(st);
                            // Use atomic operation to move and join group
                            sender.send(Message::TabMoveToGroup(source_id, insert_pos, Some(gid)));
                        }
                        (DragSource::Group(gid), DragTarget::InsertAt(to)) => {
                            drop(st);
                            sender.send(Message::TabGroupMove(gid, to));
                        }
                        _ => {}
                    }
                }
                (Some(DragSource::Group(gid)), None) => {
                    // Click without drag on collapsed chip → toggle expand
                    let st = state.borrow();
                    let sender = st.sender;
                    drop(st);
                    sender.send(Message::TabGroupToggle(gid));
                }
                _ => {}
            }
            false
        }
        // Accept the pointer: FLTK sends FL_MOVE only to a widget that took
        // FL_ENTER, and Move is what draws the hover (T0127).
        Event::Enter => true,
        Event::Move => {
            let mut st = state.borrow_mut();
            let mx = fltk::app::event_x() - wid.x();
            let my = fltk::app::event_y();
            st.pointer = Some((mx, my - wid.y()));

            let hit = hit_test_layout(&st.metrics, &st.layout, wid.y(), mx, my);
            if update_hover(&mut st.hover, hit) {
                drop(st);
                wid.redraw();
            }
            true
        }
        Event::Leave => {
            let mut st = state.borrow_mut();
            st.drag_source = None;
            st.drag_target = None;
            st.pointer = None;
            if update_hover(&mut st.hover, HitResult::None) {
                drop(st);
                wid.redraw();
            }
            false
        }
        Event::Hide => {
            // Hidden (e.g. the start page after the last tab closes), the bar
            // gets no Move/Leave, so the pointer position would go stale.
            if let Ok(mut st) = state.try_borrow_mut() {
                st.pointer = None;
                st.hover = HitResult::None;
            }
            false
        }
        _ => false,
    }
}

/// Checks that build the tab bar's FLTK widget, so they must run on the
/// process main thread. Called by `tests/fltk_main_thread.rs` (T0089); not
/// part of the public API.
#[doc(hidden)]
pub mod main_thread_checks {
    use super::*;
    use fltk::window::Window;

    /// T0127: the bar takes the pointer. FLTK sends `FL_MOVE` only to a
    /// widget that accepted `FL_ENTER` (`Fl_Group::handle` makes it the
    /// `belowmouse` widget); one that refuses it never sees the pointer
    /// move, so no tab, close mark, pill, chip or "+" is ever drawn hovered.
    pub fn tab_bar_accepts_the_pointer() {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let window = Window::new(0, 0, 400, bar_height(), None);
        let mut bar = TabBar::new(0, 0, 400, sender);
        window.end();
        assert!(
            bar.widget.handle_event(Event::Enter),
            "the tab bar refuses FL_ENTER, so FLTK never sends it FL_MOVE"
        );
    }

    /// T0130: on a real FLTK menu, "Move to group" holds one item per
    /// group. FLTK merges two paths that are equal once every '&' is
    /// removed (`compare()` in Fl_Menu_add.cxx), so `RD`, `R&D` and
    /// `R&&D` would be one item, as two `notes` would.
    pub fn move_to_group_has_one_item_per_group() {
        let names = ["RD", "R&D", "R&&D", "notes", "notes", "a/b", "a", "_x"];
        let groups: Vec<GroupInfo> = names
            .iter()
            .enumerate()
            .map(|(i, name)| GroupInfo {
                id: GroupId(i as u64),
                name: name.to_string(),
                color: GroupColor::Blue,
                collapsed: false,
            })
            .collect();
        let mut menu = MenuButton::new(0, 0, 1, 1, None);
        for path in move_to_group_items(&groups) {
            menu.add(&path, Shortcut::None, MenuFlag::Normal, |_| {});
        }
        let items: Vec<String> = (0..menu.size())
            .filter_map(|i| menu.at(i))
            .filter(|item| !item.is_submenu())
            .filter_map(|item| item.label())
            .filter(|label| !label.is_empty())
            .collect();
        assert_eq!(
            items.len(),
            names.len(),
            "one menu item per group; FLTK holds {items:?}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar at T0127's size, which the layout tests were written for.
    const M11: TabBarMetrics = metrics(11);

    /// T0180, the user's decision: at rest a group keeps its own color,
    /// exactly as before, and under the pointer it turns a deeper tone of
    /// it (×0.85), which gives the white name more contrast, never less.
    #[test]
    fn group_fill_keeps_the_group_color_and_darkens_under_the_pointer() {
        let white = (255, 255, 255);
        for is_dark in [false, true] {
            for gc in GroupColor::ALL {
                let (r, g, b) = if is_dark {
                    gc.to_rgb_dark()
                } else {
                    gc.to_rgb()
                };
                let rest = group_fill(gc, is_dark, false);
                assert_eq!(
                    rest.to_rgb(),
                    (r, g, b),
                    "{gc:?} (dark: {is_dark}) at rest is not the group's own color"
                );
                let hover = group_fill(gc, is_dark, true);
                assert_eq!(
                    hover,
                    ThemeRgb::new(r, g, b).darken(0.85).to_fltk(),
                    "{gc:?} (dark: {is_dark}) under the pointer is not its ×0.85 tone"
                );
                assert!(
                    crate::ui::color::wcag_contrast(white, hover.to_rgb())
                        > crate::ui::color::wcag_contrast(white, rest.to_rgb()),
                    "{gc:?} (dark: {is_dark}): white reads worse under the pointer"
                );
            }
        }
    }

    /// T0147: at 11 pt the metrics are T0127's constants, so the bar looks
    /// as it did at that size.
    #[test]
    fn tab_bar_metrics_at_11_are_the_old_constants() {
        let m = metrics(11);
        let old = [
            (m.bar_top_gap, 4),
            (m.items_height, 29),
            (m.bar_height, 33),
            (m.bar_pad_left, 4),
            (m.tab_top, 5),
            (m.tab_h_padding, 8),
            (m.tab_corner_radius, 2),
            (m.tab_gap, 2),
            (m.tab_font_size, 11),
            (m.tab_baseline, 21),
            (m.min_tab_width, 60),
            (m.close_gap, 4),
            (m.close_font_size, 10),
            (m.close_baseline, 22),
            (m.close_box, 14),
            (m.close_box_top, 12),
            (m.close_box_overhang, 4),
            (m.close_hover_pad, 2),
            (m.close_hover_top, 14),
            (m.close_hover_height, 9),
            (m.group_underline, 3),
            (m.group_font_size, 11),
            (m.chip_h_padding, 12),
            (m.chip_corner_radius, 4),
            (m.chip_baseline, 22),
            (m.pill_gap, 4),
            (m.pill_height, 21),
            (m.pill_bottom_gap, 4),
            (m.pill_corner_radius, 8),
            (m.group_dot_radius, 5),
            (m.group_dot_gap, 4),
            (m.plus_size, 20),
            (m.plus_right_gap, 8),
            (m.plus_bottom_gap, 2),
            (m.plus_left_gap, 8),
            (m.plus_font_size, 12),
            (m.scroll_arrow_width, 24),
            (m.diff_tab_max_width, 220),
            (m.scroll_arrow_margin, 6),
        ];
        for (k, (got, want)) in old.iter().enumerate() {
            assert_eq!(got, want, "value {k}");
        }
    }

    /// T0147: every size grows with the text, and the bar stays as tall as
    /// its tallest item.
    #[test]
    fn tab_bar_metrics_grow_with_the_text() {
        let mut last = metrics_for_setting(*TAB_FONT_SIZE_RANGE.start());
        for size in TAB_FONT_SIZE_RANGE.clone().skip(1) {
            let m = metrics_for_setting(size);
            assert!(m.items_height >= last.items_height, "{size}");
            assert!(m.plus_size >= last.plus_size, "{size}");
            assert!(
                m.pill_height + m.pill_bottom_gap <= m.items_height,
                "{size}: pill"
            );
            assert!(
                m.plus_size + m.plus_bottom_gap <= m.items_height,
                "{size}: +"
            );
            assert!(
                m.tab_baseline < m.bar_height - m.group_underline,
                "{size}: title"
            );
            last = m;
        }
    }

    fn group(id: u64, name: &str, color: GroupColor) -> GroupInfo {
        GroupInfo {
            id: GroupId(id),
            name: name.to_string(),
            color,
            collapsed: false,
        }
    }

    /// How FLTK reads a menu path: the submenu names, then the item, each
    /// as it is shown. First `Fl_Menu_::add`: `\` makes the next character
    /// literal, an unescaped `/` opens a submenu, and an unescaped leading
    /// `_` is a divider, not text. Then the label drawing: `&&` shows `&`
    /// and a single `&` underlines the next character (not shown itself);
    /// a leading single `@` makes the label a symbol, `@@` shows `@`.
    fn fltk_reads(path: &str) -> Vec<String> {
        let mut parts = vec![String::new()];
        let mut chars = path.chars().peekable();
        let mut at_start = true;
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    if let Some(next) = chars.next() {
                        parts.last_mut().unwrap().push(next);
                    }
                }
                '/' => {
                    parts.push(String::new());
                    at_start = true;
                    continue;
                }
                '_' if at_start => {} // a divider
                _ => parts.last_mut().unwrap().push(c),
            }
            at_start = false;
        }
        parts.into_iter().map(|part| shown(&part)).collect()
    }

    /// A label as FLTK draws it (see `fltk_reads`).
    fn shown(label: &str) -> String {
        if label.starts_with('@') && !label.starts_with("@@") {
            return format!("<symbol {label}>");
        }
        let mut out = String::new();
        let mut chars = label.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '&' if chars.peek() == Some(&'&') => {
                    chars.next();
                    out.push('&');
                }
                '&' => {} // the next character is underlined
                '@' if chars.peek() == Some(&'@') => {
                    chars.next();
                    out.push('@');
                }
                _ => out.push(c),
            }
        }
        out
    }

    /// T0130: a group name in "Move to group" is one item and reads as
    /// typed, whatever menu syntax it holds.
    #[test]
    fn move_to_group_items_read_as_typed() {
        let names = ["a/b", "R&D", "_x", "@x", "notes@home", "a\\b"];
        let groups: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(i, name)| group(i as u64, name, GroupColor::Blue))
            .collect();
        let items = move_to_group_items(&groups);
        let misread: Vec<_> = names
            .iter()
            .zip(&items)
            .filter(|(name, item)| fltk_reads(item) != ["Move to group", **name])
            .map(|(name, item)| format!("{name:?} -> {item:?} reads {:?}", fltk_reads(item)))
            .collect();
        assert!(
            misread.is_empty(),
            "misread group names:\n{}",
            misread.join("\n")
        );
    }

    /// T0130 (ferrispad-90's review): FLTK merges menu paths that are
    /// equal once every '&' is removed, so names that differ only by '&'
    /// are told apart like equal names.
    #[test]
    fn move_to_group_items_tell_ampersand_variants_apart() {
        let groups = [
            group(1, "RD", GroupColor::Blue),
            group(2, "R&D", GroupColor::Blue),
            group(3, "R&&D", GroupColor::Blue),
        ];
        let shown: Vec<_> = move_to_group_items(&groups)
            .iter()
            .map(|item| fltk_reads(item).join(" / "))
            .collect();
        assert_eq!(
            shown,
            [
                "Move to group / RD",
                "Move to group / R&D (Blue)",
                "Move to group / R&&D (2)",
            ]
        );
    }

    /// T0130: groups with the same name are distinct items; the colour,
    /// then a number, tells them apart. Unnamed groups show their colour.
    #[test]
    fn move_to_group_items_tell_equal_names_apart() {
        let groups = [
            group(1, "notes", GroupColor::Blue),
            group(2, "notes", GroupColor::Green),
            group(3, "notes", GroupColor::Green),
            group(4, "", GroupColor::Red),
            group(5, "", GroupColor::Red),
        ];
        let shown: Vec<_> = move_to_group_items(&groups)
            .iter()
            .map(|item| fltk_reads(item).join(" / "))
            .collect();
        assert_eq!(
            shown,
            [
                "Move to group / notes",
                "Move to group / notes (Green)",
                "Move to group / notes (2)",
                "Move to group / Red",
                "Move to group / Red (2)",
            ]
        );
    }

    /// A fake text measure, so the layout needs no display: 6 px per
    /// character, 7 in bold.
    fn fake_measure(text: &str, font: Font, _size: i32) -> i32 {
        let per_char = if font == Font::HelveticaBold { 7 } else { 6 };
        text.chars().count() as i32 * per_char
    }

    /// A tab bar state with `n` ungrouped tabs, 800px wide, nothing hovered.
    fn state_with_tabs(n: u64) -> TabBarState {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut st = TabBarState {
            tabs: Vec::new(),
            active_id: None,
            groups: Vec::new(),
            layout: Vec::new(),
            is_dark: false,
            theme_bg: ThemeRgb::new(255, 255, 255),
            hover: HitResult::None,
            pointer: None,
            diff_tab: None,
            drag_source: None,
            drag_target: None,
            sender,
            widget_w: 800,
            scroll_offset: 0,
            total_items: 0,
            visible_items: 0,
            ctx_menu_ptr: std::ptr::null_mut(),
            measure: fake_measure,
            metrics: metrics(11),
        };
        for i in 0..n {
            push_tab(&mut st, i);
        }
        compute_layout(&mut st);
        st
    }

    fn push_tab(st: &mut TabBarState, id: u64) {
        st.tabs.push(TabInfo {
            id: DocumentId(id),
            display_name: format!("Untitled {id}"),
            is_dirty: false,
            group_id: None,
        });
    }

    /// Centre of the `+` button in the current layout, widget-relative.
    fn plus_centre(st: &TabBarState) -> (i32, i32) {
        let x = st
            .layout
            .iter()
            .find_map(|it| match it {
                LayoutItem::PlusButton { x } => Some(*x),
                _ => None,
            })
            .expect("layout always has a + button");
        (x + M11.plus_size / 2, M11.bar_height / 2)
    }

    /// The laid-out tabs as (index, x, width), left to right.
    fn tab_boxes(st: &TabBarState) -> Vec<(usize, i32, i32)> {
        st.layout
            .iter()
            .filter_map(|it| match it {
                LayoutItem::Tab { index, x, width } => Some((*index, *x, *width)),
                _ => None,
            })
            .collect()
    }

    fn add_group(st: &mut TabBarState, id: u64, name: &str, collapsed: bool, tabs: &[usize]) {
        st.groups.push(GroupInfo {
            id: GroupId(id),
            name: name.to_string(),
            color: GroupColor::Orange,
            collapsed,
        });
        for &t in tabs {
            st.tabs[t].group_id = Some(GroupId(id));
        }
    }

    /// Each laid-out item's horizontal span [x, x + width), named.
    fn spans(st: &TabBarState) -> Vec<(String, i32, i32)> {
        st.layout
            .iter()
            .map(|it| match it {
                LayoutItem::Tab { index, x, width } => (format!("tab {index}"), *x, *width),
                LayoutItem::GroupLabel { x, width, .. } => ("group label".into(), *x, *width),
                LayoutItem::CollapsedChip { x, width, .. } => ("chip".into(), *x, *width),
                LayoutItem::DiffTab { x, width } => ("diff tab".into(), *x, *width),
                LayoutItem::PlusButton { x } => ("+".into(), *x, st.metrics.plus_size),
                LayoutItem::ScrollLeft { x, .. } => {
                    ("left arrow".into(), *x, st.metrics.scroll_arrow_width)
                }
                LayoutItem::ScrollRight { x, .. } => {
                    ("right arrow".into(), *x, st.metrics.scroll_arrow_width)
                }
            })
            .collect()
    }

    /// The parts of the bar that overlap or stick out of a `w`-wide bar.
    fn overlaps(st: &TabBarState, w: i32) -> Vec<String> {
        let spans = spans(st);
        let mut out = Vec::new();
        for (i, (a, ax, aw)) in spans.iter().enumerate() {
            if *ax < 0 || ax + aw > w {
                out.push(format!("{w} px: {a} [{ax}, {}) leaves the bar", ax + aw));
            }
            for (b, bx, bw) in &spans[i + 1..] {
                if *ax < bx + bw && *bx < ax + aw {
                    out.push(format!(
                        "{w} px: {a} [{ax}, {}) overlaps {b} [{bx}, {})",
                        ax + aw,
                        bx + bw
                    ));
                }
            }
        }
        out
    }

    /// Like `fake_measure`, but the text grows with its size, as a real font
    /// does: 6 px a character at 11 pt (7 bold), scaled and rounded.
    fn sized_measure(text: &str, font: Font, size: i32) -> i32 {
        (fake_measure(text, font, size) * size + 5) / 11
    }

    /// The text sizes the layout tests run at (T0147): both ends of the
    /// setting's range and its default.
    const SIZES: [u32; 3] = [
        *TAB_FONT_SIZE_RANGE.start(),
        DEFAULT_TAB_FONT_SIZE,
        *TAB_FONT_SIZE_RANGE.end(),
    ];

    /// A bar at text size `size` with every kind of item: an expanded group
    /// (its pill), a collapsed one (its chip), ungrouped tabs, a diff tab.
    fn every_item_at(size: u32) -> TabBarState {
        let mut st = state_with_tabs(8);
        st.metrics = metrics_for_setting(size);
        st.measure = sized_measure;
        add_group(&mut st, 1, "ui", false, &[0, 1]);
        add_group(&mut st, 2, "core", true, &[2, 3]);
        st.diff_tab = Some(DiffTabInfo {
            session_id: 1,
            title: "Review: tab sizes".into(),
            is_active: false,
        });
        compute_layout(&mut st);
        st
    }

    /// T0147: a hand-edited size outside the range is clamped to its ends.
    #[test]
    fn a_tab_text_size_out_of_range_is_clamped() {
        let (lo, hi) = (*TAB_FONT_SIZE_RANGE.start(), *TAB_FONT_SIZE_RANGE.end());
        assert_eq!(metrics_for_setting(0), metrics(lo as i32));
        assert_eq!(metrics_for_setting(lo - 1), metrics(lo as i32));
        assert_eq!(metrics_for_setting(hi + 1), metrics(hi as i32));
        assert_eq!(metrics_for_setting(u32::MAX), metrics(hi as i32));
    }

    /// T0147: at every text size and every width, the bar's parts never
    /// overlap and never leave the bar.
    #[test]
    fn every_text_size_lays_out_without_overlap() {
        let mut failures = Vec::new();
        for size in SIZES {
            let mut st = every_item_at(size);
            for w in (0..=1600).step_by(3) {
                st.widget_w = w;
                compute_layout(&mut st);
                failures.extend(
                    overlaps(&st, w)
                        .into_iter()
                        .map(|f| format!("{size} pt, {f}")),
                );
            }
        }
        failures.truncate(12);
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// T0147: at every text size, the close click lands where the `×` is
    /// drawn: its box is centred on the mark, covers it, stays inside the
    /// tab, and a click on the label still selects the tab.
    #[test]
    fn every_text_size_puts_the_close_box_on_the_mark() {
        let mut failures = Vec::new();
        for size in SIZES {
            let st = every_item_at(size);
            let m = st.metrics;
            let close_w = (st.measure)(CLOSE_GLYPH, Font::Helvetica, m.close_font_size);
            for (index, x, width) in tab_boxes(&st) {
                let mark = (
                    x + width - m.tab_h_padding - close_w,
                    x + width - m.tab_h_padding,
                );
                let bx = close_box_x(&m, x, width);
                let (by, bh) = (m.close_box_top, m.close_box);
                let what = format!("{size} pt, tab {index} [{x}, {})", x + width);
                if bx > mark.0 || bx + bh < mark.1 {
                    failures.push(format!(
                        "{what}: box [{bx}, {}) misses mark {mark:?}",
                        bx + bh
                    ));
                }
                if (2 * bx + bh - mark.0 - mark.1).abs() > 2 {
                    failures.push(format!(
                        "{what}: box [{bx}, {}) off the mark {mark:?}",
                        bx + bh
                    ));
                }
                if bx + bh > x + width || by < m.tab_top || by + bh > m.bar_height {
                    failures.push(format!("{what}: box leaves the tab"));
                }
                let centre = hit_test_layout(&m, &st.layout, 0, bx + bh / 2, by + bh / 2);
                if centre
                    != (HitResult::Tab {
                        index,
                        is_close: true,
                    })
                {
                    failures.push(format!("{what}: box centre hits {centre:?}"));
                }
                let label = (x + m.tab_h_padding + 1, m.tab_baseline - 2);
                let hit = hit_test_layout(&m, &st.layout, 0, label.0, label.1);
                if hit
                    != (HitResult::Tab {
                        index,
                        is_close: false,
                    })
                {
                    failures.push(format!("{what}: label hits {hit:?}"));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// T0143: at any width, the arrows, the tabs and the buttons never
    /// overlap: a bar too narrow for a tab shows none, and one too narrow
    /// for its arrows drops them, instead of drawing one over another.
    #[test]
    fn min_window_tab_bar_never_overlaps() {
        let mut failures = Vec::new();
        for diff in [false, true] {
            let mut st = state_with_tabs(5);
            if diff {
                st.diff_tab = Some(DiffTabInfo {
                    session_id: 1,
                    title: "Diff: main.rs".into(),
                    is_active: false,
                });
            }
            for w in 0..=400 {
                st.widget_w = w;
                compute_layout(&mut st);
                failures.extend(overlaps(&st, w));
            }
        }
        failures.truncate(12);
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// T0273: the diff tab is where it was after the last document closes, and
    /// it is there in the narrowest bar.
    #[test]
    fn min_window_tab_bar_shows_a_diff_tab_alone() {
        let [mut one, mut none] = [1, 0].map(|n| {
            let mut st = state_with_tabs(n);
            st.diff_tab = Some(DiffTabInfo {
                session_id: 1,
                title: "Diff: main.rs".into(),
                is_active: true,
            });
            st
        });
        let diff_w = natural_tab_width(&M11, "Diff: main.rs", none.measure);
        let buttons = |st: &TabBarState| {
            let mut spans = spans(st);
            spans.retain(|(k, _, _)| k == "diff tab" || k == "+");
            spans
        };
        for w in 0..=800 {
            one.widget_w = w;
            none.widget_w = w;
            compute_layout(&mut one);
            compute_layout(&mut none);
            assert!(overlaps(&none, w).is_empty(), "{:?}", overlaps(&none, w));
            if w >= bar_min_width(&M11, diff_w) {
                assert_eq!(spans(&none), buttons(&one), "{w} px");
                assert_eq!(spans(&none).len(), 2, "{w} px");
            }
        }
    }

    /// T0143: a diff tab's title can be any length (a plugin or an agent
    /// sets it); the tab, and the bar's minimum, stop at M11.diff_tab_max_width.
    #[test]
    fn min_window_a_long_diff_title_is_capped() {
        let title = format!("Diff: {}", "very_long_path/".repeat(30));
        let mut st = state_with_tabs(3);
        assert!(natural_tab_width(&M11, &title, st.measure) > 2000);
        st.diff_tab = Some(DiffTabInfo {
            session_id: 1,
            title,
            is_active: true,
        });
        compute_layout(&mut st);
        let diff = spans(&st)
            .into_iter()
            .find(|(k, _, _)| k == "diff tab")
            .expect("the diff tab is laid out at 800 px");
        assert!(
            diff.2 <= M11.diff_tab_max_width,
            "diff tab {} px wide",
            diff.2
        );
        assert!(
            bar_min_width(&M11, 5000)
                <= bar_min_width(&M11, 0) + M11.diff_tab_max_width + M11.tab_gap
        );
    }

    /// T0143: at its minimum width the bar shows both arrows, one whole tab
    /// and its buttons, none over another; one pixel less and the tab goes.
    #[test]
    fn min_window_tab_bar_shows_one_tab_at_its_minimum() {
        for diff in [None, Some("Diff: main.rs")] {
            let mut st = state_with_tabs(5);
            st.diff_tab = diff.map(|title| DiffTabInfo {
                session_id: 1,
                title: title.into(),
                is_active: false,
            });
            let diff_w = diff.map_or(0, |t| natural_tab_width(&M11, t, st.measure));
            let min = bar_min_width(&M11, diff_w);
            st.widget_w = min;
            compute_layout(&mut st);
            assert_eq!(
                tab_boxes(&st).len(),
                1,
                "one tab at {min} px (diff: {diff:?})"
            );
            assert!(overlaps(&st, min).is_empty(), "{:?}", overlaps(&st, min));
            let kinds: Vec<String> = spans(&st).into_iter().map(|(k, _, _)| k).collect();
            for part in ["left arrow", "right arrow", "+"] {
                assert!(
                    kinds.iter().any(|k| k == part),
                    "{part} missing at {min} px"
                );
            }
            st.widget_w = min - 1;
            compute_layout(&mut st);
            assert!(
                tab_boxes(&st).is_empty(),
                "a tab under an arrow at {} px",
                min - 1
            );
        }
    }

    #[test]
    fn bar_is_the_mock_under_a_top_gap() {
        // The mock's collapsed chip: 6 + 16.5 + 6 px, drawn as 29 rows,
        // under 4 px of space below the menu bar.
        assert_eq!(M11.items_height, 29);
        assert_eq!(M11.bar_height, 33);
    }

    #[test]
    fn a_tab_is_as_wide_as_its_label_and_close_mark() {
        let st = state_with_tabs(1);
        // "Untitled 0": 10 chars x 6 px; the mark: 6 px.
        let expected = 8 + 60 + 4 + 6 + 8;
        assert_eq!(tab_boxes(&st), vec![(0, M11.bar_pad_left, expected)]);
    }

    /// T0154: the dot of unsaved changes sits in the close mark's slot, so a
    /// tab keeps its width when its document becomes dirty, and its
    /// neighbours do not move while the user types.
    #[test]
    fn a_dirty_tab_is_as_wide_as_a_clean_one() {
        let mut st = state_with_tabs(3);
        let clean = tab_boxes(&st);
        st.tabs[1].is_dirty = true;
        compute_layout(&mut st);
        assert_eq!(tab_boxes(&st), clean);
    }

    /// T0154: what the close slot shows. A dirty tab shows its dot; with the
    /// pointer on the slot, any tab shows the mark on its hover square, so
    /// the click that closes it is where it was.
    #[test]
    fn the_close_slot_shows_the_dot_until_the_pointer_is_on_it() {
        assert_eq!(close_slot(false, false), CloseSlot::Mark);
        assert_eq!(close_slot(false, true), CloseSlot::HoveredMark);
        assert_eq!(close_slot(true, false), CloseSlot::DirtyDot);
        assert_eq!(close_slot(true, true), CloseSlot::HoveredMark);
    }

    /// T0154: at every text size the dirty dot sits in the mark's slot,
    /// centred on it and on the hover square, inside the tab, and a click on
    /// it is a click on the close box.
    #[test]
    fn every_text_size_puts_the_dirty_dot_in_the_close_slot() {
        let mut failures = Vec::new();
        for size in SIZES {
            let mut st = every_item_at(size);
            for tab in &mut st.tabs {
                tab.is_dirty = true;
            }
            compute_layout(&mut st);
            let m = st.metrics;
            let close_w = (st.measure)(CLOSE_GLYPH, Font::Helvetica, m.close_font_size);
            for (index, x, width) in tab_boxes(&st) {
                let what = format!("{size} pt, tab {index} [{x}, {})", x + width);
                let (dx, dy, d) = dirty_dot_box(&m, x, width, close_w);
                let mark = close_mark_x(&m, x, width, close_w);
                if d < 4 || d > m.close_hover_height {
                    failures.push(format!(
                        "{what}: dot {d} px, hover square {} px tall",
                        m.close_hover_height
                    ));
                }
                if (2 * dx + d - 2 * mark - close_w).abs() > 1 {
                    failures.push(format!(
                        "{what}: dot x {dx}+{d} off the mark at {mark}+{close_w}"
                    ));
                }
                if (2 * dy + d - 2 * m.close_hover_top - m.close_hover_height).abs() > 1 {
                    failures.push(format!("{what}: dot y {dy}+{d} off the hover square"));
                }
                if dx < x || dx + d > x + width || dy < m.tab_top || dy + d > m.bar_height {
                    failures.push(format!("{what}: dot leaves the tab"));
                }
                let hit = hit_test_layout(&m, &st.layout, 0, dx + d / 2, dy + d / 2);
                if hit
                    != (HitResult::Tab {
                        index,
                        is_close: true,
                    })
                {
                    failures.push(format!("{what}: the dot hits {hit:?}"));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn tabs_are_two_px_apart() {
        let st = state_with_tabs(3);
        let boxes = tab_boxes(&st);
        assert_eq!(boxes.len(), 3);
        for pair in boxes.windows(2) {
            let (_, x0, w0) = pair[0];
            let (_, x1, _) = pair[1];
            assert_eq!(x1 - (x0 + w0), M11.tab_gap, "gap between {pair:?}");
        }
    }

    #[test]
    fn the_pill_sits_four_px_from_its_neighbours() {
        // The mock: core (6) and plugins (3) collapsed, then ui expanded.
        let mut st = state_with_tabs(0);
        for id in 0..12 {
            push_tab(&mut st, id);
        }
        add_group(&mut st, 1, "core", true, &[0, 1, 2, 3, 4, 5]);
        add_group(&mut st, 2, "plugins", true, &[6, 7, 8]);
        add_group(&mut st, 3, "ui", false, &[9, 10, 11]);
        st.widget_w = 900;
        compute_layout(&mut st);

        let boxes: Vec<(&str, i32, i32)> = st
            .layout
            .iter()
            .filter_map(|it| match it {
                LayoutItem::CollapsedChip { x, width, .. } => Some(("chip", *x, *width)),
                LayoutItem::GroupLabel { x, width, .. } => Some(("pill", *x, *width)),
                LayoutItem::Tab { x, width, .. } => Some(("tab", *x, *width)),
                _ => None,
            })
            .collect();
        // Chip: 12 + text + 12, bold at 7 px a character.
        let core = 24 + "core (6)".len() as i32 * 7;
        let plugins = 24 + "plugins (3)".len() as i32 * 7;
        let pill = 24 + 2 * 7;
        let core_x = M11.bar_pad_left;
        let plugins_x = core_x + core + M11.tab_gap;
        let pill_x = plugins_x + plugins + M11.pill_gap;
        let tab_x = pill_x + pill + M11.pill_gap;
        assert_eq!(
            &boxes[..4],
            &[
                ("chip", core_x, core),
                ("chip", plugins_x, plugins),
                ("pill", pill_x, pill),
                ("tab", tab_x, boxes[3].2),
            ]
        );
        assert_eq!(boxes[4].1, tab_x + boxes[3].2 + M11.tab_gap);
    }

    #[test]
    fn the_plus_button_sits_eight_px_from_the_right_edge() {
        let st = state_with_tabs(2);
        let x = st
            .layout
            .iter()
            .find_map(|it| match it {
                LayoutItem::PlusButton { x } => Some(*x),
                _ => None,
            })
            .expect("layout always has a + button");
        assert_eq!(x + M11.plus_size + M11.plus_right_gap, st.widget_w);
    }

    #[test]
    fn fit_cap_shrinks_only_the_widest_tabs() {
        assert_eq!(fit_cap(&[50, 80, 120], 300), i32::MAX);
        // 50 keeps its width; 80 and 120 share the remaining 150.
        assert_eq!(fit_cap(&[50, 80, 120], 200), 75);
        assert_eq!(fit_cap(&[100, 100], 150), 75);
    }

    #[test]
    fn many_tabs_shrink_to_fit_then_scroll() {
        // Twelve 86 px tabs need 1054 px: at 800 px they shrink, no arrows.
        let st = state_with_tabs(12);
        let boxes = tab_boxes(&st);
        assert_eq!(boxes.len(), 12);
        assert!(
            !st.layout
                .iter()
                .any(|it| matches!(it, LayoutItem::ScrollLeft { .. }))
        );
        let last = boxes.last().map(|b| b.1 + b.2).unwrap_or_default();
        assert!(last + M11.plus_left_gap + M11.plus_size + M11.plus_right_gap <= st.widget_w);
        assert!(boxes.iter().all(|b| b.2 >= M11.min_tab_width && b.2 < 86));

        // Twenty would be under the floor: the bar scrolls instead.
        let st = state_with_tabs(20);
        assert!(
            st.layout
                .iter()
                .any(|it| matches!(it, LayoutItem::ScrollLeft { .. }))
        );
        assert!(tab_boxes(&st).iter().all(|b| b.2 >= M11.min_tab_width));
    }

    #[test]
    fn the_close_box_covers_the_mark() {
        let st = state_with_tabs(1);
        let (_, x, width) = tab_boxes(&st)[0];
        // The mark (6 px) is drawn ending 8 px before the tab's right edge,
        // between the items' rows 13 and 16 (under the bar's top gap).
        let mark_x = x + width - M11.tab_h_padding - 6;
        for (mx, my) in [
            (mark_x, M11.bar_top_gap + 13),
            (mark_x + 5, M11.bar_top_gap + 16),
        ] {
            assert_eq!(
                hit_test_layout(&M11, &st.layout, 0, mx, my),
                HitResult::Tab {
                    index: 0,
                    is_close: true
                },
                "({mx}, {my})"
            );
        }
        assert_eq!(
            hit_test_layout(
                &M11,
                &st.layout,
                0,
                x + M11.tab_h_padding,
                M11.bar_top_gap + 14
            ),
            HitResult::Tab {
                index: 0,
                is_close: false
            }
        );
    }

    #[test]
    fn a_label_too_long_for_its_tab_ends_in_an_ellipsis() {
        assert_eq!(
            truncate_to_fit(&M11, "editor.rs", 60, fake_measure),
            "editor.rs"
        );
        assert_eq!(
            truncate_to_fit(&M11, "editor.rs", 48, fake_measure),
            "edito..."
        );
        assert_eq!(truncate_to_fit(&M11, "editor.rs", 0, fake_measure), "");
    }

    #[test]
    fn hover_is_recomputed_after_rebuild() {
        // `+` is drawn hovered, but after the rebuild the pointer (unmoved)
        // is over the bar's empty space between the last tab and `+`.
        let mut st = state_with_tabs(1);
        st.hover = HitResult::PlusButton;
        st.pointer = Some((700, M11.bar_height / 2));
        push_tab(&mut st, 1);
        relayout(&mut st);
        assert_eq!(
            hit_test_layout(&M11, &st.layout, 0, 700, M11.bar_height / 2),
            HitResult::None,
            "test setup: the pointer must be over empty space"
        );
        assert_eq!(st.hover, HitResult::None);
    }

    #[test]
    fn plus_click_hovers_the_new_tab_under_the_pointer() {
        // With no tabs, `+` sits at the left edge; the pointer rests on it.
        let mut st = state_with_tabs(0);
        let old_plus = plus_centre(&st);
        st.pointer = Some(old_plus);
        update_hover(
            &mut st.hover,
            hit_test_layout(&M11, &st.layout, 0, old_plus.0, old_plus.1),
        );
        assert_eq!(st.hover, HitResult::PlusButton);

        // Clicking it opens a tab: `+` jumps to the right edge and the new
        // tab takes its old place, under the unmoved pointer.
        push_tab(&mut st, 0);
        relayout(&mut st);
        assert_ne!(plus_centre(&st), old_plus, "test setup: `+` must move");
        assert_eq!(
            st.hover,
            HitResult::Tab {
                index: 0,
                is_close: false
            }
        );
    }

    #[test]
    fn closing_a_tab_hovers_the_tab_that_slides_under_the_pointer() {
        // Pointer on the middle of the second of three equal-width tabs.
        let mut st = state_with_tabs(3);
        let Some((x, width)) = st.layout.iter().find_map(|it| match it {
            LayoutItem::Tab { index: 1, x, width } => Some((*x, *width)),
            _ => None,
        }) else {
            panic!("second tab is laid out");
        };
        st.pointer = Some((x + width / 2, M11.bar_height / 2));
        st.hover = HitResult::Tab {
            index: 1,
            is_close: false,
        };

        // Closing the first tab slides the third one under the pointer.
        st.tabs.remove(0);
        relayout(&mut st);
        assert_eq!(
            st.hover,
            HitResult::Tab {
                index: 1,
                is_close: false
            }
        );
        assert_eq!(st.tabs[1].id, DocumentId(2));
    }

    #[test]
    fn pointer_outside_the_bar_means_no_hover_after_rebuild() {
        // Every kind of stale hover is dropped, not only tab/group ones.
        for stale in [
            HitResult::Tab {
                index: 0,
                is_close: true,
            },
            HitResult::GroupLabel(GroupId(1)),
            HitResult::CollapsedChip(GroupId(1)),
            HitResult::DiffTab { is_close: false },
            HitResult::PlusButton,
            HitResult::ScrollLeft,
            HitResult::ScrollRight,
        ] {
            let mut st = state_with_tabs(1);
            st.hover = stale;
            st.pointer = None;
            relayout(&mut st);
            assert_eq!(st.hover, HitResult::None, "stale hover {stale:?} kept");
        }
    }

    #[test]
    fn hover_change_requests_redraw() {
        let mut hover = HitResult::None;
        assert!(update_hover(&mut hover, HitResult::PlusButton));
        assert_eq!(hover, HitResult::PlusButton);
        assert!(update_hover(&mut hover, HitResult::ScrollLeft));
        assert_eq!(hover, HitResult::ScrollLeft);
    }

    #[test]
    fn same_hover_skips_redraw() {
        let mut hover = HitResult::GroupLabel(GroupId(3));
        assert!(!update_hover(&mut hover, HitResult::GroupLabel(GroupId(3))));
        assert_eq!(hover, HitResult::GroupLabel(GroupId(3)));
    }

    #[test]
    fn moving_onto_close_button_of_same_tab_requests_redraw() {
        let mut hover = HitResult::Tab {
            index: 2,
            is_close: false,
        };
        let on_close = HitResult::Tab {
            index: 2,
            is_close: true,
        };
        assert!(update_hover(&mut hover, on_close));
        assert_eq!(hover, on_close);
    }

    #[test]
    fn moving_to_other_tab_or_group_requests_redraw() {
        let mut hover = HitResult::Tab {
            index: 0,
            is_close: false,
        };
        assert!(update_hover(
            &mut hover,
            HitResult::Tab {
                index: 1,
                is_close: false
            }
        ));
        let mut hover = HitResult::CollapsedChip(GroupId(1));
        assert!(update_hover(
            &mut hover,
            HitResult::CollapsedChip(GroupId(2))
        ));
        assert!(update_hover(&mut hover, HitResult::GroupLabel(GroupId(2))));
    }

    #[test]
    fn leave_clears_hover_once() {
        let mut hover = HitResult::DiffTab { is_close: true };
        // Event::Leave sets the hover to None
        assert!(update_hover(&mut hover, HitResult::None));
        assert_eq!(hover, HitResult::None);
        // A second Leave (nothing hovered) does not redraw
        assert!(!update_hover(&mut hover, HitResult::None));
    }
}
