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
use super::theme::{PanelTheme, Themeable, diff_tab_tint_from_bg};
use crate::app::{Document, DocumentId, GroupColor, GroupId, Message, TabGroup};
use crate::ui::menu::escape_menu_item;

// The geometry follows the editor mock on ferrispad.com (T0127), whose
// Tailwind classes are exact CSS pixels. Colours stay the theme's.

/// Space between the menu bar and the bar's tallest item: the mock's bar
/// sits right under its menu, which the user found too tight, so the bar
/// keeps master's few pixels above its items. Items stay bottom-aligned.
const BAR_TOP_GAP: i32 = 4;
/// The mock's bar: as tall as its tallest item, a collapsed group chip.
const ITEMS_HEIGHT: i32 = 29;
/// The whole bar: the top gap, then the mock's items.
pub const TAB_BAR_HEIGHT: i32 = BAR_TOP_GAP + ITEMS_HEIGHT;

/// Space before the first item (`pl-1`).
const BAR_PAD_LEFT: i32 = 4;

// Rows below are counted from the bar's top, gap included.

/// A tab starts 1 px below the items' top and reaches the bar's bottom:
/// 4 px of padding, the 16.5 px line and the 3 px group underline (`py-1`).
const TAB_TOP: i32 = BAR_TOP_GAP + 1;
/// Horizontal padding inside a tab (`px-2`).
const TAB_H_PADDING: i32 = 8;
/// Top corners of a tab (`rounded-t-sm`).
const TAB_CORNER_RADIUS: i32 = 2;
/// Between two tabs or chips (`ml-0.5`).
const TAB_GAP: i32 = 2;
const TAB_FONT_SIZE: i32 = 11;
/// The tab label's baseline, from the bar's top.
const TAB_BASELINE: i32 = BAR_TOP_GAP + 17;
/// The floor a tab shrinks to before the bar scrolls.
const MIN_TAB_WIDTH: i32 = 60;

/// The close mark: a 10 px `×`, 4 px after the label (`ml-1`).
const CLOSE_GLYPH: &str = "\u{00d7}";
const CLOSE_GAP: i32 = 4;
const CLOSE_FONT_SIZE: i32 = 10;
/// The close mark's baseline, from the bar's top.
const CLOSE_BASELINE: i32 = BAR_TOP_GAP + 18;
/// The square that takes the close click, centred on the mark.
const CLOSE_BOX: i32 = 14;
const CLOSE_BOX_TOP: i32 = BAR_TOP_GAP + 8;
/// The hover square drawn behind the mark: 2 px around it, rows 10-18 of
/// the bar, so it stays clear of the label 4 px to its left.
const CLOSE_HOVER_PAD: i32 = 2;
const CLOSE_HOVER_TOP: i32 = BAR_TOP_GAP + 10;
const CLOSE_HOVER_HEIGHT: i32 = 9;

/// The group colour under a grouped tab, inside it (`border-b-[3px]`).
const GROUP_UNDERLINE: i32 = 3;
/// Group chips and pills: 11 px bold white text.
const GROUP_FONT_SIZE: i32 = 11;
/// Horizontal padding of a chip or pill (`px-3`).
const CHIP_H_PADDING: i32 = 12;
/// Top corners of a collapsed group chip (`rounded-t`); the chip is as tall
/// as the bar.
const CHIP_CORNER_RADIUS: i32 = 4;
/// The baseline of chip and pill text, from the bar's top.
const CHIP_BASELINE: i32 = BAR_TOP_GAP + 18;
/// An expanded group's pill: 4 px from its neighbours (`ml-1`), 21 px tall,
/// 4 px above the bar's bottom (`mb-1`), fully rounded (`rounded-lg`).
const PILL_GAP: i32 = 4;
const PILL_HEIGHT: i32 = 21;
const PILL_BOTTOM_GAP: i32 = 4;
const PILL_CORNER_RADIUS: i32 = 8;
/// Unnamed groups show a dot instead of a name.
const GROUP_DOT_RADIUS: i32 = 5;
const GROUP_DOT_GAP: i32 = 4;

/// The new-tab button: a 20 px circle, 8 px from the right edge (`mr-2`) and
/// 2 px above the bottom (`mb-0.5`), with a 12 px bold `+`.
const PLUS_SIZE: i32 = 20;
const PLUS_RIGHT_GAP: i32 = 8;
const PLUS_BOTTOM_GAP: i32 = 2;
/// The least space between the last item and the button.
const PLUS_LEFT_GAP: i32 = 8;
const PLUS_FONT_SIZE: i32 = 12;

const SCROLL_ARROW_WIDTH: i32 = 24;
/// The widest the diff tab gets (T0143). Its title comes from a plugin or an
/// agent and can be any length; past this it ends in an ellipsis, as a
/// shrunk tab does.
const DIFF_TAB_MAX_WIDTH: i32 = 220;
const SCROLL_ARROW_MARGIN: i32 = 6;

struct TabInfo {
    id: DocumentId,
    display_name: String,
    is_dirty: bool,
    is_active: bool,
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
        }));

        let mut widget = Widget::new(x, y, w, TAB_BAR_HEIGHT, None);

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
        let diff_tab_active = st.diff_tab.as_ref().is_some_and(|dt| dt.is_active);
        let labels = crate::app::controllers::tabs::tab_labels(documents);
        for (doc, label) in documents.iter().zip(labels) {
            st.tabs.push(TabInfo {
                id: doc.id,
                display_name: label,
                is_dirty: doc.is_dirty(),
                is_active: !diff_tab_active && active_id == Some(doc.id),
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
        hit_test_layout(&st.layout, 0, mx, my)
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
        self.state.try_borrow().map_or(bar_min_width(0), |st| {
            let diff = st
                .diff_tab
                .as_ref()
                .map_or(0, |dt| natural_tab_width(&dt.title, st.measure));
            bar_min_width(diff)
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

    /// Set or update the diff tab in the tab bar
    pub fn set_diff_tab(&mut self, session_id: u32, title: &str, is_active: bool) {
        let mut st = self.state.borrow_mut();
        st.diff_tab = Some(DiffTabInfo {
            session_id,
            title: title.to_string(),
            is_active,
        });
        // When diff tab becomes active, deactivate all document tabs
        if is_active {
            for tab in &mut st.tabs {
                tab.is_active = false;
            }
        }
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

/// The label a tab draws: its name, after a dot when it has unsaved changes.
fn tab_label(tab: &TabInfo) -> String {
    if tab.is_dirty {
        format!("\u{25cf} {}", tab.display_name)
    } else {
        tab.display_name.clone()
    }
}

/// A tab's own width: its label and close mark, with the mock's padding.
fn natural_tab_width(label: &str, measure: Measure) -> i32 {
    let label_w = measure(label, Font::Helvetica, TAB_FONT_SIZE);
    let close_w = measure(CLOSE_GLYPH, Font::Helvetica, CLOSE_FONT_SIZE);
    TAB_H_PADDING + label_w + CLOSE_GAP + close_w + TAB_H_PADDING
}

/// The expanded group's pill: its name, or a dot for an unnamed group.
fn group_label_width(name: &str, measure: Measure) -> i32 {
    let inner = if name.is_empty() {
        GROUP_DOT_RADIUS * 2
    } else {
        measure(name, Font::HelveticaBold, GROUP_FONT_SIZE)
    };
    inner + CHIP_H_PADDING * 2
}

/// The collapsed group's chip text: "name (count)", or "(count)" after a dot.
fn collapsed_chip_text(name: &str, count: usize) -> String {
    if name.is_empty() {
        format!("({count})")
    } else {
        format!("{name} ({count})")
    }
}

fn collapsed_chip_width(name: &str, count: usize, measure: Measure) -> i32 {
    let text_w = measure(
        &collapsed_chip_text(name, count),
        Font::HelveticaBold,
        GROUP_FONT_SIZE,
    );
    let dot = if name.is_empty() {
        GROUP_DOT_RADIUS * 2 + GROUP_DOT_GAP
    } else {
        0
    };
    CHIP_H_PADDING * 2 + dot + text_w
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
    fn lead(&self) -> i32 {
        if self.group_label.is_some() {
            PILL_GAP
        } else {
            TAB_GAP
        }
    }

    /// The item's fixed width: everything but a tab's own body (its pill and
    /// the gap after it, or a chip's whole width).
    fn fixed_width(&self) -> i32 {
        let pill = if self.group_label.is_some() {
            self.group_label_width + PILL_GAP
        } else {
            0
        };
        if self.is_tab { pill } else { pill + self.width }
    }
}

/// Fixed width of a run of items: their pills, chips and the gaps between
/// them (the first item's lead is not counted).
fn fixed_run_width(items: &[ScrollableItem]) -> i32 {
    items
        .iter()
        .enumerate()
        .map(|(k, item)| item.fixed_width() + if k > 0 { item.lead() } else { 0 })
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

    if st.tabs.is_empty() {
        // The + button only where it fits (T0143).
        if BAR_PAD_LEFT + PLUS_SIZE <= widget_w {
            st.layout.push(LayoutItem::PlusButton { x: BAR_PAD_LEFT });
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
                    let cw = collapsed_chip_width(&ginfo.name, count, measure);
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
                    let lw = group_label_width(&ginfo.name, measure);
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
            width: natural_tab_width(&tab_label(&st.tabs[i]), measure),
            is_tab: true,
            group_label: grp_label,
            group_label_width: grp_label_w,
        });
        i += 1;
    }

    st.total_items = scrollable_items.len();

    // The diff tab (if present) sits before the + button, at its own width
    // up to DIFF_TAB_MAX_WIDTH.
    let diff_tab_width = st.diff_tab.as_ref().map_or(0, |dt| {
        natural_tab_width(&dt.title, measure).min(DIFF_TAB_MAX_WIDTH)
    });
    let diff_tab_space = if diff_tab_width > 0 {
        diff_tab_width + TAB_GAP
    } else {
        0
    };

    // Space kept on the right for the + button (and the diff tab)
    let plus_btn_space = PLUS_LEFT_GAP + PLUS_SIZE + PLUS_RIGHT_GAP + diff_tab_space;

    // Scroll when the tabs do not fit even at the floor width
    let floor_width = fixed_run_width(&scrollable_items)
        + tab_naturals(&scrollable_items)
            .iter()
            .map(|w| (*w).min(MIN_TAB_WIDTH))
            .sum::<i32>();
    let needs_scroll = BAR_PAD_LEFT + floor_width + plus_btn_space > widget_w;

    let arrow_slot = SCROLL_ARROW_MARGIN + SCROLL_ARROW_WIDTH + SCROLL_ARROW_MARGIN;
    let start_x = if needs_scroll {
        arrow_slot
    } else {
        BAR_PAD_LEFT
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
    let cap = fit_cap(&tab_naturals(run), available - fixed_run_width(run));
    let cap = if needs_scroll {
        cap.max(MIN_TAB_WIDTH)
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
            let lead = if k > 0 { item.lead() } else { 0 };
            let item_w = lead + item.fixed_width() + if item.is_tab { width_of(item) } else { 0 };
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
            x: SCROLL_ARROW_MARGIN,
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
            cursor_x += item.lead();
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
            cursor_x += *width + PILL_GAP;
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
        let right_arrow_x = widget_w - plus_btn_space - SCROLL_ARROW_WIDTH - SCROLL_ARROW_MARGIN;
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
        BAR_PAD_LEFT
    };

    // Diff tab (if present) anchored before plus button, where it fits
    if diff_tab_width > 0 {
        let diff_x = widget_w - PLUS_RIGHT_GAP - PLUS_SIZE - PLUS_LEFT_GAP - diff_tab_width;
        if diff_x >= left_free {
            st.layout.push(LayoutItem::DiffTab {
                x: diff_x,
                width: diff_tab_width,
            });
        }
    }

    // Plus button anchored to the right edge, where it fits
    let plus_x = widget_w - PLUS_SIZE - PLUS_RIGHT_GAP;
    if plus_x >= left_free {
        st.layout.push(LayoutItem::PlusButton { x: plus_x });
    }
}

/// The narrowest a tab bar can be and still show its two scroll arrows, one
/// tab at `MIN_TAB_WIDTH`, and its buttons: the diff tab, `diff_tab_width`
/// wide (0 for none), and +. Below it, the bar drops tabs, then arrows, then
/// buttons from view rather than overlap them (T0143).
pub fn bar_min_width(diff_tab_width: i32) -> i32 {
    let arrow_slot = SCROLL_ARROW_MARGIN + SCROLL_ARROW_WIDTH + SCROLL_ARROW_MARGIN;
    let diff_tab_space = if diff_tab_width > 0 {
        diff_tab_width.min(DIFF_TAB_MAX_WIDTH) + TAB_GAP
    } else {
        0
    };
    2 * arrow_slot + MIN_TAB_WIDTH + PLUS_LEFT_GAP + PLUS_SIZE + PLUS_RIGHT_GAP + diff_tab_space
}

// --- Hit-testing ---

/// Left edge of a tab's close box, `x` and `width` being the tab's. The box
/// sits where the mark is drawn: its centre is the mark's centre for a
/// 6 px mark, and it covers a wider or narrower one too.
fn close_box_x(x: i32, width: i32) -> i32 {
    x + width - TAB_H_PADDING + 4 - CLOSE_BOX
}

fn in_close_box(x: i32, width: i32, wy: i32, mx: i32, my: i32) -> bool {
    let bx = close_box_x(x, width);
    let by = wy + CLOSE_BOX_TOP;
    mx >= bx && mx < bx + CLOSE_BOX && my >= by && my < by + CLOSE_BOX
}

fn hit_test_layout(items: &[LayoutItem], wy: i32, mx: i32, my: i32) -> HitResult {
    if my < wy || my >= wy + TAB_BAR_HEIGHT {
        return HitResult::None;
    }

    for item in items {
        match item {
            LayoutItem::Tab { index, x, width } => {
                if mx >= *x && mx < *x + *width {
                    return HitResult::Tab {
                        index: *index,
                        is_close: in_close_box(*x, *width, wy, mx, my),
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
                        is_close: in_close_box(*x, *width, wy, mx, my),
                    };
                }
            }
            LayoutItem::PlusButton { x } => {
                if mx >= *x && mx < *x + PLUS_SIZE {
                    return HitResult::PlusButton;
                }
            }
            LayoutItem::ScrollLeft { x, .. } => {
                if mx >= *x && mx < *x + SCROLL_ARROW_WIDTH {
                    return HitResult::ScrollLeft;
                }
            }
            LayoutItem::ScrollRight { x, .. } => {
                if mx >= *x && mx < *x + SCROLL_ARROW_WIDTH {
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

    // Text colors based on brightness
    let (active_text, inactive_text) = if is_dark {
        (fltk_rgb(230, 230, 230), fltk_rgb(140, 140, 140))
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
fn truncate_to_fit(text: &str, max_width: i32, measure: Measure) -> String {
    if max_width <= 0 {
        return String::new();
    }
    let width = |t: &str| measure(t, Font::Helvetica, TAB_FONT_SIZE);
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

fn draw_rounded_top_rect(x: i32, y: i32, w: i32, h: i32, r: i32, color: Color) {
    draw::set_draw_color(color);
    draw::draw_rectf(x, y + r, w, h - r);
    draw::draw_rectf(x + r, y, w - 2 * r, r);
    draw::draw_pie(x, y, 2 * r, 2 * r, 90.0, 180.0);
    draw::draw_pie(x + w - 2 * r, y, 2 * r, 2 * r, 0.0, 90.0);
}

fn draw_rounded_rect(x: i32, y: i32, w: i32, h: i32, r: i32, color: Color) {
    draw::set_draw_color(color);
    // Center body
    draw::draw_rectf(x + r, y, w - 2 * r, h);
    // Left strip
    draw::draw_rectf(x, y + r, r, h - 2 * r);
    // Right strip
    draw::draw_rectf(x + w - r, y + r, r, h - 2 * r);
    // Four corners
    draw::draw_pie(x, y, 2 * r, 2 * r, 90.0, 180.0);
    draw::draw_pie(x + w - 2 * r, y, 2 * r, 2 * r, 0.0, 90.0);
    draw::draw_pie(x, y + h - 2 * r, 2 * r, 2 * r, 180.0, 270.0);
    draw::draw_pie(x + w - 2 * r, y + h - 2 * r, 2 * r, 2 * r, 270.0, 360.0);
}

fn group_color_to_fltk(gc: GroupColor, is_dark: bool) -> Color {
    let (r, g, b) = if is_dark {
        gc.to_rgb_dark()
    } else {
        gc.to_rgb()
    };
    fltk_rgb(r, g, b)
}

/// Draw a tab's background: 1 px below the bar's top down to its bottom,
/// with small rounded top corners. Active and inactive tabs share the shape.
fn draw_tab_background(tx: i32, wy: i32, wh: i32, tab_width: i32, bg: Color) {
    draw_rounded_top_rect(
        tx,
        wy + TAB_TOP,
        tab_width,
        wh - TAB_TOP,
        TAB_CORNER_RADIUS,
        bg,
    );
}

/// Draw a tab's title, truncated to leave room for the close mark.
fn draw_tab_title(label: &str, tx: i32, wy: i32, tab_width: i32, color: Color) {
    let close_w = fltk_measure(CLOSE_GLYPH, Font::Helvetica, CLOSE_FONT_SIZE);
    let text_area_width = tab_width - TAB_H_PADDING - CLOSE_GAP - close_w - TAB_H_PADDING;
    let display_text = truncate_to_fit(label, text_area_width, fltk_measure);

    draw::set_draw_color(color);
    draw::set_font(Font::Helvetica, TAB_FONT_SIZE);
    draw::draw_text(&display_text, tx + TAB_H_PADDING, wy + TAB_BASELINE);
}

/// Draw a tab's close mark, right after the label's room: the hover square
/// when `hover_bg` is set, then the thin `×` in `color`.
fn draw_close_button(tx: i32, wy: i32, tab_width: i32, hover_bg: Option<Color>, color: Color) {
    let close_w = fltk_measure(CLOSE_GLYPH, Font::Helvetica, CLOSE_FONT_SIZE);
    let mark_x = tx + tab_width - TAB_H_PADDING - close_w;
    if let Some(bg) = hover_bg {
        draw_rounded_rect(
            mark_x - CLOSE_HOVER_PAD,
            wy + CLOSE_HOVER_TOP,
            close_w + 2 * CLOSE_HOVER_PAD,
            CLOSE_HOVER_HEIGHT,
            TAB_CORNER_RADIUS,
            bg,
        );
    }

    draw::set_draw_color(color);
    draw::set_font(Font::Helvetica, CLOSE_FONT_SIZE);
    draw::draw_text(CLOSE_GLYPH, mark_x, wy + CLOSE_BASELINE);
}

/// Draw a scroll arrow button. A disabled arrow is drawn faded and never
/// highlighted, even while hovered.
fn draw_scroll_arrow(
    ax: i32,
    wy: i32,
    wh: i32,
    glyph: &str,
    enabled: bool,
    is_hover: bool,
    colors: &ThemeColors,
) {
    // 4 px inside the items' rows, below the bar's top gap
    let arrow_h = wh - BAR_TOP_GAP - 8;
    let arrow_y = wy + BAR_TOP_GAP + 4;
    let is_hover = is_hover && enabled;

    let bg = if is_hover {
        colors.close_hover_bg
    } else {
        colors.inactive_bg
    };
    draw_rounded_rect(ax, arrow_y, SCROLL_ARROW_WIDTH, arrow_h, 4, bg);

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
        SCROLL_ARROW_WIDTH,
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

                let bg = if tab.is_active {
                    colors.active_bg
                } else {
                    colors.inactive_bg
                };
                draw_tab_background(tx, wy, wh, tab_width, bg);

                // Group color underline
                if let Some(gid) = tab.group_id
                    && let Some(ginfo) = st.groups.iter().find(|g| g.id == gid)
                {
                    let gc = group_color_to_fltk(ginfo.color, st.is_dark);
                    draw::set_draw_color(gc);
                    draw::draw_rectf(tx, wy + wh - GROUP_UNDERLINE, tab_width, GROUP_UNDERLINE);
                }

                // Text label
                let text_color = if tab.is_active {
                    colors.active_text
                } else {
                    colors.inactive_text
                };

                draw_tab_title(&tab_label(tab), tx, wy, tab_width, text_color);

                // Close button: always drawn, highlighted while the pointer is on it
                let (is_hovered_tab, close_hovered) = match st.hover {
                    HitResult::Tab {
                        index: hovered,
                        is_close,
                    } if hovered == *index => (true, is_close),
                    _ => (false, false),
                };
                // The mark is dim, as in the mock, until the pointer is on its tab
                let close_color = if is_hovered_tab {
                    text_color
                } else {
                    colors.inactive_text
                };
                draw_close_button(
                    tx,
                    wy,
                    tab_width,
                    close_hovered.then_some(colors.close_hover_bg),
                    close_color,
                );
            }
            LayoutItem::GroupLabel { group_id, x, width } => {
                let lx = wx + *x;
                let is_hover = st.hover == HitResult::GroupLabel(*group_id);
                if let Some(ginfo) = st.groups.iter().find(|g| g.id == *group_id) {
                    let gc = group_color_to_fltk(ginfo.color, st.is_dark);
                    let pill_h = PILL_HEIGHT;
                    let pill_y = wy + wh - PILL_BOTTOM_GAP - PILL_HEIGHT;

                    // Pill background (slightly brighter on hover)
                    let bg = if is_hover {
                        let (r, g, b) = if st.is_dark {
                            ginfo.color.to_rgb_dark()
                        } else {
                            ginfo.color.to_rgb()
                        };
                        fltk_rgb(
                            r.saturating_add(30),
                            g.saturating_add(30),
                            b.saturating_add(30),
                        )
                    } else {
                        gc
                    };
                    draw_rounded_rect(lx, pill_y, *width, pill_h, PILL_CORNER_RADIUS, bg);

                    if ginfo.name.is_empty() {
                        // Draw a white dot in the center
                        let dot_x = lx + *width / 2;
                        let dot_y = pill_y + pill_h / 2;
                        draw::set_draw_color(fltk_rgb(255, 255, 255));
                        draw::draw_pie(
                            dot_x - GROUP_DOT_RADIUS,
                            dot_y - GROUP_DOT_RADIUS,
                            GROUP_DOT_RADIUS * 2,
                            GROUP_DOT_RADIUS * 2,
                            0.0,
                            360.0,
                        );
                    } else {
                        // Draw group name
                        draw::set_draw_color(fltk_rgb(255, 255, 255));
                        draw::set_font(Font::HelveticaBold, GROUP_FONT_SIZE);
                        draw::draw_text(&ginfo.name, lx + CHIP_H_PADDING, wy + CHIP_BASELINE);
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
                let chip_h = wh - BAR_TOP_GAP;
                let chip_y = wy + BAR_TOP_GAP;
                let is_hover = st.hover == HitResult::CollapsedChip(*group_id);

                let gc = group_color_to_fltk(*color, st.is_dark);
                let bg = if is_hover {
                    let (r, g, b) = if st.is_dark {
                        color.to_rgb_dark()
                    } else {
                        color.to_rgb()
                    };
                    fltk_rgb(
                        r.saturating_add(30),
                        g.saturating_add(30),
                        b.saturating_add(30),
                    )
                } else {
                    gc
                };
                draw_rounded_top_rect(cx, chip_y, *width, chip_h, CHIP_CORNER_RADIUS, bg);

                // Label: "name (count)", or a dot then "(count)"
                draw::set_draw_color(fltk_rgb(255, 255, 255));
                draw::set_font(Font::HelveticaBold, GROUP_FONT_SIZE);
                let mut text_x = cx + CHIP_H_PADDING;
                if name.is_empty() {
                    let dot_y = chip_y + (chip_h - GROUP_DOT_RADIUS * 2) / 2;
                    draw::draw_pie(
                        text_x,
                        dot_y,
                        GROUP_DOT_RADIUS * 2,
                        GROUP_DOT_RADIUS * 2,
                        0.0,
                        360.0,
                    );
                    text_x += GROUP_DOT_RADIUS * 2 + GROUP_DOT_GAP;
                }
                draw::draw_text(
                    &collapsed_chip_text(name, *count),
                    text_x,
                    wy + CHIP_BASELINE,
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
                    draw_tab_background(tx, wy, wh, tab_width, bg);

                    // Text label
                    let text_color = if dt.is_active {
                        colors.active_text
                    } else {
                        colors.inactive_text
                    };
                    draw_tab_title(&dt.title, tx, wy, tab_width, text_color);

                    // Close button: shown when active or hovered; hovering anywhere
                    // on the diff tab highlights it
                    let is_hover = matches!(st.hover, HitResult::DiffTab { .. });
                    if dt.is_active || is_hover {
                        draw_close_button(
                            tx,
                            wy,
                            tab_width,
                            is_hover.then_some(colors.close_hover_bg),
                            text_color,
                        );
                    }
                }
            }
            LayoutItem::PlusButton { x } => {
                // A ring in the theme's border colour around the editor
                // background, slightly highlighted while hovered
                let cx = wx + *x;
                let cy = wy + wh - PLUS_BOTTOM_GAP - PLUS_SIZE;
                let is_hover = st.hover == HitResult::PlusButton;
                let fill = if is_hover {
                    colors.close_hover_bg
                } else {
                    colors.active_bg
                };
                draw::set_draw_color(colors.border);
                draw::draw_pie(cx, cy, PLUS_SIZE, PLUS_SIZE, 0.0, 360.0);
                draw::set_draw_color(fill);
                draw::draw_pie(cx + 1, cy + 1, PLUS_SIZE - 2, PLUS_SIZE - 2, 0.0, 360.0);
                let text_color = if is_hover {
                    colors.active_text
                } else {
                    colors.inactive_text
                };
                draw::set_draw_color(text_color);
                draw::set_font(Font::HelveticaBold, PLUS_FONT_SIZE);
                draw::draw_text2("+", cx, cy, PLUS_SIZE, PLUS_SIZE, Align::Center);
            }
            LayoutItem::ScrollLeft { x, enabled } => {
                let is_hover = st.hover == HitResult::ScrollLeft;
                draw_scroll_arrow(wx + *x, wy, wh, "\u{25c0}", *enabled, is_hover, &colors);
            }
            LayoutItem::ScrollRight { x, enabled } => {
                let is_hover = st.hover == HitResult::ScrollRight;
                draw_scroll_arrow(wx + *x, wy, wh, "\u{25b6}", *enabled, is_hover, &colors);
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
                    let is_active = st.tabs.get(*target_idx).is_some_and(|t| t.is_active);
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
                    draw_tab_background(wx + *x, wy, wh, *width, blended);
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
                    draw::draw_rectf(ix - 1, wy + TAB_TOP, 3, wh - TAB_TOP);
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
                            wy + BAR_TOP_GAP,
                            *width,
                            wh - BAR_TOP_GAP,
                            CHIP_CORNER_RADIUS,
                            blended,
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

            let hit = hit_test_layout(&st.layout, wid.y(), mx, my);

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
                    match hit_test_layout(&st.layout, wid.y(), mx, my) {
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
                    match hit_test_layout(&st.layout, wid.y(), mx, my) {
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

            let hit = hit_test_layout(&st.layout, wid.y(), mx, my);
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
        let window = Window::new(0, 0, 400, TAB_BAR_HEIGHT, None);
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
            is_active: false,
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
        (x + PLUS_SIZE / 2, TAB_BAR_HEIGHT / 2)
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
                LayoutItem::PlusButton { x } => ("+".into(), *x, PLUS_SIZE),
                LayoutItem::ScrollLeft { x, .. } => ("left arrow".into(), *x, SCROLL_ARROW_WIDTH),
                LayoutItem::ScrollRight { x, .. } => ("right arrow".into(), *x, SCROLL_ARROW_WIDTH),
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

    /// T0143: a diff tab's title can be any length (a plugin or an agent
    /// sets it); the tab, and the bar's minimum, stop at DIFF_TAB_MAX_WIDTH.
    #[test]
    fn min_window_a_long_diff_title_is_capped() {
        let title = format!("Diff: {}", "very_long_path/".repeat(30));
        let mut st = state_with_tabs(3);
        assert!(natural_tab_width(&title, st.measure) > 2000);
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
        assert!(diff.2 <= DIFF_TAB_MAX_WIDTH, "diff tab {} px wide", diff.2);
        assert!(bar_min_width(5000) <= bar_min_width(0) + DIFF_TAB_MAX_WIDTH + TAB_GAP);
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
            let diff_w = diff.map_or(0, |t| natural_tab_width(t, st.measure));
            let min = bar_min_width(diff_w);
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
        assert_eq!(ITEMS_HEIGHT, 29);
        assert_eq!(TAB_BAR_HEIGHT, 33);
    }

    #[test]
    fn a_tab_is_as_wide_as_its_label_and_close_mark() {
        let st = state_with_tabs(1);
        // "Untitled 0": 10 chars x 6 px; the mark: 6 px.
        let expected = 8 + 60 + 4 + 6 + 8;
        assert_eq!(tab_boxes(&st), vec![(0, BAR_PAD_LEFT, expected)]);
    }

    #[test]
    fn an_unsaved_tab_makes_room_for_its_dot() {
        let mut st = state_with_tabs(1);
        let clean = tab_boxes(&st)[0].2;
        st.tabs[0].is_dirty = true;
        compute_layout(&mut st);
        // "● " adds two characters.
        assert_eq!(tab_boxes(&st)[0].2, clean + 12);
    }

    #[test]
    fn tabs_are_two_px_apart() {
        let st = state_with_tabs(3);
        let boxes = tab_boxes(&st);
        assert_eq!(boxes.len(), 3);
        for pair in boxes.windows(2) {
            let (_, x0, w0) = pair[0];
            let (_, x1, _) = pair[1];
            assert_eq!(x1 - (x0 + w0), TAB_GAP, "gap between {pair:?}");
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
        let core_x = BAR_PAD_LEFT;
        let plugins_x = core_x + core + TAB_GAP;
        let pill_x = plugins_x + plugins + PILL_GAP;
        let tab_x = pill_x + pill + PILL_GAP;
        assert_eq!(
            &boxes[..4],
            &[
                ("chip", core_x, core),
                ("chip", plugins_x, plugins),
                ("pill", pill_x, pill),
                ("tab", tab_x, boxes[3].2),
            ]
        );
        assert_eq!(boxes[4].1, tab_x + boxes[3].2 + TAB_GAP);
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
        assert_eq!(x + PLUS_SIZE + PLUS_RIGHT_GAP, st.widget_w);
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
        assert!(last + PLUS_LEFT_GAP + PLUS_SIZE + PLUS_RIGHT_GAP <= st.widget_w);
        assert!(boxes.iter().all(|b| b.2 >= MIN_TAB_WIDTH && b.2 < 86));

        // Twenty would be under the floor: the bar scrolls instead.
        let st = state_with_tabs(20);
        assert!(
            st.layout
                .iter()
                .any(|it| matches!(it, LayoutItem::ScrollLeft { .. }))
        );
        assert!(tab_boxes(&st).iter().all(|b| b.2 >= MIN_TAB_WIDTH));
    }

    #[test]
    fn the_close_box_covers_the_mark() {
        let st = state_with_tabs(1);
        let (_, x, width) = tab_boxes(&st)[0];
        // The mark (6 px) is drawn ending 8 px before the tab's right edge,
        // between the items' rows 13 and 16 (under the bar's top gap).
        let mark_x = x + width - TAB_H_PADDING - 6;
        for (mx, my) in [(mark_x, BAR_TOP_GAP + 13), (mark_x + 5, BAR_TOP_GAP + 16)] {
            assert_eq!(
                hit_test_layout(&st.layout, 0, mx, my),
                HitResult::Tab {
                    index: 0,
                    is_close: true
                },
                "({mx}, {my})"
            );
        }
        assert_eq!(
            hit_test_layout(&st.layout, 0, x + TAB_H_PADDING, BAR_TOP_GAP + 14),
            HitResult::Tab {
                index: 0,
                is_close: false
            }
        );
    }

    #[test]
    fn a_label_too_long_for_its_tab_ends_in_an_ellipsis() {
        assert_eq!(truncate_to_fit("editor.rs", 60, fake_measure), "editor.rs");
        assert_eq!(truncate_to_fit("editor.rs", 48, fake_measure), "edito...");
        assert_eq!(truncate_to_fit("editor.rs", 0, fake_measure), "");
    }

    #[test]
    fn hover_is_recomputed_after_rebuild() {
        // `+` is drawn hovered, but after the rebuild the pointer (unmoved)
        // is over the bar's empty space between the last tab and `+`.
        let mut st = state_with_tabs(1);
        st.hover = HitResult::PlusButton;
        st.pointer = Some((700, TAB_BAR_HEIGHT / 2));
        push_tab(&mut st, 1);
        relayout(&mut st);
        assert_eq!(
            hit_test_layout(&st.layout, 0, 700, TAB_BAR_HEIGHT / 2),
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
            hit_test_layout(&st.layout, 0, old_plus.0, old_plus.1),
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
        st.pointer = Some((x + width / 2, TAB_BAR_HEIGHT / 2));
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
