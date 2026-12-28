use std::collections::HashSet;

use fltk::{
    app::Sender,
    enums::{Key, Shortcut},
    menu::{MenuBar, MenuFlag},
    prelude::*,
};

use crate::app::domain::reading_order::ReadingOrder;
use crate::app::domain::zoom::ZoomStep;
use crate::app::plugins::{PluginManager, PluginMenuItem, plugin_display_name};
use crate::app::services::encoding::{SaveEncoding, TextEncoding};
use crate::app::services::line_endings::LineEnding;
use crate::app::services::shortcut_registry::{ShortcutRegistry, normalize_shortcut};
use crate::app::{AppSettings, Message};

/// Reserved keyboard shortcuts that plugins cannot override.
/// These are built-in editor functions.
const RESERVED_SHORTCUTS: &[&str] = &[
    "ctrl+t",
    "ctrl+n",
    "ctrl+o",
    "ctrl+s",
    "ctrl+shift+s",
    "ctrl+w",
    "ctrl+tab",
    "ctrl+shift+tab",
    "ctrl+q",
    "ctrl+z",
    "ctrl+shift+z",
    "ctrl+x",
    "ctrl+c",
    "ctrl+v",
    "ctrl+a",
    "ctrl+f",
    "ctrl+h",
    "ctrl+g",
    "ctrl+m",
    "ctrl+shift+l", // Run All Checks
    "ctrl+shift+n", // New Session Window
    "ctrl+r",
    "ctrl+shift+r",
    "ctrl+equal", // Zoom In (T0219)
    "ctrl+minus", // Zoom Out
    "ctrl+0",     // Reset Zoom
];

/// Built-in shortcuts: (menu_path/command_id, default_shortcut_string).
/// This table is the single source of truth for default built-in shortcuts:
/// a menu item from `builtin_menu_entries()` gets a shortcut iff its path has
/// a row here. Read it through `builtin_shortcut_defaults()`, which applies
/// the `tabs_enabled` variants.
pub const BUILTIN_SHORTCUTS: &[(&str, &str)] = &[
    ("File/New", "Ctrl+T"), // Ctrl+N when tabs off
    ("File/Open...", "Ctrl+O"),
    ("File/Save", "Ctrl+S"),
    ("File/Save As...", "Ctrl+Shift+S"),
    ("File/Reload", "Ctrl+R"),
    ("File/Reload All", "Ctrl+Shift+R"),
    ("File/Close Tab", "Ctrl+W"),            // tabs only
    ("File/Next Tab", "Ctrl+Tab"),           // tabs only
    ("File/Previous Tab", "Ctrl+Shift+Tab"), // tabs only
    ("File/New Session Window...", "Ctrl+Shift+N"),
    ("File/Quit", "Ctrl+Q"),
    ("Edit/Undo", "Ctrl+Z"),
    ("Edit/Redo", "Ctrl+Shift+Z"),
    ("Edit/Cut", "Ctrl+X"),
    ("Edit/Copy", "Ctrl+C"),
    ("Edit/Paste", "Ctrl+V"),
    ("Edit/Select All", "Ctrl+A"),
    ("Edit/Find...", "Ctrl+F"),
    ("Edit/Replace...", "Ctrl+H"),
    ("Edit/Go To Line...", "Ctrl+G"),
    ("View/Preview in Browser", "Ctrl+M"),
    ("View/Zoom/Zoom In", "Ctrl+Equal"),
    ("View/Zoom/Zoom Out", "Ctrl+Minus"),
    ("View/Zoom/Reset Zoom", "Ctrl+0"),
    ("Plugins/General/Run All Checks", "Ctrl+Shift+L"),
];

/// The built-in shortcuts nobody can change (T0231): `(menu path, keys)`.
/// Ctrl and one Shift alone are no menu shortcut (`ui::rtl_toggle` reads
/// them); the Key Shortcuts dialog lists them after the others.
pub const FIXED_SHORTCUTS: &[(&str, &str)] = &[
    ("Format/Reading Order/Right to Left", "Ctrl+Right Shift"),
    ("Format/Reading Order/Left to Right", "Ctrl+Left Shift"),
];

/// Built-in commands whose menu items exist only when tabs are enabled.
const TAB_ONLY_COMMANDS: &[&str] = &["File/Close Tab", "File/Next Tab", "File/Previous Tab"];

/// The built-in `(command_id, default_shortcut)` pairs that apply for this
/// tab mode: tab-only commands are left out when tabs are disabled, and
/// `File/New` falls back to Ctrl+N. The menu build, the in-place override
/// pass and the shortcut dialog all read `BUILTIN_SHORTCUTS` through here, so
/// the tab-mode rules live in one place.
pub fn builtin_shortcut_defaults(
    tabs_enabled: bool,
) -> impl Iterator<Item = (&'static str, &'static str)> {
    BUILTIN_SHORTCUTS.iter().filter_map(move |&(id, default)| {
        if tabs_enabled {
            Some((id, default))
        } else if TAB_ONLY_COMMANDS.contains(&id) {
            None
        } else if id == "File/New" {
            Some((id, "Ctrl+N"))
        } else {
            Some((id, default))
        }
    })
}

/// Resolve the effective shortcut for a built-in command.
/// Returns the FLTK Shortcut from the registry override or the provided default string.
pub fn resolve_shortcut(registry: &ShortcutRegistry, id: &str, default: &str) -> Shortcut {
    let effective = registry.effective_shortcut(id, default);
    if effective.is_empty() {
        return Shortcut::None;
    }
    parse_shortcut(effective).unwrap_or(Shortcut::None)
}

/// Preset sizes shown in the Format/Font Size submenu.
pub const PRESET_FONT_SIZES: &[i32] = &[8, 10, 12, 14, 16, 18, 20, 24, 28, 32];

/// Compose the label for a Font Size submenu entry.
/// All entries are right-padded to the same column; the active size gets a
/// trailing `← current` marker so the menu doesn't look bare.
pub fn font_size_label(sz: i32, is_active: bool) -> String {
    if is_active {
        format!(" {:>3}  \u{2190} current ", sz)
    } else {
        format!(" {:>3}  ", sz)
    }
}

fn font_size_path(sz: i32, is_active: bool) -> String {
    format!("Format/Font Size/{}", font_size_label(sz, is_active))
}

/// File → Save with Encoding's item for `target` (T0221).
pub fn save_encoding_path(target: SaveEncoding) -> String {
    format!("File/Save with Encoding/{}", target.label())
}

/// File → Reopen with Encoding's item for `encoding` (T0221).
pub fn reopen_encoding_path(encoding: TextEncoding) -> String {
    format!("File/Reopen with Encoding/{}", encoding.label())
}

/// Format → Line Endings' item for `ending` (T0220).
pub fn line_ending_path(ending: LineEnding) -> String {
    format!("Format/Line Endings/{}", ending.label())
}

/// Format → Reading Order's item for `order` (T0231).
pub fn reading_order_path(order: ReadingOrder) -> String {
    format!("Format/Reading Order/{}", order.label())
}

/// Keeps a submenu's check on the active document's value: its line ending
/// (T0220), its reading order (T0231). Checked on every loop iteration; the
/// menu is touched only when the value shown changes.
#[derive(Debug)]
pub struct CheckedItem<T> {
    /// The value checked last: `Some(None)` for none (a mixed text), `None`
    /// before the first sync or after [`CheckedItem::invalidate`].
    shown: Option<Option<T>>,
}

impl<T> Default for CheckedItem<T> {
    fn default() -> Self {
        Self { shown: None }
    }
}

impl<T: Copy + PartialEq> CheckedItem<T> {
    /// Check `checked`'s item among those of `values`, each at its `path`,
    /// and only it; none when `None`.
    pub fn sync(
        &mut self,
        menu: &mut MenuBar,
        values: &[T],
        path: fn(T) -> String,
        checked: Option<T>,
    ) {
        if self.shown == Some(checked) {
            return;
        }
        self.shown = Some(checked);
        for &value in values {
            let idx = menu.find_index(&path(value));
            if idx >= 0
                && let Some(mut item) = menu.at(idx)
            {
                if Some(value) == checked {
                    item.set();
                } else {
                    item.clear();
                }
            }
        }
    }

    /// The menu may no longer show what was synced (a click checks the
    /// clicked item): the next sync sets it again.
    pub fn invalidate(&mut self) {
        self.shown = None;
    }
}

/// Move the `← current` marker from `prev` to `new` in the Font Size submenu.
/// Each side is best-effort (skipped if no preset matches), so non-preset
/// sizes (e.g. picked via the font picker) just leave the menu unmarked.
pub fn apply_font_size_active(menu: &mut MenuBar, prev: i32, new: i32) {
    if prev == new {
        return;
    }
    let old_path = font_size_path(prev, true);
    let idx = menu.find_index(&old_path);
    if idx >= 0
        && let Some(mut item) = menu.at(idx)
    {
        item.set_label(&font_size_label(prev, false));
    }
    let new_path = font_size_path(new, false);
    let idx = menu.find_index(&new_path);
    if idx >= 0
        && let Some(mut item) = menu.at(idx)
    {
        item.set_label(&font_size_label(new, true));
    }
}

/// Apply shortcut overrides to an existing menu bar (in-place mutation).
/// This avoids a full menu rebuild when only shortcuts change.
pub fn apply_shortcut_overrides(
    menu: &mut MenuBar,
    registry: &ShortcutRegistry,
    tabs_enabled: bool,
) {
    for (id, default) in builtin_shortcut_defaults(tabs_enabled) {
        let shortcut = resolve_shortcut(registry, id, default);
        let idx = menu.find_index(id);
        if idx >= 0
            && let Some(mut item) = menu.at(idx)
        {
            item.set_shortcut(shortcut);
        }
    }
}

/// The menu path of the command bound to `normalized` (a `normalize_shortcut`
/// string), or `None` when nothing is bound to it.
///
/// Resolves exactly as the menu binds its shortcuts: the built-in table with
/// the user's overrides, then the plugin menu items (`plugins` in menu order:
/// plugin name and its menu items) through the same [`PluginShortcutBinder`]
/// the Plugins menu uses.
pub fn command_for_shortcut<'a>(
    normalized: &str,
    registry: &ShortcutRegistry,
    tabs_enabled: bool,
    plugins: impl IntoIterator<Item = (&'a str, &'a [PluginMenuItem])>,
) -> Option<String> {
    let builtin = builtin_shortcut_defaults(tabs_enabled).find(|&(id, default)| {
        let effective = registry.effective_shortcut(id, default);
        parse_shortcut(effective).is_some() && normalize_shortcut(effective) == normalized
    });
    if let Some((id, _)) = builtin {
        return Some(id.to_string());
    }

    let mut binder = PluginShortcutBinder::new();
    for (plugin_name, items) in plugins {
        for item in items {
            if let PluginItemShortcut::Bound(_, bound) = binder.bind(registry, plugin_name, item)
                && bound == normalized
            {
                return Some(plugin_item_path(plugin_name, &item.label));
            }
        }
    }
    None
}

/// Menu path of a plugin's menu item: `Plugins/<Display Name>/<label>`,
/// both parts escaped ([`escape_menu_item`]): they are manifest text.
fn plugin_item_path(plugin_name: &str, label: &str) -> String {
    format!(
        "{}/{}",
        plugin_menu_base(plugin_name),
        escape_menu_item(label)
    )
}

/// Menu path of a plugin's flat toggle or submenu: `Plugins/<Display Name>`,
/// escaped. The loader refuses names with menu syntax and FerrisPad's own
/// submenu names; this escaping is the second line. FLTK stores a label with
/// its `\` escapes removed and `find_index` matches the stored text, so an
/// escaped `/`, `\` or leading `_` would never be found again: that is safe
/// only because `plugin_text_problem` refuses them at load and
/// `remove_plugin_menu_entries` returns early on them. Keep the rules together.
fn plugin_menu_base(plugin_name: &str) -> String {
    format!(
        "Plugins/{}",
        escape_menu_item(&plugin_display_name(plugin_name))
    )
}

/// What a plugin menu item's shortcut resolves to.
enum PluginItemShortcut {
    /// No shortcut: none declared, or unbound by the user.
    Unbound,
    /// Bound: the FLTK shortcut and its normalized string.
    Bound(Shortcut, String),
    /// Declared, but reserved or taken by an earlier plugin item.
    Conflict(String),
    /// Declared, but not a valid shortcut.
    Invalid(String),
}

/// Binds plugin menu-item shortcuts in menu order: the user's override, else
/// the manifest default, and never a reserved shortcut or one an earlier item
/// took. Shared by the Plugins menu build and `command_for_shortcut`, so a
/// shortcut resolves to the item the menu really holds.
struct PluginShortcutBinder {
    used: HashSet<String>,
}

impl PluginShortcutBinder {
    fn new() -> Self {
        Self {
            used: RESERVED_SHORTCUTS.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn bind(
        &mut self,
        registry: &ShortcutRegistry,
        plugin_name: &str,
        item: &PluginMenuItem,
    ) -> PluginItemShortcut {
        let cmd_id = plugin_command_id(plugin_name, &item.action);
        let manifest_default = item.shortcut.as_deref().unwrap_or("");
        // An enabled override wins, even an empty one (explicitly unbound).
        let sc_str = registry.effective_shortcut(&cmd_id, manifest_default);
        if sc_str.is_empty() {
            return PluginItemShortcut::Unbound;
        }
        let normalized = normalize_shortcut(sc_str);
        if self.used.contains(&normalized) {
            PluginItemShortcut::Conflict(sc_str.to_string())
        } else if let Some(sc) = parse_shortcut(sc_str) {
            self.used.insert(normalized.clone());
            PluginItemShortcut::Bound(sc, normalized)
        } else {
            PluginItemShortcut::Invalid(sc_str.to_string())
        }
    }
}

/// Build a plugin command ID from plugin name and action.
///
/// The name is the part that can hold a ':' and make two IDs one (T0176), so
/// its '%' and ':' are percent-encoded: an ordinary name keeps its ID, and
/// saved overrides keep applying. [`plugin_command_name`] decodes it.
pub fn plugin_command_id(plugin_name: &str, action: &str) -> String {
    let name = plugin_name.replace('%', "%25").replace(':', "%3A");
    format!("plugin:{name}:{action}")
}

/// The plugin name in a [`plugin_command_id`]'s name part, decoded.
pub fn plugin_command_name(encoded: &str) -> String {
    encoded.replace("%3A", ":").replace("%25", "%")
}

/// Parse a shortcut string like "Ctrl+Shift+P" into an FLTK Shortcut.
/// Returns None if the string is invalid or empty.
fn parse_shortcut(s: &str) -> Option<Shortcut> {
    if s.is_empty() {
        return None;
    }

    let parts: Vec<&str> = s.split('+').map(|p| p.trim()).collect();
    if parts.is_empty() {
        return None;
    }

    let mut result = Shortcut::None;
    let mut has_key = false;

    for part in parts {
        let lower = part.to_lowercase();
        match lower.as_str() {
            "ctrl" | "control" => result |= Shortcut::Ctrl,
            "shift" => result |= Shortcut::Shift,
            "alt" => result |= Shortcut::Alt,
            _ => {
                // This should be the key
                if has_key {
                    // Multiple keys specified, invalid
                    return None;
                }
                has_key = true;

                // Handle function keys F1-F12
                if lower.starts_with('f')
                    && lower.len() >= 2
                    && let Ok(num) = lower[1..].parse::<u32>()
                    && (1..=12).contains(&num)
                {
                    let fkey = match num {
                        1 => Key::F1,
                        2 => Key::F2,
                        3 => Key::F3,
                        4 => Key::F4,
                        5 => Key::F5,
                        6 => Key::F6,
                        7 => Key::F7,
                        8 => Key::F8,
                        9 => Key::F9,
                        10 => Key::F10,
                        11 => Key::F11,
                        12 => Key::F12,
                        _ => unreachable!(),
                    };
                    result = result | fkey;
                    continue;
                }

                // Named special keys
                match lower.as_str() {
                    "tab" => {
                        result = result | Key::Tab;
                        continue;
                    }
                    "backspace" => {
                        result = result | Key::BackSpace;
                        continue;
                    }
                    "delete" | "del" => {
                        result = result | Key::Delete;
                        continue;
                    }
                    "insert" | "ins" => {
                        result = result | Key::Insert;
                        continue;
                    }
                    "home" => {
                        result = result | Key::Home;
                        continue;
                    }
                    "end" => {
                        result = result | Key::End;
                        continue;
                    }
                    "pageup" | "pgup" => {
                        result = result | Key::PageUp;
                        continue;
                    }
                    "pagedown" | "pgdn" => {
                        result = result | Key::PageDown;
                        continue;
                    }
                    "left" => {
                        result = result | Key::Left;
                        continue;
                    }
                    "right" => {
                        result = result | Key::Right;
                        continue;
                    }
                    "up" => {
                        result = result | Key::Up;
                        continue;
                    }
                    "down" => {
                        result = result | Key::Down;
                        continue;
                    }
                    "space" => {
                        result = result | Key::from_char(' ');
                        continue;
                    }
                    "escape" | "esc" => {
                        result = result | Key::Escape;
                        continue;
                    }
                    // The key names the shortcut dialog writes (T0219).
                    "equal" => {
                        result = result | Key::from_char('=');
                        continue;
                    }
                    "minus" => {
                        result = result | Key::from_char('-');
                        continue;
                    }
                    _ => {}
                }

                // Single character key (A-Z, 0-9)
                if part.len() == 1 {
                    let ch = part.chars().next().unwrap().to_ascii_lowercase();
                    if ch.is_ascii_alphanumeric() {
                        result = result | ch;
                        continue;
                    }
                }

                // Unknown key
                return None;
            }
        }
    }

    if !has_key {
        // No key specified, only modifiers
        return None;
    }

    Some(result)
}

/// Check if a shortcut string is valid (can be parsed into an FLTK shortcut)
pub fn is_valid_shortcut(s: &str) -> bool {
    !s.is_empty() && parse_shortcut(s).is_some()
}

/// One built-in menu item: its path (which is also its command ID), its flags
/// and the Message it emits. The shortcut is deliberately not stored here: it
/// is looked up by path in `BUILTIN_SHORTCUTS`, so a default shortcut lives in
/// exactly one place and a path typo on either side fails the unit tests.
#[derive(Debug, Clone)]
pub struct MenuEntry {
    pub path: String,
    pub flag: MenuFlag,
    pub msg: Message,
}

/// The built-in menu, in display order. Pure data (no FLTK widget), so the
/// menu/shortcut-table consistency is unit-testable.
pub fn builtin_menu_entries(
    settings: &AppSettings,
    initial_dark_mode: bool,
    tabs_enabled: bool,
) -> Vec<MenuEntry> {
    let item = |path: &str, flag: MenuFlag, msg: Message| MenuEntry {
        path: path.to_string(),
        flag,
        msg,
    };
    let normal = |path: &str, msg: Message| item(path, MenuFlag::Normal, msg);
    let toggle = |path: &str, on: bool, msg: Message| {
        let flag = if on {
            MenuFlag::Toggle | MenuFlag::Value
        } else {
            MenuFlag::Toggle
        };
        item(path, flag, msg)
    };

    // File
    let mut entries = vec![
        normal("File/New", Message::FileNew),
        normal("File/Open...", Message::FileOpen),
        normal("File/Save", Message::FileSave),
        normal("File/Save As...", Message::FileSaveAs),
    ];
    // T0221: the encodings, after Save As and after Reload All.
    entries.extend(SaveEncoding::all().into_iter().map(|target| {
        item(
            &save_encoding_path(target),
            MenuFlag::Normal,
            Message::SaveWithEncoding(target),
        )
    }));
    entries.extend([
        normal("File/Reload", Message::FileReload),
        normal("File/Reload All", Message::FileReloadAll),
    ]);
    entries.extend(TextEncoding::ALL.into_iter().map(|encoding| {
        item(
            &reopen_encoding_path(encoding),
            MenuFlag::Normal,
            Message::ReopenWithEncoding(encoding),
        )
    }));
    entries.extend([
        normal("File/Sessions...", Message::SessionShowPicker),
        normal("File/New Session Window...", Message::SessionNewWindow),
    ]);
    if tabs_enabled {
        entries.extend([
            normal("File/Close Tab", Message::TabCloseActive),
            normal("File/Next Tab", Message::TabNext),
            normal("File/Previous Tab", Message::TabPrevious),
        ]);
    }
    entries.extend([
        normal("File/Settings...", Message::OpenSettings),
        normal("File/Quit", Message::FileQuit),
        // Edit
        normal("Edit/Undo", Message::EditUndo),
        normal("Edit/Redo", Message::EditRedo),
        normal("Edit/Cut", Message::EditCut),
        normal("Edit/Copy", Message::EditCopy),
        normal("Edit/Paste", Message::EditPaste),
        normal("Edit/Select All", Message::SelectAll),
        normal("Edit/Find...", Message::ShowFind),
        normal("Edit/Replace...", Message::ShowReplace),
        normal("Edit/Go To Line...", Message::ShowGoToLine),
        normal("Edit/Key Shortcuts...", Message::ShowKeyShortcuts),
        // View
        toggle(
            "View/Toggle Line Numbers",
            settings.line_numbers_enabled,
            Message::ToggleLineNumbers,
        ),
        toggle(
            "View/Toggle Word Wrap",
            settings.word_wrap_enabled,
            Message::ToggleWordWrap,
        ),
        toggle(
            "View/Toggle Current Line Highlight",
            settings.highlight_current_line,
            Message::ToggleCurrentLineHighlight,
        ),
        toggle(
            "View/Toggle Dark Mode",
            initial_dark_mode,
            Message::ToggleDarkMode,
        ),
        toggle(
            "View/Toggle Syntax Highlighting",
            settings.highlighting_enabled,
            Message::ToggleHighlighting,
        ),
        normal("View/Preview in Browser", Message::TogglePreview),
        normal("View/Diagnostics Panel", Message::ToggleDiagnosticsPanel),
        // T0219: the view zoom, on top of Format → Font Size.
        normal("View/Zoom/Zoom In", Message::Zoom(ZoomStep::In)),
        normal("View/Zoom/Zoom Out", Message::Zoom(ZoomStep::Out)),
        normal("View/Zoom/Reset Zoom", Message::Zoom(ZoomStep::Reset)),
        // Format
        normal(
            "Format/Font/Screen (Bold)",
            Message::SetFont("ScreenBold".to_string()),
        ),
        normal(
            "Format/Font/Courier",
            Message::SetFont("Courier".to_string()),
        ),
        normal(
            "Format/Font/Helvetica Mono",
            Message::SetFont("HelveticaMono".to_string()),
        ),
        normal("Format/Font/More Fonts...", Message::OpenFontPicker),
    ]);
    let current_size = settings.font_size as i32;
    entries.extend(PRESET_FONT_SIZES.iter().map(|&sz| {
        normal(
            &font_size_path(sz, sz == current_size),
            Message::SetFontSize(sz),
        )
    }));
    // T0220: the line endings, after the font sizes. Radio items: the
    // one the text is in is checked (`CheckedItem`), a new document's
    // to start with.
    entries.extend(LineEnding::ALL.iter().map(|&e| {
        let flag = if e == LineEnding::platform() {
            MenuFlag::Radio | MenuFlag::Value
        } else {
            MenuFlag::Radio
        };
        item(&line_ending_path(e), flag, Message::SetLineEnding(e))
    }));
    // T0231: the reading order, a new document's checked to start with.
    entries.extend(ReadingOrder::ALL.into_iter().map(|order| {
        let flag = if order == ReadingOrder::default() {
            MenuFlag::Radio | MenuFlag::Value
        } else {
            MenuFlag::Radio
        };
        item(
            &reading_order_path(order),
            flag,
            Message::SetReadingOrder(order),
        )
    }));
    entries.extend([
        // Plugins - General submenu with core functionality
        toggle(
            "Plugins/General/Enable Plugins",
            settings.plugins_enabled,
            Message::PluginsToggleGlobal,
        ),
        normal("Plugins/General/Run All Checks", Message::ManualHighlight),
        normal("Plugins/General/Reload All", Message::PluginsReloadAll),
        normal(
            "Plugins/General/Plugin Manager...",
            Message::ShowPluginManager,
        ),
        normal("Plugins/General/Settings...", Message::ShowPluginSettings),
        // Help
        normal("Help/About FerrisPad", Message::ShowAbout),
        normal("Help/Check for Updates...", Message::CheckForUpdates),
        normal("Help/Star FerrisPad on GitHub...", Message::OpenStarPage),
    ]);
    entries
}

pub fn build_menu(
    menu: &mut MenuBar,
    sender: &Sender<Message>,
    settings: &AppSettings,
    initial_dark_mode: bool,
    tabs_enabled: bool,
    registry: &ShortcutRegistry,
) {
    for entry in builtin_menu_entries(settings, initial_dark_mode, tabs_enabled) {
        // Items without a BUILTIN_SHORTCUTS row get no shortcut (and are not
        // rebindable), exactly as before.
        let shortcut = builtin_shortcut_defaults(tabs_enabled)
            .find(|&(id, _)| id == entry.path)
            .map_or(Shortcut::None, |(id, default)| {
                resolve_shortcut(registry, id, default)
            });
        menu.add_emit(&entry.path, shortcut, entry.flag, *sender, entry.msg);
        // File → Open Recent goes right under File → Open… (T0116). It is
        // created here, in order, because FLTK's insert() appends a path
        // item at the end of its submenu whatever the index; the list itself
        // is filled by rebuild_recent_menu.
        if entry.path == "File/Open..." {
            add_empty_recent_item(menu);
        }
    }
}

fn add_empty_recent_item(menu: &mut MenuBar) {
    menu.add(
        &format!("{OPEN_RECENT_MENU}/(no recent files)"),
        Shortcut::None,
        MenuFlag::Inactive,
        |_| {},
    );
}

/// `text` as an FLTK widget label that shows exactly that text: `@` would
/// start a symbol ("notes@home.md" drew as "notes") and `&` would underline
/// the next letter as a shortcut. Measure the plain text, show the escaped.
pub fn escape_label_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '@' => out.push_str("@@"),
            '&' => out.push_str("&&"),
            _ => out.push(c),
        }
    }
    out
}

/// `text` as ONE FLTK menu item (the part after the last `/` of a path):
/// [`escape_label_text`], plus `/` (a submenu), `\` (the escape itself) and
/// a leading `_` (a divider) escaped, and a tab (which right-aligns the rest
/// of a menu label) shown as a space.
pub fn escape_menu_item(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, c) in text.chars().enumerate() {
        match c {
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '_' if i == 0 => out.push_str("\\_"),
            '\t' => out.push(' '),
            _ => out.push_str(&escape_label_text(c.encode_utf8(&mut [0; 4]))),
        }
    }
    out
}

/// Add one flat item per label to `menu`, each shown literally
/// ([`escape_menu_item`]), and return the indices of the labels that got an
/// item, in menu order: the n-th item stands for `labels[returned[n]]` (T0175).
///
/// FLTK merges a label it sees as one already in the menu (`Fl_Menu_::add`
/// compares labels ignoring '&', and a tab is drawn as a space) and adds no
/// item, so the menu's size is what tells: a label whose add did not grow
/// it is skipped. This follows FLTK instead of predicting it. (`add_choice`
/// is never used for such labels: it also splits on '|'.)
pub fn add_literal_items<M: MenuExt>(menu: &mut M, labels: &[&str]) -> Vec<usize> {
    let mut kept = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        let before = menu.size();
        menu.add(
            &escape_menu_item(label),
            Shortcut::None,
            MenuFlag::Normal,
            |_| {},
        );
        if menu.size() > before {
            kept.push(i);
        }
    }
    kept
}

/// The submenu that lists the recently opened files (T0116).
pub const OPEN_RECENT_MENU: &str = "File/Open Recent";

/// Rebuild File → Open Recent from `list`: one item per file (most recent
/// first), a divider, then Clear Recent. An empty list shows a single
/// inactive "(no recent files)". `build_menu` creates the submenu under
/// File → Open….
pub fn rebuild_recent_menu(menu: &mut MenuBar, sender: &Sender<Message>, list: &[String]) {
    use crate::app::services::recent_files::{CLEAR_RECENT_LABEL, labels};

    let idx = menu.find_index(OPEN_RECENT_MENU);
    if idx < 0 {
        // build_menu creates the submenu; without it there is nowhere to go.
        return;
    }
    if let Err(e) = menu.clear_submenu(idx) {
        eprintln!("[menu] could not clear {OPEN_RECENT_MENU}: {e:?}");
        return;
    }

    if list.is_empty() {
        add_empty_recent_item(menu);
        return;
    }
    let last = list.len() - 1;
    for (i, (path, label)) in list.iter().zip(labels(list)).enumerate() {
        let flag = if i == last {
            MenuFlag::MenuDivider
        } else {
            MenuFlag::Normal
        };
        menu.add_emit(
            &format!("{OPEN_RECENT_MENU}/{}", escape_menu_item(&label)),
            Shortcut::None,
            flag,
            *sender,
            Message::OpenRecentFile(path.clone()),
        );
    }
    menu.add_emit(
        &format!("{OPEN_RECENT_MENU}/{CLEAR_RECENT_LABEL}"),
        Shortcut::None,
        MenuFlag::Normal,
        *sender,
        Message::ClearRecentFiles,
    );
}

/// Remove all menu entries for a plugin by name.
/// This handles both flat toggles and submenu items.
fn remove_plugin_menu_entries(menu: &mut MenuBar, name: &str) {
    use crate::app::plugins::security::{is_reserved_plugin_name, plugin_text_problem};
    // Such a name was never loaded, so it has no entries, and its path could
    // name one of FerrisPad's own items (T0171).
    if is_reserved_plugin_name(name) || plugin_text_problem(name).is_some() {
        return;
    }
    let base = plugin_menu_base(name);

    // Remove flat toggle if exists (try both raw name and display name)
    for flat_label in [format!("Plugins/{}", escape_menu_item(name)), base.clone()] {
        loop {
            let idx = menu.find_index(&flat_label);
            if idx < 0 {
                break;
            }
            menu.remove(idx);
        }
    }

    // Remove submenu items by trying common patterns (both raw and display name)
    let submenu_prefix = format!("{base}/");

    // Remove known entries: Enable, Settings...
    for suffix in ["Enable", "Settings..."] {
        loop {
            let idx = menu.find_index(&format!("{}{}", submenu_prefix, suffix));
            if idx < 0 {
                break;
            }
            menu.remove(idx);
        }
    }

    // Try to remove any remaining submenu entries
    // FLTK find_index can match partial paths, so this will find any item
    // that starts with "Plugins/{name}/"
    for _ in 0..50 {
        // Limit iterations to avoid infinite loop
        let idx = menu.find_index(&submenu_prefix);
        if idx < 0 {
            break;
        }
        menu.remove(idx);
    }
}

/// Rebuild the plugins submenu with the current list of plugins.
/// Plugins with menu_items get their own submenu; plugins without stay flat.
pub fn rebuild_plugins_menu(
    menu: &mut MenuBar,
    sender: &Sender<Message>,
    settings: &AppSettings,
    plugins: &PluginManager,
    registry: &ShortcutRegistry,
) {
    rebuild_plugins_menu_with_orphans(menu, sender, settings, plugins, &[], registry);
}

/// Rebuild the plugins menu, also cleaning up entries for orphaned plugins
/// (plugins that were uninstalled and are no longer in the plugin list)
pub fn rebuild_plugins_menu_with_orphans(
    menu: &mut MenuBar,
    sender: &Sender<Message>,
    settings: &AppSettings,
    plugins: &PluginManager,
    orphaned_names: &[String],
    registry: &ShortcutRegistry,
) {
    // Plugin shortcuts may not take a reserved or already-bound one
    let mut binder = PluginShortcutBinder::new();

    // Find and remove old plugin entries (except Enable Plugins, Reload All, Run Checks)
    // This is a bit hacky but FLTK doesn't have great dynamic menu support

    // Note: We no longer use text separators "---". Instead, we use MenuDivider flag
    // on menu items to draw visual divider lines below them.

    // Remove the "Installed Plugins" label if it exists
    loop {
        let idx = menu.find_index("Plugins/───── Installed Plugins ─────");
        if idx < 0 {
            break;
        }
        menu.remove(idx);
    }

    // Remove all plugin-related entries (flat toggles and submenus)
    let plugin_list = plugins.list_plugins();
    for plugin in plugin_list.iter() {
        remove_plugin_menu_entries(menu, &plugin.name);
    }

    // Also remove entries for orphaned plugins (just uninstalled)
    for name in orphaned_names {
        remove_plugin_menu_entries(menu, name);
    }

    // Add plugins to menu if any exist
    if !plugin_list.is_empty() {
        // Find position after "General/Settings..." to insert plugins
        let settings_idx = menu.find_index("Plugins/General/Settings...");
        if settings_idx >= 0 {
            let mut insert_pos = settings_idx + 1;

            // Add "Installed Plugins" label
            menu.insert(
                insert_pos,
                "Plugins/───── Installed Plugins ─────",
                Shortcut::None,
                MenuFlag::Normal,
                |_| {},
            );
            insert_pos += 1;

            // Add each plugin
            for plugin in plugin_list {
                if plugin.menu_items.is_empty() {
                    // Plugin without menu items: flat toggle (backward compatible)
                    let flag = if plugin.enabled {
                        MenuFlag::Toggle | MenuFlag::Value
                    } else {
                        MenuFlag::Toggle
                    };

                    let label = plugin_menu_base(&plugin.name);
                    let plugin_name = plugin.name.clone();
                    let s = *sender;

                    menu.insert(insert_pos, &label, Shortcut::None, flag, move |_| {
                        s.send(Message::PluginToggle(plugin_name.clone()))
                    });
                    insert_pos += 1;
                } else {
                    // Plugin with menu items: create submenu
                    let submenu_base = plugin_menu_base(&plugin.name);

                    // Enable toggle as first item in submenu, with divider below it
                    let enable_label = format!("{}/Enable", submenu_base);
                    let flag = if plugin.enabled {
                        MenuFlag::Toggle | MenuFlag::Value | MenuFlag::MenuDivider
                    } else {
                        MenuFlag::Toggle | MenuFlag::MenuDivider
                    };

                    let plugin_name = plugin.name.clone();
                    let s = *sender;

                    menu.insert(insert_pos, &enable_label, Shortcut::None, flag, move |_| {
                        s.send(Message::PluginToggle(plugin_name.clone()))
                    });
                    insert_pos += 1;

                    // Add "Settings..." menu item for plugin configuration
                    let settings_label = format!("{}/Settings...", submenu_base);
                    let plugin_name_settings = plugin.name.clone();
                    let s = *sender;

                    menu.insert(
                        insert_pos,
                        &settings_label,
                        Shortcut::None,
                        MenuFlag::Normal | MenuFlag::MenuDivider,
                        move |_| s.send(Message::ShowPluginConfig(plugin_name_settings.clone())),
                    );
                    insert_pos += 1;

                    // Add each menu item
                    for item in &plugin.menu_items {
                        let item_label = plugin_item_path(&plugin.name, &item.label);

                        let shortcut = match binder.bind(registry, &plugin.name, item) {
                            PluginItemShortcut::Unbound => Shortcut::None,
                            PluginItemShortcut::Bound(sc, _) => sc,
                            PluginItemShortcut::Conflict(sc_str) => {
                                eprintln!(
                                    "[plugins] Warning: shortcut '{}' for {}/{} conflicts with existing shortcut, skipping",
                                    sc_str, plugin.name, item.label
                                );
                                Shortcut::None
                            }
                            PluginItemShortcut::Invalid(sc_str) => {
                                eprintln!(
                                    "[plugins] Warning: invalid shortcut '{}' for {}/{}",
                                    sc_str, plugin.name, item.label
                                );
                                Shortcut::None
                            }
                        };

                        let plugin_name = plugin.name.clone();
                        let action = item.action.clone();
                        let s = *sender;

                        menu.insert(
                            insert_pos,
                            &item_label,
                            shortcut,
                            MenuFlag::Normal,
                            move |_| {
                                s.send(Message::PluginMenuAction {
                                    plugin_name: plugin_name.clone(),
                                    action: action.clone(),
                                })
                            },
                        );
                        insert_pos += 1;
                    }
                }
            }
        }
    }

    // Update the global enable checkbox
    let idx = menu.find_index("Plugins/General/Enable Plugins");
    if idx >= 0
        && let Some(mut item) = menu.at(idx)
    {
        if settings.plugins_enabled {
            item.set();
        } else {
            item.clear();
        }
    }
}

// ============================================================================
// Menu Item State Utilities
// ============================================================================
// These functions provide reusable patterns for enabling/disabling menu items
// based on context (file type, plugin state, etc.)

/// Set a menu item's enabled state by its path.
/// Returns true if the item was found and updated.
pub fn set_menu_item_enabled(menu: &mut MenuBar, path: &str, enabled: bool) -> bool {
    let idx = menu.find_index(path);
    if idx >= 0
        && let Some(mut item) = menu.at(idx)
    {
        if enabled {
            item.activate();
        } else {
            item.deactivate();
        }
        return true;
    }
    false
}

/// Check if a file path matches any of the given extensions (case-insensitive).
/// Extensions should include the dot, e.g., &[".py", ".pyi"]
pub fn file_matches_extensions(file_path: Option<&str>, extensions: &[&str]) -> bool {
    file_path
        .map(|p| {
            let lower = p.to_lowercase();
            extensions.iter().any(|ext| lower.ends_with(ext))
        })
        .unwrap_or(false)
}

/// Update a menu item's enabled state based on file extension.
/// This is the primary utility for lazy-loading menu items based on file type.
///
/// # Example
/// ```ignore
/// // Enable "Run Lint" only for Python files
/// update_menu_for_extensions(menu, "Plugins/Python Lint/Run Lint", file_path, &[".py", ".pyi"]);
///
/// // Enable preview only for Markdown files
/// update_menu_for_extensions(menu, "View/Preview in Browser", file_path, &[".md", ".markdown"]);
/// ```
pub fn update_menu_for_extensions(
    menu: &mut MenuBar,
    menu_path: &str,
    file_path: Option<&str>,
    extensions: &[&str],
) -> bool {
    let enabled = file_matches_extensions(file_path, extensions);
    set_menu_item_enabled(menu, menu_path, enabled)
}

// ============================================================================
// Specific Menu Update Functions
// ============================================================================

/// Update the "Preview in Browser" menu item based on whether the current file is markdown.
/// Only enables the menu item for .md files.
pub fn update_preview_menu(menu: &mut MenuBar, file_path: Option<&str>) {
    update_menu_for_extensions(
        menu,
        "View/Preview in Browser",
        file_path,
        &[".md", ".markdown"],
    );
}

/// Where `Fl_Menu_Bar::draw` starts its first item, in px from the bar's
/// left edge (T0146).
const MENU_BAR_LEFT: i32 = 6;
/// What `Fl_Menu_Bar::draw` adds to each top-level label's width.
const MENU_ITEM_PAD: i32 = 16;
/// Room kept after the last item, so it does not touch the window's edge:
/// the same as the bar's left margin.
const MENU_BAR_RIGHT: i32 = 6;

/// The width a menu bar needs to show every top-level item whole, from the
/// items' label widths, laid out as `Fl_Menu_Bar::draw` lays them out: a
/// left margin, then each label plus its padding, then a right margin
/// (T0146).
pub fn menu_bar_width(label_widths: &[i32]) -> i32 {
    MENU_BAR_LEFT
        + label_widths
            .iter()
            .map(|w| (*w).max(0) + MENU_ITEM_PAD)
            .sum::<i32>()
        + MENU_BAR_RIGHT
}

/// A menu label as FLTK draws it: `&&` is a literal `&`, and a single `&`
/// only underlines the next letter.
fn shortcut_label_text(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                chars.next();
                out.push('&');
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// `menu`'s visible top-level items as `Fl_Menu_Item::measure` sees them:
/// the label as drawn, in the item's own label font and size when it has
/// one, else in the menu's text font and size. Reads the items only, so it
/// is cheap enough for every loop iteration (T0147).
fn top_level_labels(menu: &MenuBar) -> Vec<(String, fltk::enums::Font, i32)> {
    let mut labels = Vec::new();
    // `next(0)` skips an invisible first item; `next(1)` steps over a
    // submenu to the next top-level item, and is None at the end.
    let mut item = menu.menu().and_then(|first| first.next(0));
    while let Some(it) = item {
        let custom = it.label_size() != 0 || it.label_font() != fltk::enums::Font::Helvetica;
        let font = if custom {
            it.label_font()
        } else {
            menu.text_font()
        };
        let size = if it.label_size() != 0 {
            it.label_size()
        } else {
            menu.text_size()
        };
        labels.push((
            shortcut_label_text(&it.label().unwrap_or_default()),
            font,
            size,
        ));
        item = it.next(1);
    }
    labels
}

/// The widths of `labels`, measured with FLTK. FLTK's current font is
/// restored afterwards: this runs outside `draw()`, where whatever sets a
/// font next must not inherit ours (T0147).
fn measure_labels(labels: &[(String, fltk::enums::Font, i32)]) -> Vec<i32> {
    let (font, size) = (fltk::draw::font(), fltk::draw::size());
    let widths = labels
        .iter()
        .map(|(text, font, size)| {
            fltk::draw::set_font(*font, *size);
            fltk::draw::measure(text, true).0
        })
        .collect();
    fltk::draw::set_font(font, size);
    widths
}

/// The label widths of `menu`'s visible top-level items, measured the way
/// `Fl_Menu_Item::measure` does (T0146).
pub fn menu_bar_label_widths(menu: &MenuBar) -> Vec<i32> {
    measure_labels(&top_level_labels(menu))
}

/// The width `menu` needs to show every top-level menu whole (T0146).
pub fn menu_bar_min_width(menu: &MenuBar) -> i32 {
    menu_bar_width(&menu_bar_label_widths(menu))
}

/// The menu bar's natural width, measured again only when its top-level
/// labels, their fonts or sizes change (T0147). The minimum window size
/// reads it on every loop iteration, mouse moves included: comparing the
/// labels is cheap, measuring them is not.
#[derive(Debug, Default)]
pub struct MenuWidthCache {
    labels: Option<Vec<(String, fltk::enums::Font, i32)>>,
    width: i32,
}

impl MenuWidthCache {
    /// Bring the width up to date with `menu`; true when it changed (or on
    /// the first call), so a caller can apply it only then.
    pub fn refresh(&mut self, menu: &MenuBar) -> bool {
        let labels = top_level_labels(menu);
        if self.labels.as_ref() == Some(&labels) {
            return false;
        }
        let width = menu_bar_width(&measure_labels(&labels));
        let changed = self.labels.is_none() || width != self.width;
        self.labels = Some(labels);
        self.width = width;
        changed
    }

    /// The width as of the last `refresh`.
    pub fn width(&self) -> i32 {
        self.width
    }
}

/// FLTK menu checks that must run on the process main thread (see
/// `ui::dialogs::main_thread_checks`); called by `tests/fltk_main_thread.rs`
/// (T0089). Not part of the public API.
#[doc(hidden)]
pub mod main_thread_checks {
    use super::*;
    use crate::app::services::shortcut_registry::ShortcutRegistry;

    fn file_menu_labels(menu: &MenuBar) -> Vec<String> {
        let file = menu.find_index("File");
        let mut labels = Vec::new();
        let mut i = file + 1;
        let mut depth = 0;
        while let Some(item) = menu.at(i) {
            match item.label() {
                None if depth == 0 => break,
                None => depth -= 1,
                Some(label) => {
                    if depth == 0 {
                        labels.push(label);
                    }
                    if item.is_submenu() {
                        depth += 1;
                    }
                }
            }
            i += 1;
        }
        labels
    }

    fn built_menu(list: &[String]) -> MenuBar {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut menu = MenuBar::default();
        build_menu(
            &mut menu,
            &sender,
            &AppSettings::default(),
            false,
            true,
            &ShortcutRegistry::from_settings(&Default::default()),
        );
        rebuild_recent_menu(&mut menu, &sender, list);
        menu
    }

    fn recent_submenu_labels(menu: &MenuBar) -> Vec<String> {
        let start = menu.find_index(OPEN_RECENT_MENU) + 1;
        (start..)
            .map_while(|i| menu.at(i).and_then(|item| item.label()))
            .collect()
    }

    /// A plugin's manifest name is untrusted. A plugin named like the
    /// built-in "General" submenu must not remove it, nor its items: Enable
    /// Plugins (the kill switch), Plugin Manager…, Settings…. Every plugin's
    /// name goes through `remove_plugin_menu_entries` on a rebuild, loaded or
    /// just uninstalled (`orphaned_names`), so the orphan path exercises it
    /// without loading Lua.
    pub fn plugin_named_general_keeps_builtin_menu() {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut menu = built_menu(&[]);
        let settings = AppSettings::default();
        let registry = ShortcutRegistry::from_settings(&Default::default());
        let plugins = crate::app::plugins::PluginManager::new(true);
        for name in ["General", "general", "General/Plugin Manager..."] {
            rebuild_plugins_menu_with_orphans(
                &mut menu,
                &sender,
                &settings,
                &plugins,
                &[name.to_string()],
                &registry,
            );
            for item in [
                "Plugins/General/Enable Plugins",
                "Plugins/General/Run All Checks",
                "Plugins/General/Reload All",
                "Plugins/General/Plugin Manager...",
                "Plugins/General/Settings...",
            ] {
                assert!(
                    menu.find_index(item) >= 0,
                    "a plugin named {name:?} removed the built-in {item:?}"
                );
            }
        }
    }

    /// T0116 (a3's review): file names with FLTK specials show whole, one
    /// item per file, and a file named "Clear Recent" does not replace the
    /// Clear Recent item.
    pub fn recent_files_open_recent_labels_are_whole() {
        let list = vec![
            "/work/notes@home.md".to_string(),
            "/work/R&D.md".to_string(),
            "/work/Clear Recent".to_string(),
        ];
        let menu = built_menu(&list);
        assert_eq!(
            recent_submenu_labels(&menu),
            vec![
                "notes@@home.md",
                "R&&D.md",
                "Clear Recent (2)",
                "Clear Recent"
            ],
        );
    }

    /// T0116: File → Open Recent sits right under File → Open…, and a
    /// rebuild replaces its items instead of adding a second submenu.
    /// T0147: the menu-bar width is cached. It is measured again only when
    /// a top-level label, its font or size changes, equals the uncached
    /// measure, and measuring leaves FLTK's current font as it found it.
    pub fn menu_width_cache_measures_only_on_change() {
        // Measuring text needs the display, open in the app by then; FLTK's
        // screen queries open it (the safe way, unlike `open_display`).
        let _ = fltk::app::screen_work_area(0);
        let mut menu = built_menu(&[]);
        let mut cache = MenuWidthCache::default();
        assert!(cache.refresh(&menu), "the first refresh measures");
        assert_eq!(cache.width(), menu_bar_min_width(&menu));
        assert!(!cache.refresh(&menu), "nothing changed: no new width");

        // A plugin adds a top-level menu: wider.
        let before = cache.width();
        menu.add(
            "Extra/Item",
            fltk::enums::Shortcut::None,
            fltk::menu::MenuFlag::Normal,
            |_| {},
        );
        assert!(cache.refresh(&menu), "a new top-level menu is measured");
        assert!(cache.width() > before, "{} <= {before}", cache.width());
        assert_eq!(cache.width(), menu_bar_min_width(&menu));

        // A larger menu font: wider again.
        let before = cache.width();
        menu.set_text_size(menu.text_size() + 6);
        assert!(cache.refresh(&menu), "a new text size is measured");
        assert!(cache.width() > before, "{} <= {before}", cache.width());

        // Measuring outside draw() restores the font it found.
        fltk::draw::set_font(fltk::enums::Font::Courier, 31);
        menu.set_text_size(menu.text_size() + 1);
        assert!(cache.refresh(&menu));
        assert_eq!(
            (fltk::draw::font(), fltk::draw::size()),
            (fltk::enums::Font::Courier, 31)
        );
    }

    pub fn recent_files_open_recent_sits_under_open() {
        let list = vec!["/work/notes.txt".to_string(), "/work/todo.md".to_string()];
        let mut menu = built_menu(&list);
        let labels = file_menu_labels(&menu);
        let open = labels.iter().position(|l| l == "Open...");
        let recent = labels.iter().position(|l| l == "Open Recent");
        assert_eq!(recent, open.map(|o| o + 1), "File menu order: {labels:?}");
        assert!(menu.find_index("File/Open Recent/notes.txt") >= 0);
        assert!(menu.find_index("File/Open Recent/Clear Recent") >= 0);

        let (sender, _receiver) = fltk::app::channel::<Message>();
        rebuild_recent_menu(&mut menu, &sender, &[]);
        let labels = file_menu_labels(&menu);
        assert_eq!(
            labels.iter().filter(|l| *l == "Open Recent").count(),
            1,
            "{labels:?}"
        );
        assert!(menu.find_index("File/Open Recent/notes.txt") < 0);
        assert!(menu.find_index("File/Open Recent/(no recent files)") >= 0);
    }
}

#[cfg(test)]
mod tests {
    use super::{menu_bar_width, shortcut_label_text};

    /// T0146: the menu bar's natural width, laid out as `Fl_Menu_Bar::draw`
    /// does: 6 px in, each label plus 16, 6 px after the last.
    #[test]
    fn min_window_menu_bar_width_from_label_widths() {
        assert_eq!(menu_bar_width(&[]), 12);
        assert_eq!(menu_bar_width(&[30]), 6 + 46 + 6);
        assert_eq!(
            menu_bar_width(&[26, 28, 34, 50, 52, 32]),
            6 + 42 + 44 + 50 + 66 + 68 + 48 + 6
        );
        assert_eq!(
            menu_bar_width(&[-5]),
            6 + 16 + 6,
            "a negative width counts as 0"
        );
    }

    /// A single `&` marks the underlined letter, `&&` is a literal `&`.
    #[test]
    fn min_window_menu_label_drops_shortcut_marks() {
        assert_eq!(shortcut_label_text("&File"), "File");
        assert_eq!(shortcut_label_text("R&&D"), "R&D");
        assert_eq!(shortcut_label_text("Help"), "Help");
        assert_eq!(shortcut_label_text("a&"), "a");
    }

    /// A plugin's menu item stays one item under its own submenu, shown as
    /// written: the label and the name are untrusted manifest text.
    #[test]
    fn plugin_item_path_keeps_untrusted_text_literal() {
        for (name, label) in [
            ("lint", "Run/Check"),
            ("lint", "_Divider"),
            ("lint", "R&D@x"),
            ("lint", "back\\slash"),
            ("my/plugin", "Run"),
        ] {
            let path = super::plugin_item_path(name, label);
            // Exactly three unescaped levels: Plugins / <name> / <label>.
            let mut levels = 1;
            let mut chars = path.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        chars.next();
                    }
                    '/' => levels += 1,
                    _ => {}
                }
            }
            assert_eq!(levels, 3, "{path:?} for {name:?} / {label:?}");
            let item = path.rsplit_once('/').map(|(_, i)| i).unwrap_or("");
            assert!(
                !item.starts_with('_'),
                "{path:?}: a leading '_' makes a divider"
            );
            let no_pairs = item.replace("&&", "").replace("@@", "");
            assert!(
                !no_pairs.contains('&') && !no_pairs.contains('@'),
                "{path:?}: an unescaped '&' or '@' changes what is drawn"
            );
        }
    }

    /// T0176: a plugin's shortcut is stored under `plugin:<name>:<action>`;
    /// with a ':' in the name, two plugins could share one ID ("a:b" with
    /// action "c", "a" with action "b:c"), so setting one's shortcut set
    /// the other's.
    #[test]
    fn plugin_command_ids_are_unambiguous() {
        use super::plugin_command_id;
        assert_ne!(plugin_command_id("a:b", "c"), plugin_command_id("a", "b:c"));
        assert_ne!(
            plugin_command_id("a%3Ab", "c"),
            plugin_command_id("a:b", "c")
        );
        // An ordinary name keeps its ID (saved overrides still apply).
        assert_eq!(
            plugin_command_id("python-lint", "lint"),
            "plugin:python-lint:lint"
        );
    }

    /// T0116 (a3's review): FLTK specials in a file name show as the name.
    #[test]
    fn recent_files_label_text_escapes_symbols_and_shortcuts() {
        assert_eq!(escape_label_text("notes@home.md"), "notes@@home.md");
        assert_eq!(escape_label_text("@types.ts"), "@@types.ts");
        assert_eq!(escape_label_text("R&D.md"), "R&&D.md");
        assert_eq!(escape_label_text("a/b\\c_d"), "a/b\\c_d");
    }

    #[test]
    fn recent_files_menu_item_escapes_paths_dividers_and_tabs() {
        assert_eq!(escape_menu_item("notes@home.md"), "notes@@home.md");
        assert_eq!(escape_menu_item("R&D.md"), "R&&D.md");
        assert_eq!(escape_menu_item("a/b"), "a\\/b");
        assert_eq!(escape_menu_item("a\\b.md"), "a\\\\b.md");
        assert_eq!(escape_menu_item("_draft.md"), "\\_draft.md");
        assert_eq!(escape_menu_item("x_y.md"), "x_y.md");
        assert_eq!(escape_menu_item("a\tb.md"), "a b.md");
        assert_eq!(escape_menu_item("notes — a/b"), "notes — a\\/b");
    }

    use super::*;

    /// T0073: every shortcut an official plugin declares binds without a
    /// clash against the core shortcuts, the way the Plugins menu binds it
    /// (`PluginShortcutBinder`: reserved core keys, then earlier items). The
    /// manifests are copies from the plugin repo
    /// (`tests/fixtures/official_plugins`); a clash there means the plugin
    /// ships a shortcut that never works and a warning on every start.
    #[test]
    fn plugin_shortcut_conflicts() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/official_plugins");
        let mut dirs: Vec<_> = std::fs::read_dir(&root)
            .expect("fixtures dir")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.join("plugin.toml").is_file())
            .collect();
        dirs.sort();
        assert!(dirs.len() >= 5, "official manifests missing: {dirs:?}");

        // Who holds a key: the core command, else an earlier plugin item.
        let mut holders: std::collections::HashMap<String, String> =
            builtin_shortcut_defaults(true)
                .chain(builtin_shortcut_defaults(false))
                .map(|(id, sc)| (normalize_shortcut(sc), id.to_string()))
                .collect();
        let registry = ShortcutRegistry::default();
        let mut binder = PluginShortcutBinder::new();
        let mut failures = Vec::new();
        for dir in &dirs {
            let content = std::fs::read_to_string(dir.join("plugin.toml")).unwrap();
            let meta = crate::app::plugins::loader::parse_plugin_toml_content(&content)
                .unwrap_or_else(|| panic!("{dir:?}: unparsable plugin.toml"));
            for item in &meta.menu_items {
                let path = format!("{}/{}", meta.name, item.label);
                match binder.bind(&registry, &meta.name, item) {
                    PluginItemShortcut::Unbound => {}
                    PluginItemShortcut::Bound(_, normalized) => {
                        holders.insert(normalized, path);
                    }
                    PluginItemShortcut::Conflict(sc) => {
                        let holder = holders
                            .get(&normalize_shortcut(&sc))
                            .map_or("a reserved core shortcut", String::as_str);
                        failures.push(format!("{path} ({sc}) clashes with {holder}"));
                    }
                    PluginItemShortcut::Invalid(sc) => {
                        failures.push(format!("{path}: invalid shortcut '{sc}'"));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    /// T0073: the plugin binder keeps plugins off the core keys through
    /// `RESERVED_SHORTCUTS`, a list kept by hand next to `BUILTIN_SHORTCUTS`.
    /// A core default missing there would let a plugin take it silently.
    #[test]
    fn builtin_shortcuts_are_reserved() {
        let missing: Vec<_> = builtin_shortcut_defaults(true)
            .chain(builtin_shortcut_defaults(false))
            .filter(|(_, sc)| !RESERVED_SHORTCUTS.contains(&normalize_shortcut(sc).as_str()))
            .collect();
        assert!(missing.is_empty(), "not reserved: {missing:?}");
    }

    #[test]
    fn test_parse_shortcut_ctrl_key() {
        let sc = parse_shortcut("Ctrl+P").unwrap();
        assert_eq!(sc, Shortcut::Ctrl | 'p');
    }

    #[test]
    fn test_parse_shortcut_ctrl_shift_key() {
        let sc = parse_shortcut("Ctrl+Shift+P").unwrap();
        assert_eq!(sc, Shortcut::Ctrl | Shortcut::Shift | 'p');
    }

    #[test]
    fn test_parse_shortcut_alt_key() {
        let sc = parse_shortcut("Alt+F").unwrap();
        assert_eq!(sc, Shortcut::Alt | 'f');
    }

    #[test]
    fn test_parse_shortcut_function_key() {
        let sc = parse_shortcut("Ctrl+F5").unwrap();
        assert_eq!(sc, Shortcut::Ctrl | Key::F5);
    }

    #[test]
    fn test_parse_shortcut_case_insensitive() {
        let sc1 = parse_shortcut("ctrl+shift+p").unwrap();
        let sc2 = parse_shortcut("CTRL+SHIFT+P").unwrap();
        assert_eq!(sc1, sc2);
    }

    #[test]
    fn test_parse_shortcut_empty() {
        assert!(parse_shortcut("").is_none());
    }

    #[test]
    fn test_parse_shortcut_no_key() {
        assert!(parse_shortcut("Ctrl+Shift").is_none());
    }

    #[test]
    fn test_parse_shortcut_invalid_key() {
        assert!(parse_shortcut("Ctrl+!!!").is_none());
    }

    fn entries(tabs_enabled: bool) -> Vec<MenuEntry> {
        builtin_menu_entries(&AppSettings::default(), false, tabs_enabled)
    }

    #[test]
    fn every_builtin_shortcut_names_exactly_one_menu_item() {
        // A typo in either the table or the menu path would orphan the
        // shortcut (it silently never fires); catch it here.
        for tabs_enabled in [true, false] {
            let entries = entries(tabs_enabled);
            for (id, _) in builtin_shortcut_defaults(tabs_enabled) {
                let hits = entries.iter().filter(|e| e.path == id).count();
                assert_eq!(
                    hits, 1,
                    "shortcut id {id:?} matches {hits} menu items (tabs_enabled={tabs_enabled})"
                );
            }
        }
    }

    /// T0231: the fixed shortcuts name menu items too, and none that has a
    /// shortcut of its own.
    #[test]
    fn every_fixed_shortcut_names_a_menu_item() {
        let entries = entries(true);
        for (path, _) in FIXED_SHORTCUTS {
            assert!(entries.iter().any(|e| e.path == *path), "{path}");
            assert!(!BUILTIN_SHORTCUTS.iter().any(|(id, _)| id == path));
        }
        assert_eq!(FIXED_SHORTCUTS.len(), ReadingOrder::ALL.len());
    }

    #[test]
    fn every_builtin_table_row_is_reachable_with_tabs() {
        // With tabs on, every row of the raw table must be in the menu.
        let entries = entries(true);
        for &(id, _) in BUILTIN_SHORTCUTS {
            assert!(
                entries.iter().any(|e| e.path == id),
                "BUILTIN_SHORTCUTS row {id:?} has no menu item"
            );
        }
    }

    #[test]
    fn builtin_menu_paths_are_unique() {
        for tabs_enabled in [true, false] {
            let mut seen = HashSet::new();
            for e in entries(tabs_enabled) {
                assert!(
                    seen.insert(e.path.clone()),
                    "duplicate menu path {:?}",
                    e.path
                );
            }
        }
    }

    #[test]
    fn builtin_shortcut_ids_and_defaults_are_unique() {
        for tabs_enabled in [true, false] {
            let mut ids = HashSet::new();
            let mut keys = HashSet::new();
            for (id, default) in builtin_shortcut_defaults(tabs_enabled) {
                assert!(ids.insert(id), "duplicate shortcut id {id:?}");
                assert!(
                    keys.insert(normalize_shortcut(default)),
                    "default {default:?} of {id:?} is already bound (tabs_enabled={tabs_enabled})"
                );
            }
        }
    }

    #[test]
    fn builtin_defaults_parse_and_are_reserved_from_plugins() {
        // Plugins may not take a built-in default; RESERVED_SHORTCUTS must
        // cover every one of them in both tab modes.
        for tabs_enabled in [true, false] {
            for (id, default) in builtin_shortcut_defaults(tabs_enabled) {
                assert!(
                    is_valid_shortcut(default),
                    "{id:?} default {default:?} does not parse"
                );
                let normalized = normalize_shortcut(default);
                assert!(
                    RESERVED_SHORTCUTS.contains(&normalized.as_str()),
                    "{id:?} default {default:?} is not in RESERVED_SHORTCUTS"
                );
            }
        }
    }

    #[test]
    fn tab_mode_rules_for_builtin_defaults() {
        let with_tabs: Vec<_> = builtin_shortcut_defaults(true).collect();
        let without_tabs: Vec<_> = builtin_shortcut_defaults(false).collect();

        assert_eq!(with_tabs.len(), BUILTIN_SHORTCUTS.len());
        assert!(with_tabs.contains(&("File/New", "Ctrl+T")));
        assert!(with_tabs.contains(&("File/Close Tab", "Ctrl+W")));

        assert!(without_tabs.contains(&("File/New", "Ctrl+N")));
        for id in TAB_ONLY_COMMANDS {
            assert!(
                without_tabs.iter().all(|(i, _)| i != id),
                "{id:?} kept without tabs"
            );
            assert!(
                entries(false).iter().all(|e| e.path != *id),
                "{id:?} in menu without tabs"
            );
        }
    }

    #[test]
    fn run_all_checks_default_matches_settings_default() {
        // `AppState` mirrors this shortcut into `run_all_checks_shortcut`;
        // the table and the settings default must agree.
        let default = builtin_shortcut_defaults(true)
            .find(|&(id, _)| id == "Plugins/General/Run All Checks")
            .map(|(_, d)| d);
        assert_eq!(
            default,
            Some(AppSettings::default().run_all_checks_shortcut.as_str())
        );
    }

    #[test]
    fn registry_override_applies_to_a_builtin_menu_id() {
        // The registry keys built-ins by menu path; an override stored under a
        // table id must win over the table default.
        let mut registry = ShortcutRegistry::default();
        registry.set_override(
            "File/Save".to_string(),
            crate::app::domain::settings::ShortcutOverride {
                shortcut: "Ctrl+Shift+P".to_string(),
                enabled: true,
            },
        );
        assert_eq!(
            resolve_shortcut(&registry, "File/Save", "Ctrl+S"),
            Shortcut::Ctrl | Shortcut::Shift | 'p'
        );
        assert_eq!(
            resolve_shortcut(&registry, "File/Open...", "Ctrl+O"),
            Shortcut::Ctrl | 'o'
        );
    }

    #[test]
    fn toggle_entries_reflect_settings() {
        let settings = AppSettings {
            line_numbers_enabled: true,
            word_wrap_enabled: false,
            ..AppSettings::default()
        };
        let entries = builtin_menu_entries(&settings, true, true);
        let flag = |path: &str| entries.iter().find(|e| e.path == path).map(|e| e.flag);
        assert_eq!(
            flag("View/Toggle Line Numbers"),
            Some(MenuFlag::Toggle | MenuFlag::Value)
        );
        assert_eq!(flag("View/Toggle Word Wrap"), Some(MenuFlag::Toggle));
        assert_eq!(
            flag("View/Toggle Dark Mode"),
            Some(MenuFlag::Toggle | MenuFlag::Value)
        );
        assert_eq!(flag("File/Save"), Some(MenuFlag::Normal));
    }

    fn no_plugins() -> Vec<(&'static str, &'static [PluginMenuItem])> {
        Vec::new()
    }

    fn command(normalized: &str, registry: &ShortcutRegistry, tabs: bool) -> Option<String> {
        command_for_shortcut(normalized, registry, tabs, no_plugins())
    }

    #[test]
    fn command_for_shortcut_finds_builtin_defaults() {
        let reg = ShortcutRegistry::default();
        assert_eq!(
            command("ctrl+m", &reg, true).as_deref(),
            Some("View/Preview in Browser")
        );
        assert_eq!(command("ctrl+z", &reg, true).as_deref(), Some("Edit/Undo"));
        assert_eq!(
            command("ctrl+shift+z", &reg, true).as_deref(),
            Some("Edit/Redo")
        );
        assert_eq!(
            command("ctrl+a", &reg, true).as_deref(),
            Some("Edit/Select All")
        );
        assert_eq!(
            command("ctrl+shift+l", &reg, true).as_deref(),
            Some("Plugins/General/Run All Checks")
        );
        assert_eq!(command("ctrl+e", &reg, true), None);
    }

    #[test]
    fn command_for_shortcut_follows_tab_mode() {
        let reg = ShortcutRegistry::default();
        assert_eq!(
            command("ctrl+w", &reg, true).as_deref(),
            Some("File/Close Tab")
        );
        assert_eq!(command("ctrl+w", &reg, false), None);
        assert_eq!(command("ctrl+t", &reg, true).as_deref(), Some("File/New"));
        assert_eq!(command("ctrl+n", &reg, false).as_deref(), Some("File/New"));
        assert_eq!(command("ctrl+t", &reg, false), None);
    }

    #[test]
    fn command_for_shortcut_follows_user_overrides() {
        use crate::app::domain::settings::ShortcutOverride;
        let mut reg = ShortcutRegistry::default();
        reg.set_override(
            "Edit/Undo".to_string(),
            ShortcutOverride {
                shortcut: "Ctrl+U".to_string(),
                enabled: true,
            },
        );
        reg.set_override(
            "View/Preview in Browser".to_string(),
            ShortcutOverride {
                shortcut: String::new(), // unbound
                enabled: true,
            },
        );
        assert_eq!(command("ctrl+u", &reg, true).as_deref(), Some("Edit/Undo"));
        assert_eq!(command("ctrl+z", &reg, true), None);
        assert_eq!(command("ctrl+m", &reg, true), None);
    }

    #[test]
    fn command_for_shortcut_finds_plugin_menu_items() {
        let item = |label: &str, action: &str, shortcut: &str| PluginMenuItem {
            label: label.to_string(),
            action: action.to_string(),
            shortcut: Some(shortcut.to_string()),
        };
        let lint = vec![
            item("Run Lint", "lint", "Ctrl+Shift+P"),
            // Reserved for a built-in: the plugins menu does not bind it.
            item("Steal Undo", "steal", "Ctrl+Z"),
        ];
        let other = vec![item("Also P", "p", "Ctrl+Shift+P")]; // taken by lint
        let plugins = vec![
            ("python-lint", lint.as_slice()),
            ("other-tool", other.as_slice()),
        ];
        let reg = ShortcutRegistry::default();

        assert_eq!(
            command_for_shortcut("ctrl+shift+p", &reg, true, plugins.clone()).as_deref(),
            Some("Plugins/Python Lint/Run Lint")
        );
        assert_eq!(
            command_for_shortcut("ctrl+z", &reg, true, plugins.clone()).as_deref(),
            Some("Edit/Undo")
        );

        // A user override on the plugin command moves it.
        let mut reg = ShortcutRegistry::default();
        reg.set_override(
            plugin_command_id("python-lint", "lint"),
            crate::app::domain::settings::ShortcutOverride {
                shortcut: "Ctrl+Shift+K".to_string(),
                enabled: true,
            },
        );
        assert_eq!(
            command_for_shortcut("ctrl+shift+k", &reg, true, plugins.clone()).as_deref(),
            Some("Plugins/Python Lint/Run Lint")
        );
        // ...which frees Ctrl+Shift+P for the next plugin, as in the menu.
        assert_eq!(
            command_for_shortcut("ctrl+shift+p", &reg, true, plugins).as_deref(),
            Some("Plugins/Other Tool/Also P")
        );
    }

    #[test]
    fn test_normalize_shortcut() {
        assert_eq!(normalize_shortcut("Ctrl+Shift+P"), "ctrl+shift+p");
        assert_eq!(normalize_shortcut("Shift+Ctrl+P"), "ctrl+shift+p");
        assert_eq!(normalize_shortcut("CTRL+p"), "ctrl+p");
    }
}
