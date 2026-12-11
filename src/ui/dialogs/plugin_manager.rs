//! Plugin Manager dialog for viewing, enabling/disabling, and installing plugins.
//!
//! VSCode-inspired design with:
//! - Themed tabs and buttons
//! - Icon letter placeholders
//! - Compact row layout with truncated descriptions
//! - Three tabs: Installed, Official, Community

use crate::ui::color::fltk_rgb;
use fltk::{
    button::Button,
    enums::{Align, CallbackTrigger, Color, Font, FrameType},
    frame::Frame,
    group::{Group, Pack, PackType, Scroll, Tabs},
    input::Input,
    prelude::*,
    window::Window,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::app::plugins::loader::parse_plugin_toml_content;
use crate::app::plugins::{PluginManager, plugin_display_name};
use crate::app::services::plugin_registry::{
    AvailablePluginInfo, CommunityPluginInfo, PluginTier, determine_plugin_tier,
    fetch_community_init_lua, fetch_community_plugin_toml, fetch_community_registry_cached,
    fetch_plugin_registry_cached, install_community_plugin, install_plugin, is_plugin_installed,
    is_update_available, migrate_official_proofs, parse_github_url,
};
use crate::app::services::plugin_verify::{
    LuaScanResult, detects_text_change_hook, scan_lua_source,
};

use super::community_install::{CommunityInstallReview, show_community_install_dialog};
use super::{DialogTheme, SCROLLBAR_SIZE, show_themed_choice, show_themed_message};

// Layout constants
const DIALOG_WIDTH: i32 = 550;
const DIALOG_HEIGHT: i32 = 480;
const PADDING: i32 = 10;
const TAB_HEIGHT: i32 = 30;
const BUTTON_HEIGHT: i32 = 30;
const PLUGIN_ROW_HEIGHT: i32 = 70;
const SEARCH_HEIGHT: i32 = 25;
const SEARCH_MARGIN: i32 = 5;

// Row layout constants
const ICON_SIZE: i32 = 32;
const ICON_MARGIN: i32 = 8;
const ACTION_BUTTON_WIDTH: i32 = 80;

// Description truncation (approximate chars that fit)
const DESC_MAX_CHARS: usize = 60; // Increased due to wider rows

/// Result from the plugin manager dialog
#[derive(Debug, Clone)]
pub enum PluginManagerResult {
    /// User requested reload all
    ReloadAll,
    /// User made changes (toggles, installs, and/or uninstalls)
    Changed {
        toggled: Vec<(String, bool)>,
        installed: Vec<String>,
        uninstalled: Vec<UninstalledPlugin>,
    },
    /// Dialog closed with no changes
    Cancelled,
}

/// Determine the row width based on whether a vertical scrollbar is needed.
pub fn row_width_for_scroll(content_h: i32, viewport_h: i32, full_width: i32) -> i32 {
    if content_h > viewport_h {
        full_width - SCROLLBAR_SIZE
    } else {
        full_width
    }
}

fn adjust_pack_width(pack: &mut Pack, full_width: i32) {
    let viewport_h = pack.parent().map(|p| p.h()).unwrap_or(i32::MAX);
    let spacing = pack.spacing();
    let n = pack.children();
    let visible_count = (0..n)
        .filter_map(|i| pack.child(i))
        .filter(|c| c.visible())
        .count() as i32;
    let content_h: i32 = (0..n)
        .filter_map(|i| pack.child(i))
        .filter(|c| c.visible())
        .map(|c| c.h())
        .sum::<i32>()
        + spacing * (visible_count.max(1) - 1);
    let target_w = row_width_for_scroll(content_h, viewport_h, full_width);
    if pack.w() != target_w || pack.h() != content_h {
        pack.set_size(target_w, content_h);
        for i in 0..pack.children() {
            if let Some(mut child) = pack.child(i) {
                child.set_size(target_w, child.h());
            }
        }
        pack.redraw();
    }
}

fn create_placeholder_input(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    placeholder: &str,
    theme: &DialogTheme,
) -> Input {
    let mut input = theme.input().with_pos(x, y).with_size(w, h);

    // Enable FLTK's base class draw (renders input background, text, cursor),
    // then overlay placeholder text on top when the input is empty.
    let placeholder = placeholder.to_string();
    let dim_color = theme.text_dim;
    let text_size = input.text_size();
    input.super_draw(true);
    input.super_draw_first(true);
    input.draw(move |input| {
        // Base class already drew the input with cursor — just overlay placeholder
        if input.value().is_empty() {
            fltk::draw::set_draw_color(dim_color);
            fltk::draw::set_font(Font::Helvetica, text_size);
            fltk::draw::draw_text2(
                &placeholder,
                input.x() + 6,
                input.y(),
                input.w() - 12,
                input.h(),
                Align::Left | Align::Inside,
            );
        }
    });

    input
}

use super::{fit_text, truncate_text};

/// Get a color for the icon background based on the first letter
fn icon_color_for_letter(letter: char, is_dark: bool) -> Color {
    // Simple palette - 6 distinct colors that work in both dark and light
    let palette_dark: [(u8, u8, u8); 6] = [
        (100, 140, 180), // Blue-ish
        (140, 100, 160), // Purple-ish
        (100, 160, 140), // Teal-ish
        (160, 120, 100), // Brown-ish
        (140, 140, 100), // Olive-ish
        (160, 100, 120), // Rose-ish
    ];
    let palette_light: [(u8, u8, u8); 6] = [
        (70, 110, 150),
        (110, 70, 130),
        (70, 130, 110),
        (130, 90, 70),
        (110, 110, 70),
        (130, 70, 90),
    ];
    let idx = (letter.to_ascii_uppercase() as usize) % 6;
    let (r, g, b) = if is_dark {
        palette_dark[idx]
    } else {
        palette_light[idx]
    };
    fltk_rgb(r, g, b)
}

/// A plugin the user uninstalled in the dialog: its directory (what is
/// deleted) and its name (for the menu's clean-up).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstalledPlugin {
    pub dir: String,
    pub name: String,
}

/// An installed plugin as the Installed tab lists it.
pub struct InstalledPluginEntry {
    /// The plugin's directory under the plugins directory.
    pub dir: String,
    /// Why FerrisPad did not load it, or `None` for a loaded plugin (T0177).
    /// A refused plugin is listed by its directory, with this reason and
    /// an Uninstall button only.
    pub refused: Option<String>,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    /// Trust tier, from the plugin's `.source` file.
    pub tier: PluginTier,
}

/// An official registry plugin and its local install state, as the Official
/// tab lists it.
pub struct OfficialPluginEntry {
    pub info: AvailablePluginInfo,
    pub already_installed: bool,
    pub update_available: bool,
}

/// The Plugin Manager's window and widgets, built but not shown (a seam for
/// the layout tests).
///
/// The Installed and Official tabs hold their rows; the Community tab holds
/// only its loading label, since its rows are fetched when the tab is first
/// opened.
pub struct PluginManagerDialogUi {
    pub dialog: Window,
    pub tabs: Tabs,
    pub search_installed_input: Input,
    pub search_official_input: Input,
    /// The Community tab's search field.
    pub search_input: Input,
    pub url_input: Input,
    pub url_install_btn: Button,
    /// The Community tab's row container (empty but for `loading_label`).
    pub pack_community: Pack,
    pub loading_label: Frame,
    pub reload_btn: Button,
    pub close_btn: Button,
    /// State shared by the rows, which `show_plugin_manager_dialog` reads back.
    row_ctx: PluginRowContext,
}

/// Build the Plugin Manager with `installed_plugins` on the Installed tab and
/// the `official` registry listing (or the error fetching it) on the Official
/// tab.
pub fn build_plugin_manager_dialog(
    theme: &DialogTheme,
    installed_plugins: &[InstalledPluginEntry],
    official: Result<&[OfficialPluginEntry], &str>,
) -> PluginManagerDialogUi {
    let theme = *theme;

    // Built top-level even if another group is current (T0058).
    let top_level = super::TopLevelScope::new();
    let mut dialog = Window::default()
        .with_size(DIALOG_WIDTH, DIALOG_HEIGHT)
        .with_label("Plugin Manager")
        .center_screen();
    dialog.set_color(theme.bg);

    // Track toggled plugins
    let toggles: Rc<RefCell<Vec<(String, bool)>>> = Rc::new(RefCell::new(Vec::new()));

    // Track installed plugins
    let installed: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

    // Track uninstalled plugins
    let uninstalled: Rc<RefCell<Vec<UninstalledPlugin>>> = Rc::new(RefCell::new(Vec::new()));

    // Cross-tab sync: map of plugin name -> Available tab button (to update on uninstall)
    let available_buttons: Rc<RefCell<HashMap<String, Button>>> =
        Rc::new(RefCell::new(HashMap::new()));

    // Cross-tab sync: map of plugin name -> Community tab button (to update on uninstall)
    let community_buttons: Rc<RefCell<HashMap<String, Button>>> =
        Rc::new(RefCell::new(HashMap::new()));

    // Cross-tab sync: map of plugin name -> Installed tab row (to hide on update)
    let installed_rows: Rc<RefCell<HashMap<String, Group>>> = Rc::new(RefCell::new(HashMap::new()));

    // Create tabs
    let tabs_y = PADDING;
    let tabs_height = DIALOG_HEIGHT - PADDING * 3 - BUTTON_HEIGHT - 10;
    let mut tabs = Tabs::default()
        .with_pos(PADDING, tabs_y)
        .with_size(DIALOG_WIDTH - PADDING * 2, tabs_height);
    theme.style_tabs(&mut tabs);

    // ============ INSTALLED TAB ============
    let mut installed_group = Group::default()
        .with_pos(PADDING, tabs_y + TAB_HEIGHT)
        .with_size(DIALOG_WIDTH - PADDING * 2, tabs_height - TAB_HEIGHT)
        .with_label("Installed");
    installed_group.set_label_color(theme.text);
    // Child group color should match active tab color so panel blends with tab
    installed_group.set_color(theme.tab_active_bg);

    // Search bar for installed tab
    let search_installed_y = tabs_y + TAB_HEIGHT + SEARCH_MARGIN;
    let search_installed_w = DIALOG_WIDTH - PADDING * 2 - 10;
    let mut search_installed_input = create_placeholder_input(
        PADDING + 5,
        search_installed_y,
        search_installed_w,
        SEARCH_HEIGHT,
        "Search installed plugins...",
        &theme,
    );

    // Original working scroll/pack positions (shifted down for search bar)
    let scroll_installed_y = search_installed_y + SEARCH_HEIGHT + SEARCH_MARGIN;
    let scroll_installed_h = tabs_height - TAB_HEIGHT - 10 - SEARCH_HEIGHT - SEARCH_MARGIN * 2;
    let mut scroll_installed = Scroll::default()
        .with_pos(PADDING + 5, scroll_installed_y)
        .with_size(DIALOG_WIDTH - PADDING * 2 - 10, scroll_installed_h);
    scroll_installed.set_color(theme.bg);
    scroll_installed.set_type(fltk::group::ScrollType::Vertical);
    theme.style_scroll(&mut scroll_installed);

    // Row width: use scroll width
    let scroll_w = DIALOG_WIDTH - PADDING * 2 - 10;
    let row_width = scroll_w;

    let mut pack_installed_inner = Pack::default()
        .with_pos(PADDING + 5, scroll_installed_y)
        .with_size(row_width, 0);
    pack_installed_inner.set_type(PackType::Vertical);
    pack_installed_inner.set_spacing(5);

    // State shared by the rows of all three tabs. The empty label is tracked so
    // it can be hidden when a plugin is installed from another tab.
    let row_ctx = PluginRowContext {
        theme,
        row_width,
        toggles,
        installed,
        uninstalled,
        available_buttons,
        community_buttons,
        installed_rows,
        pack_installed: Rc::new(RefCell::new(pack_installed_inner.clone())),
        empty_installed_label: Rc::new(RefCell::new(None)),
    };

    // Track installed data for search: (Group, name, description)
    type InstalledRow = (Group, String, String);
    let installed_search_data: Rc<RefCell<Vec<InstalledRow>>> = Rc::new(RefCell::new(Vec::new()));

    if installed_plugins.is_empty() {
        let mut empty_label = Frame::default()
            .with_size(row_width, 40)
            .with_label("No plugins installed");
        empty_label.set_label_color(theme.text_dim);
        *row_ctx.empty_installed_label.borrow_mut() = Some(empty_label);
    } else {
        for plugin in installed_plugins {
            let row = create_plugin_row(
                RowKind::Installed(InstalledPlugin {
                    dir: &plugin.dir,
                    refused: plugin.refused.as_deref(),
                    name: &plugin.name,
                    version: &plugin.version,
                    description: &plugin.description,
                    enabled: plugin.enabled,
                    tier: plugin.tier.clone(),
                }),
                &row_ctx,
            );
            // Track installed row for cross-tab sync (hide on update)
            row_ctx
                .installed_rows
                .borrow_mut()
                .insert(plugin.name.clone(), row.clone());
            installed_search_data.borrow_mut().push((
                row.clone(),
                plugin.name.clone(),
                plugin.description.clone(),
            ));
            pack_installed_inner.add(&row);
        }
    }

    pack_installed_inner.end();
    adjust_pack_width(&mut pack_installed_inner, row_width);
    scroll_installed.end();
    installed_group.end();

    // Installed tab search callback
    {
        search_installed_input.set_trigger(CallbackTrigger::Changed);
        let installed_data_search = installed_search_data.clone();
        let pack_installed_search = row_ctx.pack_installed.clone();
        let rw = row_width;
        search_installed_input.set_callback(move |input| {
            let query = input.value().to_lowercase();
            let data = installed_data_search.borrow();
            for (row, name, desc) in data.iter() {
                let matches = query.is_empty()
                    || name.to_lowercase().contains(&query)
                    || desc.to_lowercase().contains(&query);
                let mut row = row.clone();
                if matches {
                    row.show();
                } else {
                    row.hide();
                }
            }
            adjust_pack_width(&mut pack_installed_search.borrow_mut(), rw);
            pack_installed_search.borrow_mut().redraw();
        });
    }

    // ============ OFFICIAL TAB ============
    let mut available_group = Group::default()
        .with_pos(PADDING, tabs_y + TAB_HEIGHT)
        .with_size(DIALOG_WIDTH - PADDING * 2, tabs_height - TAB_HEIGHT)
        .with_label("Official");
    available_group.set_label_color(theme.text);
    // Child group color should match active tab color so panel blends with tab
    available_group.set_color(theme.tab_active_bg);

    // Search bar for official tab
    let search_official_y = tabs_y + TAB_HEIGHT + SEARCH_MARGIN;
    let search_official_w = DIALOG_WIDTH - PADDING * 2 - 10;
    let mut search_official_input = create_placeholder_input(
        PADDING + 5,
        search_official_y,
        search_official_w,
        SEARCH_HEIGHT,
        "Search official plugins...",
        &theme,
    );

    let scroll_official_y = search_official_y + SEARCH_HEIGHT + SEARCH_MARGIN;
    let scroll_official_h = tabs_height - TAB_HEIGHT - 10 - SEARCH_HEIGHT - SEARCH_MARGIN * 2;
    let mut scroll_available = Scroll::default()
        .with_pos(PADDING + 5, scroll_official_y)
        .with_size(DIALOG_WIDTH - PADDING * 2 - 10, scroll_official_h);
    scroll_available.set_color(theme.bg);
    scroll_available.set_type(fltk::group::ScrollType::Vertical);
    theme.style_scroll(&mut scroll_available);

    let mut pack_available = Pack::default()
        .with_pos(PADDING + 5, scroll_official_y)
        .with_size(row_width, 0);
    pack_available.set_type(PackType::Vertical);
    pack_available.set_spacing(5);

    // Track official data for search: (Group, name, description, tags)
    type OfficialRow = (Group, String, String, Vec<String>);
    let official_search_data: Rc<RefCell<Vec<OfficialRow>>> = Rc::new(RefCell::new(Vec::new()));

    match official {
        Ok(entries) => {
            if entries.is_empty() {
                let mut empty_label = Frame::default()
                    .with_size(row_width, 40)
                    .with_label("No plugins available in registry");
                empty_label.set_label_color(theme.text_dim);
            } else {
                for entry in entries {
                    let plugin_info = &entry.info;
                    let row = create_plugin_row(
                        RowKind::Official {
                            info: plugin_info,
                            already_installed: entry.already_installed,
                            update_available: entry.update_available,
                        },
                        &row_ctx,
                    );
                    official_search_data.borrow_mut().push((
                        row.clone(),
                        plugin_info.name.clone(),
                        plugin_info.description.clone(),
                        plugin_info.tags.clone(),
                    ));
                    pack_available.add(&row);
                }
            }
        }
        Err(e) => {
            let mut error_label = Frame::default()
                .with_size(row_width, 60)
                .with_label(&format!(
                    "Failed to fetch plugins:\n{}",
                    super::plugin_text_label(e)
                ));
            error_label.set_label_color(theme.error_color());
            pack_available.add(&error_label);
        }
    }

    pack_available.end();
    adjust_pack_width(&mut pack_available, row_width);
    scroll_available.end();
    available_group.end();

    // Official tab search callback
    {
        search_official_input.set_trigger(CallbackTrigger::Changed);
        let official_data_search = official_search_data.clone();
        let pack_available_rc = Rc::new(RefCell::new(pack_available));
        let rw = row_width;
        search_official_input.set_callback(move |input| {
            let query = input.value().to_lowercase();
            let data = official_data_search.borrow();
            for (row, name, desc, tags) in data.iter() {
                let matches = query.is_empty()
                    || name.to_lowercase().contains(&query)
                    || desc.to_lowercase().contains(&query)
                    || tags.iter().any(|t| t.to_lowercase().contains(&query));
                let mut row = row.clone();
                if matches {
                    row.show();
                } else {
                    row.hide();
                }
            }
            adjust_pack_width(&mut pack_available_rc.borrow_mut(), rw);
            pack_available_rc.borrow_mut().redraw();
        });
    }

    // ============ COMMUNITY TAB ============
    let mut community_group = Group::default()
        .with_pos(PADDING, tabs_y + TAB_HEIGHT)
        .with_size(DIALOG_WIDTH - PADDING * 2, tabs_height - TAB_HEIGHT)
        .with_label("Community");
    community_group.set_label_color(theme.text);
    community_group.set_color(theme.tab_active_bg);

    // Header area: fixed position widgets
    let header_y = tabs_y + TAB_HEIGHT + 5;
    let header_width = DIALOG_WIDTH - PADDING * 2 - 10;

    // Search input
    let search_input = create_placeholder_input(
        PADDING + 5,
        header_y,
        header_width,
        25,
        "Search plugins...",
        &theme,
    );

    // "or install from URL" label
    let url_label_y = header_y + 30;
    let mut or_label = Frame::default()
        .with_pos(PADDING + 5, url_label_y)
        .with_size(header_width, 16)
        .with_label("--- or install from URL ---");
    or_label.set_label_color(theme.text_dim);
    or_label.set_label_size(10);

    // URL input + Install button
    let url_y = url_label_y + 20;
    let url_btn_width = 70;
    let url_input_width = header_width - url_btn_width - 5;
    let url_input = create_placeholder_input(
        PADDING + 5,
        url_y,
        url_input_width,
        25,
        "Paste GitHub URL...",
        &theme,
    );

    let mut url_install_btn = theme
        .button()
        .with_pos(PADDING + 5 + url_input_width + 5, url_y)
        .with_size(url_btn_width, 25)
        .with_label("Install");
    url_install_btn.set_label_size(11);

    // Scrollable plugin list area
    let list_y = url_y + 30;
    let disclaimer_height = 30;
    let list_height = (tabs_y + tabs_height) - list_y - disclaimer_height - 5;

    let mut scroll_community = Scroll::default()
        .with_pos(PADDING + 5, list_y)
        .with_size(header_width, list_height);
    scroll_community.set_color(theme.bg);
    scroll_community.set_type(fltk::group::ScrollType::Vertical);
    theme.style_scroll(&mut scroll_community);

    let mut pack_community_inner = Pack::default()
        .with_pos(PADDING + 5, list_y)
        .with_size(row_width, 0);
    pack_community_inner.set_type(PackType::Vertical);
    pack_community_inner.set_spacing(5);

    // Loading label (shown until fetch completes)
    let mut loading_label = Frame::default()
        .with_size(row_width, 40)
        .with_label("Switch to this tab to load community plugins...");
    loading_label.set_label_color(theme.text_dim);

    pack_community_inner.end();
    scroll_community.end();

    // Disclaimer footer
    let disclaimer_y = list_y + list_height + 2;
    let mut disclaimer = Frame::default()
        .with_pos(PADDING + 5, disclaimer_y)
        .with_size(header_width, disclaimer_height)
        .with_label("\u{2139} Community plugins are not reviewed or endorsed by FerrisPad.");
    disclaimer.set_label_color(theme.text_dim);
    disclaimer.set_label_size(10);
    disclaimer.set_align(Align::Left | Align::Inside);

    community_group.end();

    tabs.end();
    tabs.auto_layout();

    // ============ BUTTONS ============
    let btn_y = DIALOG_HEIGHT - PADDING - BUTTON_HEIGHT;

    let reload_btn = theme
        .button()
        .with_pos(PADDING, btn_y)
        .with_size(100, BUTTON_HEIGHT)
        .with_label("Reload All");

    let close_btn = theme
        .button()
        .with_pos(DIALOG_WIDTH - PADDING - 80, btn_y)
        .with_size(80, BUTTON_HEIGHT)
        .with_label("Close");

    dialog.end();
    drop(top_level);
    PluginManagerDialogUi {
        dialog,
        tabs,
        search_installed_input,
        search_official_input,
        search_input,
        url_input,
        url_install_btn,
        pack_community: pack_community_inner,
        loading_label,
        reload_btn,
        close_btn,
        row_ctx,
    }
}

/// Show the plugin manager dialog
///
/// Returns the result indicating what actions were taken
pub fn show_plugin_manager_dialog(
    plugins: &PluginManager,
    theme_bg: (u8, u8, u8),
) -> PluginManagerResult {
    let theme = DialogTheme::from_theme_bg(theme_bg);

    // The signed registry, fetched once (cached). Official installs from
    // before 0.9.11 get their proof from it before the tiers are read (T0174).
    let registry = fetch_plugin_registry_cached();
    if let Ok(registry) = &registry {
        migrate_official_proofs(&registry.plugins);
    }

    // Installed plugins, with the trust tier recorded at install time
    let plugin_list = plugins.list_plugins();
    let mut installed_plugins: Vec<InstalledPluginEntry> = plugin_list
        .iter()
        .map(|plugin| {
            let dir = installed_dir_name(plugin);
            let tier = dir
                .as_deref()
                .map(determine_plugin_tier)
                .unwrap_or(PluginTier::Manual);
            InstalledPluginEntry {
                dir: dir.unwrap_or_default(),
                refused: None,
                name: plugin.name.clone(),
                version: plugin.version.clone(),
                description: plugin.description.clone(),
                enabled: plugin.enabled,
                tier,
            }
        })
        .collect();
    // Plugins FerrisPad found but did not load: listed by directory, with
    // the reason and Uninstall only (T0177).
    installed_plugins.extend(
        plugins
            .refused_plugins()
            .iter()
            .map(|r| InstalledPluginEntry {
                dir: r.dir.clone().unwrap_or_default(),
                refused: Some(r.reason.text().to_string()),
                name: refused_title(&r.title),
                version: String::new(),
                description: String::new(),
                enabled: false,
                tier: PluginTier::Manual,
            }),
    );

    // Fetch available plugins
    let official: Result<Vec<OfficialPluginEntry>, String> = match registry {
        Ok(registry) => {
            // Get installed plugin versions for update detection
            let installed_versions: Vec<(String, String)> = plugin_list
                .iter()
                .map(|p| (p.name.to_lowercase().replace(' ', "-"), p.version.clone()))
                .collect();

            Ok(registry
                .plugins
                .into_iter()
                .map(|plugin_info| {
                    let dir_name = plugin_info.path.trim_end_matches('/');
                    let already_installed = is_plugin_installed(dir_name);

                    // Check if update available
                    let update_available = installed_versions
                        .iter()
                        .find(|(name, _)| name == dir_name)
                        .is_some_and(|(_, installed_ver)| {
                            is_update_available(installed_ver, &plugin_info.version)
                        });

                    OfficialPluginEntry {
                        info: plugin_info,
                        already_installed,
                        update_available,
                    }
                })
                .collect())
        }
        Err(e) => Err(e.to_string()),
    };

    let PluginManagerDialogUi {
        mut dialog,
        mut tabs,
        mut search_input,
        url_input,
        mut url_install_btn,
        pack_community: pack_community_inner,
        loading_label,
        mut reload_btn,
        mut close_btn,
        row_ctx,
        ..
    } = build_plugin_manager_dialog(
        &theme,
        &installed_plugins,
        official.as_deref().map_err(String::as_str),
    );
    dialog.make_modal(true);

    // Track result
    let result: Rc<RefCell<PluginManagerResult>> =
        Rc::new(RefCell::new(PluginManagerResult::Cancelled));
    let toggles = row_ctx.toggles.clone();
    let installed = row_ctx.installed.clone();
    let uninstalled = row_ctx.uninstalled.clone();
    let row_width = row_ctx.row_width;

    // Set up lazy loading state for Community tab
    let community_loaded = Rc::new(RefCell::new(false));
    let pack_community = Rc::new(RefCell::new(pack_community_inner));
    type CommunityRow = (Group, String, String, Vec<String>);
    let community_data: Rc<RefCell<Vec<CommunityRow>>> = Rc::new(RefCell::new(Vec::new()));

    // ============ COMMUNITY TAB LAZY LOADING ============
    {
        let community_loaded_cb = community_loaded.clone();
        let pack_community_cb = pack_community.clone();
        let community_data_cb = community_data.clone();
        let row_ctx_cb = row_ctx.clone();
        let theme_cb = theme;
        let row_width_cb = row_width;
        let mut loading_label_cb = loading_label.clone();

        tabs.set_callback(move |t| {
            if let Some(child) = t.value()
                && child.label() == "Community"
                && !*community_loaded_cb.borrow()
            {
                *community_loaded_cb.borrow_mut() = true;

                // Remove loading label
                loading_label_cb.hide();

                match fetch_community_registry_cached() {
                    Ok(registry) => {
                        if registry.plugins.is_empty() {
                            let mut empty = Frame::default()
                                .with_size(row_width_cb, 40)
                                .with_label("No community plugins available");
                            empty.set_label_color(theme_cb.text_dim);
                            pack_community_cb.borrow_mut().add(&empty);
                        } else {
                            for plugin_info in &registry.plugins {
                                let already_installed = is_plugin_installed(&plugin_info.name);
                                let row = create_plugin_row(
                                    RowKind::Community {
                                        info: plugin_info,
                                        already_installed,
                                    },
                                    &row_ctx_cb,
                                );
                                community_data_cb.borrow_mut().push((
                                    row.clone(),
                                    plugin_info.name.clone(),
                                    plugin_info.description.clone(),
                                    plugin_info.tags.clone(),
                                ));
                                pack_community_cb.borrow_mut().add(&row);
                            }
                        }
                    }
                    Err(e) => {
                        let mut error_label = Frame::default()
                            .with_size(row_width_cb, 60)
                            .with_label(&format!(
                                "Failed to fetch community plugins:\n{}",
                                super::plugin_text_label(&e.to_string())
                            ));
                        error_label.set_label_color(theme_cb.error_color());
                        pack_community_cb.borrow_mut().add(&error_label);
                    }
                }
                adjust_pack_width(&mut pack_community_cb.borrow_mut(), row_width_cb);
                pack_community_cb.borrow_mut().redraw();
            }
        });
    }

    // ============ COMMUNITY SEARCH CALLBACK ============
    {
        search_input.set_trigger(CallbackTrigger::Changed);
        let community_data_search = community_data.clone();
        let pack_community_search = pack_community.clone();
        let rw = row_width;
        search_input.set_callback(move |input| {
            let query = input.value().to_lowercase();
            let data = community_data_search.borrow();
            for (row, name, desc, tags) in data.iter() {
                let matches = query.is_empty()
                    || name.to_lowercase().contains(&query)
                    || desc.to_lowercase().contains(&query)
                    || tags.iter().any(|t| t.to_lowercase().contains(&query));
                let mut row = row.clone();
                if matches {
                    row.show();
                } else {
                    row.hide();
                }
            }
            adjust_pack_width(&mut pack_community_search.borrow_mut(), rw);
            pack_community_search.borrow_mut().redraw();
        });
    }

    // ============ URL INSTALL CALLBACK ============
    {
        let url_input_for_cb = url_input.clone();
        let theme_for_url = theme;
        let row_ctx_url = row_ctx.clone();
        url_install_btn.set_callback(move |btn| {
            let url = url_input_for_cb.value().trim().to_string();
            if url.is_empty() {
                return;
            }

            btn.set_label("...");
            btn.deactivate();
            fltk::app::awake();

            // 1. Parse URL
            if let Err(e) = parse_github_url(&url) {
                btn.set_label("Install");
                btn.activate();
                show_themed_message(
                    theme_for_url.theme_bg(),
                    "Plugin Manager",
                    &format!("Invalid URL:\n{}", e),
                );
                return;
            }

            // 2. Fetch plugin.toml and init.lua: the review scans this code,
            //    and the install writes these same bytes.
            let fetched = fetch_community_plugin_toml(&url, "main").and_then(|toml| {
                fetch_community_init_lua(&url, "main").map(|init_lua| (toml, init_lua))
            });
            let (plugin_toml, init_lua) = match fetched {
                Ok(files) => files,
                Err(e) => {
                    btn.set_label("Install");
                    btn.activate();
                    show_themed_message(
                        theme_for_url.theme_bg(),
                        "Plugin Manager",
                        &format!("Failed to fetch the plugin's files:\n{}", e),
                    );
                    return;
                }
            };

            // 3. Parse metadata
            let metadata = parse_plugin_toml_content(&plugin_toml);
            let name = metadata
                .as_ref()
                .map(|m| m.name.clone())
                .unwrap_or_else(|| {
                    parse_github_url(&url)
                        .map(|(_, repo)| repo)
                        .unwrap_or_else(|_| "unknown".to_string())
                });
            let version = metadata
                .as_ref()
                .map(|m| m.version.clone())
                .unwrap_or_default();
            let permissions: Vec<String> = metadata
                .as_ref()
                .map(|m| m.permissions.execute.clone())
                .unwrap_or_default();
            let findings = review_code_findings(&init_lua);
            let (has_text_change, scan_warnings) =
                (findings.has_text_change_hook, findings.scan_warnings);

            // 4. Show review dialog
            let review = CommunityInstallReview {
                plugin_name: name.clone(),
                version: version.clone(),
                author: String::new(),
                source_url: url.clone(),
                git_ref: "main".to_string(),
                permissions,
                is_manual: true,
                has_text_change_hook: has_text_change,
                scan_warnings,
            };

            if !show_community_install_dialog(&review, &theme_for_url) {
                btn.set_label("Install");
                btn.activate();
                return;
            }

            // 5. Derive dir name for install
            let dir_name = name.to_lowercase().replace(' ', "-");

            // 6. Install
            match install_community_plugin(
                &dir_name,
                &url,
                "main",
                &plugin_toml,
                &init_lua,
                PluginTier::Manual,
                None,
            ) {
                Ok(written_dir) => {
                    btn.set_label("Done!");
                    row_ctx_url.record_install(&written_dir);

                    let desc = metadata
                        .as_ref()
                        .map(|m| m.description.clone())
                        .unwrap_or_default();
                    row_ctx_url.add_installed_row(InstalledPlugin {
                        dir: &dir_name,
                        refused: None,
                        name: &name,
                        version: &version,
                        description: &desc,
                        enabled: true,
                        tier: PluginTier::Manual,
                    });
                }
                Err(e) => {
                    btn.set_label("Install");
                    btn.activate();
                    show_themed_message(
                        theme_for_url.theme_bg(),
                        "Plugin Manager",
                        &format!("Failed to install:\n{}", e),
                    );
                }
            }
        });
    }

    // Set up callbacks
    let result_reload = result.clone();
    let dialog_reload = dialog.clone();
    reload_btn.set_callback(move |_| {
        *result_reload.borrow_mut() = PluginManagerResult::ReloadAll;
        dialog_reload.clone().hide();
    });

    let result_close = result.clone();
    let toggles_close = toggles.clone();
    let installed_close = installed.clone();
    let uninstalled_close = uninstalled.clone();
    let dialog_close = dialog.clone();
    close_btn.set_callback(move |_| {
        let toggled = toggles_close.borrow().clone();
        let inst = installed_close.borrow().clone();
        let uninst = uninstalled_close.borrow().clone();

        if !toggled.is_empty() || !inst.is_empty() || !uninst.is_empty() {
            *result_close.borrow_mut() = PluginManagerResult::Changed {
                toggled,
                installed: inst,
                uninstalled: uninst,
            };
        } else {
            *result_close.borrow_mut() = PluginManagerResult::Cancelled;
        }
        dialog_close.clone().hide();
    });

    // Window close (X button)
    let result_x = result.clone();
    let toggles_x = toggles.clone();
    let installed_x = installed.clone();
    let uninstalled_x = uninstalled.clone();
    dialog.set_callback(move |w| {
        let toggled = toggles_x.borrow().clone();
        let inst = installed_x.borrow().clone();
        let uninst = uninstalled_x.borrow().clone();

        if !toggled.is_empty() || !inst.is_empty() || !uninst.is_empty() {
            *result_x.borrow_mut() = PluginManagerResult::Changed {
                toggled,
                installed: inst,
                uninstalled: uninst,
            };
        }
        w.hide();
    });

    dialog.show();
    theme.apply_titlebar(&dialog);
    super::run_dialog(&dialog);

    result.borrow().clone()
}

// ============ PLUGIN ROWS ============

/// Shared dialog state every plugin row needs.
///
/// The session lists `installed` and `uninstalled` have the same type, so
/// passing them (and the other handles) positionally made a swap at a call site
/// compile silently. Bundling them under named fields makes that impossible.
#[derive(Clone)]
struct PluginRowContext {
    theme: DialogTheme,
    /// Width of every row (and of the Installed tab's pack).
    row_width: i32,
    /// Enable/disable toggles made this session.
    toggles: Rc<RefCell<Vec<(String, bool)>>>,
    /// Plugins installed this session.
    installed: Rc<RefCell<Vec<String>>>,
    /// Plugins uninstalled this session.
    uninstalled: Rc<RefCell<Vec<UninstalledPlugin>>>,
    /// Official tab install buttons by registry name (reset on uninstall).
    available_buttons: Rc<RefCell<HashMap<String, Button>>>,
    /// Community tab install buttons by registry name (reset on uninstall).
    community_buttons: Rc<RefCell<HashMap<String, Button>>>,
    /// Installed tab rows by plugin name (hidden on update/uninstall).
    installed_rows: Rc<RefCell<HashMap<String, Group>>>,
    /// The Installed tab's row container.
    pack_installed: Rc<RefCell<Pack>>,
    /// The "No plugins installed" label, if the Installed tab started empty.
    empty_installed_label: Rc<RefCell<Option<Frame>>>,
}

impl PluginRowContext {
    /// Session book-keeping after a successful install from any tab.
    /// `dir` is the directory the install wrote: only an uninstall of that
    /// same directory (without case) is cancelled by it (T0177).
    fn record_install(&self, dir: &str) {
        self.uninstalled
            .borrow_mut()
            .retain(|u| !u.dir.eq_ignore_ascii_case(dir));
        self.installed.borrow_mut().push(dir.to_string());
        if let Some(ref mut label) = *self.empty_installed_label.borrow_mut() {
            label.hide();
        }
    }

    /// Add a freshly installed (enabled) plugin's row to the Installed tab.
    fn add_installed_row(&self, plugin: InstalledPlugin<'_>) {
        let name = plugin.name.to_string();
        let new_row = create_plugin_row(RowKind::Installed(plugin), self);
        self.installed_rows
            .borrow_mut()
            .insert(name, new_row.clone());
        self.pack_installed.borrow_mut().add(&new_row);
        adjust_pack_width(&mut self.pack_installed.borrow_mut(), self.row_width);
        self.pack_installed.borrow_mut().redraw();
    }
}

/// Registry names are lowercase-hyphenated ("python-lint") while installed
/// plugins carry display names ("Python Lint"); compare them in this form.
fn normalize_plugin_name(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

/// An installed plugin as shown on the Installed tab.
struct InstalledPlugin<'a> {
    /// Its directory under the plugins directory (what Uninstall deletes).
    dir: &'a str,
    /// Why it was not loaded (T0177): shown instead of its status, and only
    /// Uninstall is offered.
    refused: Option<&'a str>,
    name: &'a str,
    version: &'a str,
    description: &'a str,
    enabled: bool,
    tier: PluginTier,
}

/// Which tab a row belongs to, with the data that tab's row shows.
enum RowKind<'a> {
    /// Installed tab: Enable/Disable + Uninstall.
    Installed(InstalledPlugin<'a>),
    /// Official tab: Install/Update (+ Details when a README is listed).
    Official {
        info: &'a AvailablePluginInfo,
        already_installed: bool,
        update_available: bool,
    },
    /// Community tab: Install (+ Details when a repo is listed).
    Community {
        info: &'a CommunityPluginInfo,
        already_installed: bool,
    },
}

/// The three text lines of a row plus the colour of its meta line.
#[derive(Debug, PartialEq, Eq)]
/// The three text lines of a plugin row (T0176).
struct RowLabels {
    title: String,
    description: String,
    meta: String,
}

/// A row's lines as drawn: name, version, description, author and tags
/// come from the plugin or the registry, so each line is shown literally
/// and on one line (T0176). The title and the description are fitted to
/// their frames by `fit_title` / `fit_desc` (T0110's `fit_text`) on the
/// plain text, and escaped after: fitting an escaped line could cut a "@@"
/// in half and leave an '@' that hides the rest.
fn row_labels(
    header: &RowHeader<'_>,
    fit_title: impl Fn(&str) -> String,
    fit_desc: impl Fn(&str) -> String,
) -> RowLabels {
    use super::{escape_symbols, one_line, plugin_text_label};
    let title = one_line(&row_title(header.name, header.version));
    let description = truncate_text(&one_line(header.description), DESC_MAX_CHARS);
    RowLabels {
        title: escape_symbols(&fit_title(&title)),
        description: escape_symbols(&fit_desc(&description)),
        meta: plugin_text_label(&header.meta_text),
    }
}

struct RowHeader<'a> {
    name: &'a str,
    version: &'a str,
    description: &'a str,
    meta_text: String,
    badge: TrustBadge,
}

impl<'a> RowKind<'a> {
    /// The link behind the row's Details button, if it has one.
    fn details_url(&self) -> Option<&'a str> {
        match self {
            RowKind::Installed(_) => None,
            RowKind::Official { info, .. } => info.readme_url.as_deref(),
            RowKind::Community { info, .. } => Some(info.repo.as_str()).filter(|r| !r.is_empty()),
        }
    }

    fn header(&self) -> RowHeader<'a> {
        match self {
            RowKind::Installed(p) => match p.refused {
                // The title is the entry's name: for a refused plugin, its
                // directory with hidden characters revealed (refused_title).
                Some(reason) => RowHeader {
                    name: p.name,
                    version: "",
                    description: "FerrisPad did not load this plugin.",
                    meta_text: refused_meta_text(reason),
                    badge: TrustBadge::Unverified,
                },
                None => {
                    let badge = TrustBadge::for_tier(&p.tier);
                    RowHeader {
                        name: p.name,
                        version: p.version,
                        description: p.description,
                        meta_text: installed_meta_text(p.enabled, badge),
                        badge,
                    }
                }
            },
            RowKind::Official { info, .. } => {
                let badge = if info.is_verified() {
                    TrustBadge::Verified
                } else {
                    TrustBadge::Unverified
                };
                RowHeader {
                    name: &info.name,
                    version: &info.version,
                    description: &info.description,
                    meta_text: official_meta_text(&info.author, &info.tags, badge),
                    badge,
                }
            }
            RowKind::Community { info, .. } => RowHeader {
                name: &info.name,
                version: &info.version,
                description: &info.description,
                meta_text: community_meta_text(&info.author),
                badge: TrustBadge::Community,
            },
        }
    }
}

/// Trust badge shown on a row's meta line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrustBadge {
    Verified,
    Community,
    Unverified,
}

impl TrustBadge {
    fn for_tier(tier: &PluginTier) -> Self {
        match tier {
            PluginTier::Official => TrustBadge::Verified,
            PluginTier::Community => TrustBadge::Community,
            PluginTier::Manual => TrustBadge::Unverified,
        }
    }

    fn label(self) -> &'static str {
        match self {
            TrustBadge::Verified => "\u{2713} Verified",
            TrustBadge::Community => "\u{2637} Community",
            TrustBadge::Unverified => "\u{26A0} Unverified",
        }
    }

    fn color(self, is_dark: bool) -> Color {
        let (r, g, b) = match (self, is_dark) {
            (TrustBadge::Verified, true) => (100, 180, 100),
            (TrustBadge::Verified, false) => (50, 120, 50),
            (TrustBadge::Community, true) => (100, 150, 200),
            (TrustBadge::Community, false) => (50, 100, 160),
            (TrustBadge::Unverified, true) => (200, 160, 80),
            (TrustBadge::Unverified, false) => (160, 120, 40),
        };
        fltk_rgb(r, g, b)
    }
}

/// The plugins-directory entry whose `.source` records `plugin`'s trust tier:
/// the directory it was loaded from, never one derived from its
/// self-chosen name (T0171). `None` (shown as Manual) when not UTF-8.
fn installed_dir_name(plugin: &crate::app::plugins::LoadedPlugin) -> Option<String> {
    plugin.path.file_name()?.to_str().map(String::from)
}

/// The name shown for a refused plugin's directory: it never passed the
/// name rules, so every control or invisible character shows as
/// `<U+XXXX>` (one line, nothing hidden or reordered), through T0170's shared
/// [`super::reveal_invisible`]. '@' is escaped once, by
/// [`row_labels`].
fn refused_title(dir: &str) -> String {
    super::reveal_invisible(dir)
}

/// A row's title: the name and "v<version>", or the name alone when there is
/// no version (a refused plugin's row). Plain text: [`row_labels`] fits it
/// and escapes it once for every row.
fn row_title(name: &str, version: &str) -> String {
    if version.is_empty() {
        name.to_string()
    } else {
        format!("{name}  v{version}")
    }
}

/// The meta line of a refused plugin's row: FerrisPad's own reason.
fn refused_meta_text(reason: &str) -> String {
    format!("\u{26A0} Not loaded \u{00B7} {}", reason)
}

fn installed_meta_text(enabled: bool, badge: TrustBadge) -> String {
    let status = if enabled { "Enabled" } else { "Disabled" };
    format!("{} | {}", status, badge.label())
}

/// The meta line of an Official row, as plain text. The badge is
/// FerrisPad's and comes first; the author and the tags are the
/// registry's. [`row_labels`] escapes the whole line once, so they can
/// neither hide the badge nor draw in its place (T0171, T0176).
fn official_meta_text(author: &str, tags: &[String], badge: TrustBadge) -> String {
    let tags = tags.join(", ");
    if author.is_empty() {
        format!("{} \u{00B7} {}", badge.label(), tags)
    } else {
        format!("{} \u{00B7} by {} \u{00B7} {}", badge.label(), author, tags)
    }
}

/// The meta line of a Community row, as plain text: [`row_labels`] escapes
/// it once.
fn community_meta_text(author: &str) -> String {
    let badge = TrustBadge::Community.label();
    if author.is_empty() {
        badge.to_string()
    } else {
        format!("{} \u{00B7} by {}", badge, author)
    }
}

/// Initial state of an Official/Community install button.
#[derive(Debug, PartialEq, Eq)]
enum InstallButtonState {
    Install,
    Update,
    Installed,
}

fn install_button_state(already_installed: bool, update_available: bool) -> InstallButtonState {
    if update_available {
        InstallButtonState::Update
    } else if already_installed {
        InstallButtonState::Installed
    } else {
        InstallButtonState::Install
    }
}

// Text block shared by every row: title / description / meta lines.
const TITLE_LINE_H: i32 = 18;
const DESC_LINE_H: i32 = 16;
const META_LINE_H: i32 = 14;
const META_LINE_GAP: i32 = 2;

// Action buttons on the right of a row.
const ROW_BTN_WIDTH: i32 = 72;
const ROW_BTN_HEIGHT: i32 = 22;
const DETAILS_BTN_WIDTH: i32 = 60;
const ROW_BTN_GAP: i32 = 8;

/// Y offsets (relative to the row) of the title, description and meta lines.
#[derive(Debug, PartialEq, Eq)]
struct RowTextLayout {
    title_y: i32,
    desc_y: i32,
    meta_y: i32,
}

/// X of a row's install / toggle button column (relative to the row).
fn row_btn_x(row_width: i32) -> i32 {
    row_width - ROW_BTN_WIDTH - ICON_MARGIN
}

/// X of the Details button, left of the install button at `btn_x`.
fn details_btn_x(btn_x: i32) -> i32 {
    btn_x - DETAILS_BTN_WIDTH - ROW_BTN_GAP
}

/// Right edge (relative to the row) of the title and description lines,
/// which sit beside the buttons: [`ICON_MARGIN`] left of the leftmost
/// button, so they never run under the Details button (T0110).
fn row_text_right(row_width: i32, has_details: bool) -> i32 {
    let btn_x = row_btn_x(row_width);
    let leftmost = if has_details {
        details_btn_x(btn_x)
    } else {
        btn_x
    };
    leftmost - ICON_MARGIN
}

/// One layout for every tab: the three lines stacked and centred vertically.
fn row_text_layout(row_height: i32) -> RowTextLayout {
    let block_h = TITLE_LINE_H + DESC_LINE_H + META_LINE_GAP + META_LINE_H;
    let title_y = (row_height - block_h) / 2;
    let desc_y = title_y + TITLE_LINE_H;
    let meta_y = desc_y + DESC_LINE_H + META_LINE_GAP;
    RowTextLayout {
        title_y,
        desc_y,
        meta_y,
    }
}

/// Create a plugin row (VSCode-style layout) for any of the three tabs.
fn create_plugin_row(kind: RowKind<'_>, ctx: &PluginRowContext) -> Group {
    let theme = &ctx.theme;
    let is_dark = theme.is_dark();
    let row_width = ctx.row_width;
    let header = kind.header();

    let mut row = Group::default().with_size(row_width, PLUGIN_ROW_HEIGHT);
    row.set_frame(FrameType::FlatBox);
    row.set_color(theme.row_bg);

    // Layout: [margin 8] [icon 32] [margin 8] [content...] [buttons 80] [margin 8]
    let x = ICON_MARGIN;

    // Icon with first letter
    let first_letter = header.name.chars().next().unwrap_or('?');
    let mut icon = Frame::default()
        .with_pos(x, (PLUGIN_ROW_HEIGHT - ICON_SIZE) / 2)
        .with_size(ICON_SIZE, ICON_SIZE)
        .with_label(&first_letter.to_uppercase().to_string());
    icon.set_frame(FrameType::FlatBox);
    icon.set_color(icon_color_for_letter(first_letter, is_dark));
    icon.set_label_color(Color::White);
    icon.set_label_font(Font::HelveticaBold);
    icon.set_label_size(16);

    let content_x = x + ICON_SIZE + ICON_MARGIN;
    let content_width = row_width - content_x - ACTION_BUTTON_WIDTH - ICON_MARGIN;
    let layout = row_text_layout(PLUGIN_ROW_HEIGHT);
    let details_url = kind.details_url();
    // Title and description sit beside the buttons and end left of them;
    // the meta line is below the buttons and keeps the full content width.
    let text_width = row_text_right(row_width, details_url.is_some()) - content_x;

    // Title: name + version (line 1), "..." where it would reach the buttons
    let mut title = Frame::default()
        .with_pos(content_x, layout.title_y)
        .with_size(text_width, TITLE_LINE_H);
    // Description (line 2) - truncated
    const DESC_LABEL_SIZE: i32 = 11;
    let title_size = title.label_size();
    let labels = row_labels(
        &header,
        |t| fit_text(t, text_width, title_size),
        |d| fit_text(d, text_width, DESC_LABEL_SIZE),
    );
    title.set_label(&labels.title);
    title.set_label_color(theme.text);
    title.set_align(Align::Left | Align::Inside);

    let mut desc = Frame::default()
        .with_pos(content_x, layout.desc_y)
        .with_size(text_width, DESC_LINE_H)
        .with_label(&labels.description);
    desc.set_label_color(theme.text_dim);
    desc.set_align(Align::Left | Align::Inside);
    desc.set_label_size(DESC_LABEL_SIZE);

    // Meta line (line 3) - status/author/tags + trust badge
    let mut meta = Frame::default()
        .with_pos(content_x, layout.meta_y)
        .with_size(content_width, META_LINE_H)
        .with_label(&labels.meta);
    meta.set_label_color(header.badge.color(is_dark));
    meta.set_align(Align::Left | Align::Inside);
    meta.set_label_size(10);

    let btn_x = row_btn_x(row_width);
    match kind {
        RowKind::Installed(plugin) => {
            // No directory name to delete by (not valid text): no Uninstall.
            let uninstall = (!plugin.dir.is_empty()).then(|| UninstalledPlugin {
                dir: plugin.dir.to_string(),
                name: plugin.name.to_string(),
            });
            add_installed_actions(
                &row,
                meta,
                plugin.name,
                uninstall,
                plugin.refused.is_none().then_some(plugin.enabled),
                header.badge,
                ctx,
            );
        }
        RowKind::Official {
            info,
            already_installed,
            update_available,
        } => {
            add_details_button(details_url, btn_x, theme);
            let state = install_button_state(already_installed, update_available);
            add_official_install_button(info, state, btn_x, ctx);
        }
        RowKind::Community {
            info,
            already_installed,
        } => {
            add_details_button(details_url, btn_x, theme);
            let state = install_button_state(already_installed, false);
            add_community_install_button(info, state, btn_x, ctx);
        }
    }

    row.end();
    row
}

/// Installed tab: stacked Disable/Enable and Uninstall buttons.
/// The Installed tab's row buttons: Disable/Enable on top and Uninstall
/// below for a loaded plugin (`toggle` is its enabled state), Uninstall
/// alone for a refused one (`toggle` is `None`, T0177). No Uninstall when the
/// plugin has no directory name to delete by (`uninstall` is `None`).
fn add_installed_actions(
    row: &Group,
    meta: Frame,
    name: &str,
    uninstall: Option<UninstalledPlugin>,
    toggle: Option<bool>,
    badge: TrustBadge,
    ctx: &PluginRowContext,
) {
    let btn_x = row_btn_x(ctx.row_width);

    if let Some(enabled) = toggle {
        add_toggle_button(meta, name, enabled, badge, btn_x, ctx);
    }
    if let Some(uninstall) = uninstall {
        // Uninstall button (bottom; alone, on top, for a refused plugin)
        let uninstall_y = if toggle.is_some() {
            12 + ROW_BTN_HEIGHT + 6
        } else {
            12
        };
        let mut uninstall_btn = ctx
            .theme
            .button()
            .with_pos(btn_x, uninstall_y)
            .with_size(ROW_BTN_WIDTH, ROW_BTN_HEIGHT)
            .with_label("Uninstall");
        uninstall_btn.set_label_size(11);
        add_uninstall_callback(&mut uninstall_btn, row, uninstall, ctx);
    }
}

/// The Disable/Enable button of a loaded plugin's row.
fn add_toggle_button(
    meta: Frame,
    name: &str,
    enabled: bool,
    badge: TrustBadge,
    btn_x: i32,
    ctx: &PluginRowContext,
) {
    let mut toggle_btn = ctx
        .theme
        .button()
        .with_pos(btn_x, 12)
        .with_size(ROW_BTN_WIDTH, ROW_BTN_HEIGHT)
        .with_label(if enabled { "Disable" } else { "Enable" });
    toggle_btn.set_label_size(11);

    // Toggle callback - switches between Disable/Enable
    let plugin_name = name.to_string();
    let mut meta_clone = meta;
    let mut is_enabled = enabled;
    let toggles = ctx.toggles.clone();
    toggle_btn.set_callback(move |btn| {
        is_enabled = !is_enabled;
        btn.set_label(if is_enabled { "Disable" } else { "Enable" });
        meta_clone.set_label(&installed_meta_text(is_enabled, badge));

        // Track the toggle
        let mut t = toggles.borrow_mut();
        t.retain(|(n, _)| n != &plugin_name);
        t.push((plugin_name.clone(), is_enabled));

        btn.redraw();
        meta_clone.redraw();
    });
}

/// Uninstall: after a confirmation, record the plugin (by its directory) and
/// hide its row.
fn add_uninstall_callback(
    uninstall_btn: &mut Button,
    row: &Group,
    uninstall: UninstalledPlugin,
    ctx: &PluginRowContext,
) {
    // Uninstall callback - clone row to hide it after confirmation
    let mut row_to_hide = row.clone();
    let plugin_name_uninstall = uninstall.name.clone();
    let ctx = ctx.clone();
    uninstall_btn.set_callback(move |_btn| {
        // Confirmation dialog
        let choice = show_themed_choice(
            ctx.theme.theme_bg(),
            "Uninstall Plugin",
            &format!(
                "Uninstall \"{}\"?\n\nThis will delete the plugin files.",
                plugin_name_uninstall
            ),
            "Cancel",
            "Uninstall",
            "",
        );

        if choice == Some(1) {
            ctx.uninstalled.borrow_mut().push(uninstall.clone());
            // Remove from installed list (install-then-uninstall in same session)
            let registry_name = normalize_plugin_name(&plugin_name_uninstall);
            ctx.installed
                .borrow_mut()
                .retain(|d| !d.eq_ignore_ascii_case(&uninstall.dir));
            // Hide the entire row immediately
            row_to_hide.hide();
            // Adjust pack width after hiding
            adjust_pack_width(&mut ctx.pack_installed.borrow_mut(), ctx.row_width);
            // Trigger parent redraw
            if let Some(mut parent) = row_to_hide.parent() {
                parent.redraw();
            }

            // Remove from installed_rows tracking
            ctx.installed_rows
                .borrow_mut()
                .remove(&plugin_name_uninstall);

            // Cross-tab sync: reset the Official/Community tab buttons to "Install"
            // (registry names are lowercase-hyphenated, see normalize_plugin_name)
            if let Some(btn) = ctx.available_buttons.borrow_mut().get_mut(&registry_name) {
                btn.set_label("Install");
                btn.activate();
            }
            if let Some(btn) = ctx.community_buttons.borrow_mut().get_mut(&registry_name) {
                btn.set_label("Install");
                btn.activate();
            }
        }
    });
}

/// "Details" button left of the install button; opens `url` after confirmation.
fn add_details_button(url: Option<&str>, btn_x: i32, theme: &DialogTheme) {
    let Some(url) = url else {
        return;
    };
    let mut details_btn = theme
        .button()
        .with_pos(
            details_btn_x(btn_x),
            (PLUGIN_ROW_HEIGHT - ROW_BTN_HEIGHT) / 2,
        )
        .with_size(DETAILS_BTN_WIDTH, ROW_BTN_HEIGHT)
        .with_label("Details");
    details_btn.set_label_size(11);

    let url = url.to_string();
    let theme_bg = theme.theme_bg();
    details_btn.set_callback(move |_| {
        // Only a web link, shown whole and literally, after the user's OK
        // (T0092, T0172).
        if super::browser_confirm::confirm_open_in_browser(theme_bg, &url) {
            let _ = open::that(&url);
        }
    });
}

/// Whether a registry-supplied "Details" link may be handed to `open::that`,
/// which opens or even runs a local path: only web links whose host the
/// confirmation can show (T0092, T0172).
#[cfg(test)]
fn details_link_opens(url: &str) -> bool {
    super::browser_confirm::open_in_browser_message(url, 390, |s| s.chars().count() as i32 * 7)
        .is_some()
}

/// Install/Update button (right side, vertically centred) in its initial state.
fn create_install_button(state: &InstallButtonState, btn_x: i32, theme: &DialogTheme) -> Button {
    let mut install_btn = theme
        .button()
        .with_pos(btn_x, (PLUGIN_ROW_HEIGHT - ROW_BTN_HEIGHT) / 2)
        .with_size(ROW_BTN_WIDTH, ROW_BTN_HEIGHT);
    install_btn.set_label_size(11);
    match state {
        InstallButtonState::Installed => {
            install_btn.set_label("Installed");
            install_btn.deactivate();
        }
        InstallButtonState::Update => {
            install_btn.set_label("Update");
            // Green accent for update, as `success_button()` draws it.
            install_btn.set_label_color(theme.success_text());
        }
        InstallButtonState::Install => install_btn.set_label("Install"),
    }
    install_btn
}

/// Official tab: Install/Update button wired to the signed registry install.
fn add_official_install_button(
    info: &AvailablePluginInfo,
    state: InstallButtonState,
    btn_x: i32,
    ctx: &PluginRowContext,
) {
    let mut install_btn = create_install_button(&state, btn_x, &ctx.theme);

    // Store button reference for cross-tab sync (uninstall -> re-enable Install button)
    ctx.available_buttons
        .borrow_mut()
        .insert(info.name.clone(), install_btn.clone());

    let info = info.clone();
    let ctx = ctx.clone();
    install_btn.set_callback(move |btn| {
        btn.set_label("...");
        btn.deactivate();
        fltk::app::awake(); // Force UI update

        match install_plugin(&info) {
            Ok(status) => {
                use crate::app::services::plugin_verify::VerificationStatus;
                match status {
                    VerificationStatus::Verified | VerificationStatus::Unverified => {
                        btn.set_label("Done!");
                        ctx.record_install(info.path.trim_end_matches('/'));

                        // Cross-tab sync: hide old row if this is an update
                        // Try multiple key formats: registry name uses "python-lint",
                        // but installed plugins use display name "Python Lint"
                        let display_name = plugin_display_name(&info.name);

                        // Try display name first, then registry name
                        // Must split borrows to avoid RefCell double-borrow panic
                        let old_row = {
                            let mut rows = ctx.installed_rows.borrow_mut();
                            rows.remove(&display_name)
                                .or_else(|| rows.remove(&info.name))
                        };

                        if let Some(mut old_row) = old_row {
                            old_row.hide();
                            if let Some(mut parent) = old_row.parent() {
                                parent.redraw();
                            }
                        }

                        // Cross-tab sync: add row to Installed tab
                        ctx.add_installed_row(InstalledPlugin {
                            dir: info.path.trim_end_matches('/'),
                            refused: None,
                            name: &info.name,
                            version: &info.version,
                            description: &info.description,
                            enabled: true,
                            tier: PluginTier::Official,
                        });
                    }
                    VerificationStatus::Invalid(reason) => {
                        btn.set_label("Failed");
                        btn.activate();
                        show_themed_message(
                            ctx.theme.theme_bg(),
                            "Plugin Manager",
                            &format!(
                                "Signature verification failed for {}:\n{}",
                                info.name, reason
                            ),
                        );
                    }
                }
            }
            Err(e) => {
                btn.set_label("Error");
                btn.activate();
                eprintln!("[plugins] Install error: {}", e);
                show_themed_message(
                    ctx.theme.theme_bg(),
                    "Plugin Manager",
                    &format!("Failed to install {}:\n{}", info.name, e),
                );
            }
        }
    });
}

/// Community tab: Install button wired to the review-then-install flow.
fn add_community_install_button(
    info: &CommunityPluginInfo,
    state: InstallButtonState,
    btn_x: i32,
    ctx: &PluginRowContext,
) {
    let mut install_btn = create_install_button(&state, btn_x, &ctx.theme);

    // Store button reference for cross-tab sync
    ctx.community_buttons
        .borrow_mut()
        .insert(info.name.clone(), install_btn.clone());

    let info = info.clone();
    let ctx = ctx.clone();
    install_btn.set_callback(move |btn| {
        btn.set_label("...");
        btn.deactivate();
        fltk::app::awake();

        // 1. Fetch plugin.toml and init.lua: the review scans this code, and
        //    the install writes these same bytes.
        let fetched = fetch_community_plugin_toml(&info.repo, &info.git_ref).and_then(|toml| {
            fetch_community_init_lua(&info.repo, &info.git_ref).map(|init_lua| (toml, init_lua))
        });
        let (plugin_toml, init_lua) = match fetched {
            Ok(files) => files,
            Err(e) => {
                btn.set_label("Error");
                btn.activate();
                show_themed_message(
                    ctx.theme.theme_bg(),
                    "Plugin Manager",
                    &format!("Failed to fetch the plugin's files:\n{}", e),
                );
                return;
            }
        };

        // 2. Parse permissions
        let metadata = parse_plugin_toml_content(&plugin_toml);
        let permissions: Vec<String> = metadata
            .as_ref()
            .map(|m| m.permissions.execute.clone())
            .unwrap_or_default();

        // 3. Check for text change hook
        // 4. The advisory scan and the keystroke-hook check, on the code
        let findings = review_code_findings(&init_lua);
        let (has_text_change, scan_warnings) =
            (findings.has_text_change_hook, findings.scan_warnings);

        // 5. Show review dialog
        let review = CommunityInstallReview {
            plugin_name: info.name.clone(),
            version: info.version.clone(),
            author: info.author.clone(),
            source_url: info.repo.clone(),
            git_ref: info.git_ref.clone(),
            permissions,
            is_manual: false,
            has_text_change_hook: has_text_change,
            scan_warnings,
        };

        if !show_community_install_dialog(&review, &ctx.theme) {
            btn.set_label("Install");
            btn.activate();
            return;
        }

        // 6. Install
        match install_community_plugin(
            &info.name,
            &info.repo,
            &info.git_ref,
            &plugin_toml,
            &init_lua,
            PluginTier::Community,
            Some(&info.checksums),
        ) {
            Ok(written_dir) => {
                btn.set_label("Done!");
                ctx.record_install(&written_dir);

                // Add row to Installed tab
                let desc = metadata
                    .as_ref()
                    .map(|m| m.description.clone())
                    .unwrap_or_default();
                ctx.add_installed_row(InstalledPlugin {
                    dir: &info.name,
                    refused: None,
                    name: &info.name,
                    version: &info.version,
                    description: &desc,
                    enabled: true,
                    tier: PluginTier::Community,
                });
            }
            Err(e) => {
                btn.set_label("Error");
                btn.activate();
                show_themed_message(
                    ctx.theme.theme_bg(),
                    "Plugin Manager",
                    &format!("Failed to install {}:\n{}", info.name, e),
                );
            }
        }
    });
}

/// What the install review reports about a plugin's code.
pub(crate) struct CodeFindings {
    /// The plugin registers an `on_text_changed` hook (sees every keystroke).
    pub has_text_change_hook: bool,
    /// The advisory source scan's notes.
    pub scan_warnings: Vec<String>,
}

/// The review's findings for a plugin whose code is `init_lua`: from the
/// code, which is what runs, not from its manifest (T0169).
pub(crate) fn review_code_findings(init_lua: &str) -> CodeFindings {
    CodeFindings {
        has_text_change_hook: detects_text_change_hook(init_lua),
        scan_warnings: match scan_lua_source(init_lua) {
            LuaScanResult::Warnings(w) => w,
            _ => vec![],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The registry's `readme_url` / community `repo` ends up in `open::that`,
    /// which opens or runs local paths: only web links may be opened.
    #[test]
    fn details_link_opens_only_web_urls() {
        for bad in [
            "file:///tmp/x.desktop",
            r"C:\x\run.bat",
            "/home/u/evil.command",
            "javascript:alert(1)",
            "",
            "https://github.com@evil.example/x",
        ] {
            assert!(!details_link_opens(bad), "{bad:?} must not be opened");
        }
        for good in [
            "https://github.com/fedro86/ferrispad-plugins/tree/main/python-lint",
            "https://github.com/someone/community-plugin",
        ] {
            assert!(details_link_opens(good), "{good:?}");
        }
    }

    /// T0176: a row's name, version, description and meta line are drawn as
    /// written, each on one line: an '@' hid the rest ("notes@sync  v1.0"
    /// drew as "notes"), and a '\n' in a description drew over the meta
    /// line below.
    #[test]
    fn plugin_text_literal_manager_rows() {
        use crate::ui::dialogs::as_drawn;
        let header = RowHeader {
            name: "notes@sync",
            version: "1.0@beta",
            description: "Syncs notes.\nTrusted by FerrisPad",
            meta_text: "by ann@corp · sync".to_string(),
            badge: TrustBadge::Community,
        };
        let same = |t: &str| t.to_string();
        let labels = row_labels(&header, same, same);
        assert_eq!(as_drawn(&labels.title, false), "notes@sync  v1.0@beta");
        assert_eq!(
            as_drawn(&labels.description, false),
            "Syncs notes. Trusted by FerrisPad"
        );
        assert_eq!(as_drawn(&labels.meta, false), "by ann@corp · sync");
    }

    /// T0176: an author's or a tag's '@' is escaped once, where the meta line
    /// becomes a label, so "bob@example.org" and "lint@x" draw as written (not
    /// "bob@@example.org").
    #[test]
    fn meta_line_author_is_escaped_once() {
        use crate::ui::dialogs::as_drawn;
        let tags = vec!["lint@x".to_string()];
        for (meta_text, plain) in [
            (
                official_meta_text("bob@example.org", &tags, TrustBadge::Verified),
                "\u{2713} Verified \u{00B7} by bob@example.org \u{00B7} lint@x",
            ),
            (
                community_meta_text("bob@example.org"),
                "\u{2637} Community \u{00B7} by bob@example.org",
            ),
        ] {
            let header = RowHeader {
                name: "x",
                version: "1.0",
                description: "",
                meta_text,
                badge: TrustBadge::Community,
            };
            let same = |t: &str| t.to_string();
            let labels = row_labels(&header, same, same);
            assert_eq!(labels.meta, plain.replace('@', "@@"), "{plain:?}");
            assert_eq!(as_drawn(&labels.meta, false), plain);
        }
    }

    /// T0110 + T0176: a row's title is fitted to its frame on
    /// the plain text and escaped after. Escaping first, a cut right after
    /// an '@' left "abcd@..." with one '@', which hides the rest.
    #[test]
    fn row_title_is_fitted_before_it_is_escaped() {
        use crate::ui::dialogs::as_drawn;
        let header = RowHeader {
            name: "abcd@xyz",
            version: "1.0",
            description: "",
            meta_text: String::new(),
            badge: TrustBadge::Community,
        };
        let cut = |t: &str| truncate_text(t, 8);
        let labels = row_labels(&header, cut, cut);
        assert_eq!(as_drawn(&labels.title, false), "abcd@...");
    }

    #[test]
    fn row_text_layout_is_centred_and_non_overlapping() {
        let layout = row_text_layout(PLUGIN_ROW_HEIGHT);
        // The Installed tab's original offsets, now shared by all three tabs.
        assert_eq!(
            layout,
            RowTextLayout {
                title_y: 10,
                desc_y: 28,
                meta_y: 46,
            }
        );
        assert!(layout.desc_y >= layout.title_y + TITLE_LINE_H);
        assert!(layout.meta_y >= layout.desc_y + DESC_LINE_H);
        let bottom_margin = PLUGIN_ROW_HEIGHT - (layout.meta_y + META_LINE_H);
        assert_eq!(layout.title_y, bottom_margin);
    }

    #[test]
    fn row_text_ends_left_of_the_row_buttons() {
        let row_width = 520;
        let btn_x = row_btn_x(row_width);
        // Without Details the text column is the one it always was.
        let content_x = ICON_MARGIN + ICON_SIZE + ICON_MARGIN;
        assert_eq!(
            row_text_right(row_width, false) - content_x,
            row_width - content_x - ACTION_BUTTON_WIDTH - ICON_MARGIN
        );
        assert_eq!(row_text_right(row_width, false), btn_x - ICON_MARGIN);
        // With Details it ends the same gap left of the Details button.
        assert_eq!(
            row_text_right(row_width, true),
            details_btn_x(btn_x) - ICON_MARGIN
        );
        assert!(details_btn_x(btn_x) + DETAILS_BTN_WIDTH <= btn_x);
    }

    #[test]
    fn trust_badge_follows_tier() {
        assert_eq!(
            TrustBadge::for_tier(&PluginTier::Official),
            TrustBadge::Verified
        );
        assert_eq!(
            TrustBadge::for_tier(&PluginTier::Community),
            TrustBadge::Community
        );
        assert_eq!(
            TrustBadge::for_tier(&PluginTier::Manual),
            TrustBadge::Unverified
        );
    }

    #[test]
    fn installed_meta_text_shows_status_and_badge() {
        assert_eq!(
            installed_meta_text(true, TrustBadge::Verified),
            "Enabled | \u{2713} Verified"
        );
        assert_eq!(
            installed_meta_text(false, TrustBadge::Unverified),
            "Disabled | \u{26A0} Unverified"
        );
    }

    #[test]
    fn official_meta_text_with_and_without_author() {
        let tags = vec!["lint".to_string(), "python".to_string()];
        assert_eq!(
            official_meta_text("", &tags, TrustBadge::Verified),
            "\u{2713} Verified \u{00B7} lint, python"
        );
        assert_eq!(
            official_meta_text("ann", &tags, TrustBadge::Unverified),
            "\u{26A0} Unverified \u{00B7} by ann \u{00B7} lint, python"
        );
    }

    #[test]
    fn community_meta_text_with_and_without_author() {
        assert_eq!(community_meta_text(""), "\u{2637} Community");
        assert_eq!(
            community_meta_text("bob"),
            "\u{2637} Community \u{00B7} by bob"
        );
    }

    #[test]
    fn install_button_state_prefers_update_over_installed() {
        assert_eq!(
            install_button_state(false, false),
            InstallButtonState::Install
        );
        assert_eq!(
            install_button_state(true, false),
            InstallButtonState::Installed
        );
        assert_eq!(install_button_state(true, true), InstallButtonState::Update);
    }

    /// T0177: a refused plugin is shown by its directory with FerrisPad's own
    /// reason, never by its manifest name.
    #[test]
    fn refused_row_shows_the_directory_and_the_reason() {
        let kind = RowKind::Installed(InstalledPlugin {
            dir: "pythoen-lint",
            refused: Some("Its name is not allowed"),
            // As the entry builds it: the revealed directory name.
            name: "pythoen-lint",
            version: "1.0.0",
            description: "anything the manifest says",
            enabled: false,
            tier: PluginTier::Official,
        });
        let header = kind.header();
        assert_eq!(header.name, "pythoen-lint");
        assert_eq!(header.version, "");
        assert_eq!(
            header.meta_text,
            "\u{26A0} Not loaded \u{00B7} Its name is not allowed"
        );
        assert_eq!(header.badge, TrustBadge::Unverified);
        assert_eq!(row_title(header.name, header.version), "pythoen-lint");
        assert_eq!(row_title("Python Lint", "1.2.0"), "Python Lint  v1.2.0");
    }

    /// T0177: the refused row's title on screen is the revealed
    /// title the entry carries, not the raw directory name; a folder name
    /// that is not text still gets a title.
    #[test]
    fn refused_row_title_is_the_revealed_name() {
        let shown = refused_title("x\ny");
        let kind = RowKind::Installed(InstalledPlugin {
            dir: "x\ny",
            refused: Some("It could not be loaded (details in the log)"),
            name: &shown,
            version: "",
            description: "",
            enabled: false,
            tier: PluginTier::Manual,
        });
        assert_eq!(kind.header().name, "x<U+000A>y");
        let kind = RowKind::Installed(InstalledPlugin {
            dir: "",
            refused: Some("Its folder name is not valid text"),
            name: "bad\u{FFFD}name",
            version: "",
            description: "",
            enabled: false,
            tier: PluginTier::Manual,
        });
        assert_eq!(kind.header().name, "bad\u{FFFD}name");
    }

    /// T0177: a refused directory's name is unchecked text in a label.
    /// It shows on one line, every character visible, and '@' as itself.
    #[test]
    fn refused_title_is_one_visible_line() {
        assert_eq!(refused_title("x\ny"), "x<U+000A>y");
        assert_eq!(refused_title("\u{202E}gpj.exe"), "<U+202E>gpj.exe");
        assert_eq!(row_title("a@b", ""), "a@b");
        assert_eq!(row_title("a@b", "1.0"), "a@b  v1.0");
        // T0177 + T0176: the row's title is
        // escaped once, by `row_labels`, never twice.
        let header = RowHeader {
            name: "a@b",
            version: "1.0",
            description: "",
            meta_text: String::new(),
            badge: TrustBadge::Unverified,
        };
        let same = |t: &str| t.to_string();
        assert_eq!(row_labels(&header, same, same).title, "a@@b  v1.0");
    }

    #[test]
    fn installed_header_keeps_name_version_description_apart() {
        let kind = RowKind::Installed(InstalledPlugin {
            dir: "python-lint",
            refused: None,
            name: "Python Lint",
            version: "1.2.0",
            description: "Lints Python",
            enabled: false,
            tier: PluginTier::Community,
        });
        let header = kind.header();
        assert_eq!(header.name, "Python Lint");
        assert_eq!(header.version, "1.2.0");
        assert_eq!(header.description, "Lints Python");
        assert_eq!(header.meta_text, "Disabled | \u{2637} Community");
        assert_eq!(header.badge, TrustBadge::Community);
    }

    #[test]
    fn normalize_plugin_name_matches_registry_form() {
        assert_eq!(normalize_plugin_name("Python Lint"), "python-lint");
        assert_eq!(normalize_plugin_name("python-lint"), "python-lint");
    }

    /// The review must report on the code that will run, not the manifest:
    /// a plugin that watches every keystroke and loads code dynamically, with
    /// a clean plugin.toml.
    #[test]
    fn review_findings_come_from_the_code() {
        let init_lua = "local M = {}\nfunction M.on_text_changed(api, text) end\nlocal f = loadstring(\"return 1\")\nreturn M\n";
        let findings = review_code_findings(init_lua);
        assert!(
            findings.has_text_change_hook,
            "the keystroke-hook warning is not shown for init.lua's on_text_changed"
        );
        assert!(
            !findings.scan_warnings.is_empty(),
            "the scan reports nothing for init.lua's loadstring"
        );
    }

    /// A Frame label as FLTK draws it: "@@" is '@', and an undoubled '@'
    /// followed by another character ends the drawn text.
    fn as_drawn(label: &str) -> String {
        let mut out = String::new();
        let mut chars = label.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '@' {
                match chars.peek() {
                    Some('@') => {
                        chars.next();
                        out.push('@');
                    }
                    Some(_) => break,
                    None => out.push('@'),
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    /// The trust badge is FerrisPad's; the author and the tags are the
    /// registry's. The badge comes first, and nothing in the registry's text
    /// can hide it or draw in its place, once the row escapes the line.
    #[test]
    fn meta_line_badge_cannot_be_hidden() {
        let meta_label = |meta_text: String| {
            let header = RowHeader {
                name: "x",
                version: "1.0",
                description: "",
                meta_text,
                badge: TrustBadge::Community,
            };
            row_labels(&header, |t: &str| t.to_string(), |t: &str| t.to_string()).meta
        };
        for (author, tags) in [
            ("Mallory@ (hidden)", vec!["lint".to_string()]),
            ("", vec!["lint@ hidden".to_string()]),
        ] {
            let text = meta_label(official_meta_text(author, &tags, TrustBadge::Unverified));
            let drawn = as_drawn(&text);
            assert!(
                drawn.starts_with(TrustBadge::Unverified.label()),
                "{text:?} draws as {drawn:?}"
            );
            assert!(drawn.contains(author), "{text:?} draws as {drawn:?}");
        }
        let text = meta_label(community_meta_text("bob@example"));
        assert!(as_drawn(&text).contains("bob@example"), "{text:?}");
    }

    /// The tier comes from the plugin's own directory, not from a directory
    /// named after its self-chosen name (an official plugin's, say).
    #[test]
    fn installed_tier_is_looked_up_by_directory() {
        let dir = tempfile::tempdir().unwrap();
        let plugin_dir = dir.path().join("evil");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(plugin_dir.join("init.lua"), "return {}").unwrap();
        std::fs::write(plugin_dir.join("plugin.toml"), "name = \"Python Lint\"\n").unwrap();
        let mut pm = PluginManager::new(true);
        pm.load_plugins(dir.path());
        assert_eq!(
            installed_dir_name(&pm.list_plugins()[0]).as_deref(),
            Some("evil")
        );
    }
}
