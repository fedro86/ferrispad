use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::app::infrastructure::error::AppError;
use crate::app::services::session::SessionRestore;
use crate::app::services::updater::UpdateChannel;

/// Per-plugin permission approvals stored in settings.
/// Tracks which commands the user has approved or denied for each plugin.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)] // missing keys take `Default` (T0100)
pub struct PluginApprovals {
    /// Commands the user has approved for this plugin
    pub approved_commands: Vec<String>,
    /// Commands the user has explicitly denied
    pub denied_commands: Vec<String>,
}

/// A shortcut override entry stored in settings.
/// Used by the centralized ShortcutRegistry to override default shortcuts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)] // missing keys take `Default` (T0100)
pub struct ShortcutOverride {
    /// Normalized shortcut string (e.g., "Ctrl+Shift+S"), empty = unbound
    pub shortcut: String,
    /// Whether this shortcut is enabled
    pub enabled: bool,
}

/// Unbound and enabled. Hand-written: a derived `Default` would make
/// `enabled` false, unlike an entry that just omits the key.
impl Default for ShortcutOverride {
    fn default() -> Self {
        Self {
            shortcut: String::new(),
            enabled: true,
        }
    }
}

/// Read `shortcut_overrides`, dropping malformed entries (T0100). An entry
/// without a "shortcut" key would otherwise parse as "" = unbound and
/// silently remove a working shortcut; it is ignored instead, so the
/// built-in shortcut stays. Explicit unbinding is `"shortcut": ""`.
fn deserialize_shortcut_overrides<'de, D>(
    deserializer: D,
) -> Result<HashMap<String, ShortcutOverride>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = HashMap::<String, serde_json::Value>::deserialize(deserializer)?;
    Ok(raw
        .into_iter()
        .filter_map(|(id, value)| {
            if value.get("shortcut").is_none() {
                eprintln!("[settings] Ignoring the override for \"{id}\": no \"shortcut\" key.");
                return None;
            }
            match serde_json::from_value::<ShortcutOverride>(value) {
                Ok(ovr) => Some((id, ovr)),
                Err(e) => {
                    eprintln!("[settings] Ignoring the override for \"{id}\": {e}.");
                    None
                }
            }
        })
        .collect())
}

/// Per-plugin configuration (stored in settings.json)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)] // missing keys take `Default` (T0100)
pub struct PluginConfig {
    /// Plugin-specific parameters as key-value pairs
    /// e.g., {"max_line_length": "120", "ignore_rules": "E501,W503"}
    pub params: HashMap<String, String>,
}

/// Position of a tree panel (used by plugins like file-explorer)
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum TreePanelPosition {
    #[default]
    Left,
    Right,
    Bottom,
}

impl TreePanelPosition {
    /// Parse from a plugin config string value
    pub fn from_config_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "right" => Self::Right,
            "bottom" => Self::Bottom,
            _ => Self::Left,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ThemeMode {
    Light,
    Dark,
    SystemDefault,
}

impl ThemeMode {
    /// Whether this mode renders dark. `detect` (the desktop query, which may
    /// spawn `gdbus`/`gsettings` and wait up to the portal timeout) runs only
    /// for `SystemDefault`, and at most once.
    pub fn resolve_dark(self, detect: impl FnOnce() -> bool) -> bool {
        match self {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::SystemDefault => detect(),
        }
    }
}

/// Returns true for the three built-in font names that FerrisPad has shipped historically.
/// Used to decide whether the system font catalog must be eagerly loaded on Windows
/// before the saved font name can be resolved at startup.
pub fn is_legacy_font_name(name: &str) -> bool {
    matches!(name, "Courier" | "ScreenBold" | "HelveticaMono")
}

/// Resolve a font name string to an FLTK `Font` handle. Legacy enum tags
/// (`Courier`, `ScreenBold`, `HelveticaMono`) map to their original FLTK constants;
/// any other string is looked up via `Font::by_name`, which falls back to Helvetica
/// when the name is not present in the FLTK fonts table.
pub fn resolve_font(name: &str) -> fltk::enums::Font {
    use fltk::enums::Font;
    match name {
        "Courier" => Font::Courier,
        "ScreenBold" => Font::ScreenBold,
        "HelveticaMono" => Font::Screen,
        other => Font::by_name(other),
    }
}

/// Available syntax highlighting themes from syntect
/// Each theme has a display name and the internal syntect theme key
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SyntaxTheme {
    #[default]
    Base16OceanDark,
    Base16OceanLight,
    Base16EightiesDark,
    Base16MochaDark,
    SolarizedDark,
    SolarizedLight,
    InspiredGitHub,
}

impl SyntaxTheme {
    /// Get the syntect theme key for this theme
    pub fn theme_key(&self) -> &'static str {
        match self {
            Self::Base16OceanDark => "base16-ocean.dark",
            Self::Base16OceanLight => "base16-ocean.light",
            Self::Base16EightiesDark => "base16-eighties.dark",
            Self::Base16MochaDark => "base16-mocha.dark",
            Self::SolarizedDark => "Solarized (dark)",
            Self::SolarizedLight => "Solarized (light)",
            Self::InspiredGitHub => "InspiredGitHub",
        }
    }

    /// Get the display name for this theme
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Base16OceanDark => "Base16 Ocean Dark",
            Self::Base16OceanLight => "Base16 Ocean Light",
            Self::Base16EightiesDark => "Base16 Eighties Dark",
            Self::Base16MochaDark => "Base16 Mocha Dark",
            Self::SolarizedDark => "Solarized Dark",
            Self::SolarizedLight => "Solarized Light",
            Self::InspiredGitHub => "Inspired GitHub",
        }
    }

    /// Get the background color RGB for this theme (hardcoded from syntect defaults).
    pub fn background(&self) -> (u8, u8, u8) {
        match self {
            Self::Base16OceanDark => (43, 48, 59),
            Self::Base16OceanLight => (239, 241, 245),
            Self::Base16EightiesDark => (45, 45, 45),
            Self::Base16MochaDark => (59, 50, 40),
            Self::SolarizedDark => (0, 43, 54),
            Self::SolarizedLight => (253, 246, 227),
            Self::InspiredGitHub => (255, 255, 255),
        }
    }

    /// Get the foreground color RGB for this theme (hardcoded from syntect defaults).
    pub fn foreground(&self) -> (u8, u8, u8) {
        match self {
            Self::Base16OceanDark => (192, 197, 206),
            Self::Base16OceanLight => (79, 91, 102),
            Self::Base16EightiesDark => (211, 208, 200),
            Self::Base16MochaDark => (208, 200, 198),
            Self::SolarizedDark => (131, 148, 150),
            Self::SolarizedLight => (101, 123, 131),
            Self::InspiredGitHub => (50, 50, 50),
        }
    }

    /// Get all available themes
    pub fn all() -> &'static [SyntaxTheme] {
        &[
            Self::Base16OceanDark,
            Self::Base16OceanLight,
            Self::Base16EightiesDark,
            Self::Base16MochaDark,
            Self::SolarizedDark,
            Self::SolarizedLight,
            Self::InspiredGitHub,
        ]
    }

    /// The name this theme is stored under in `settings.json` (its serde
    /// variant name, e.g. `"SolarizedDark"`).
    pub fn setting_name(&self) -> &'static str {
        match self {
            Self::Base16OceanDark => "Base16OceanDark",
            Self::Base16OceanLight => "Base16OceanLight",
            Self::Base16EightiesDark => "Base16EightiesDark",
            Self::Base16MochaDark => "Base16MochaDark",
            Self::SolarizedDark => "SolarizedDark",
            Self::SolarizedLight => "SolarizedLight",
            Self::InspiredGitHub => "InspiredGitHub",
        }
    }

    /// The built-in theme stored as `name` in `settings.json`, if any.
    pub fn from_setting_name(name: &str) -> Option<Self> {
        Self::all()
            .iter()
            .copied()
            .find(|t| t.setting_name() == name)
    }
}

/// The font sizes FerrisPad renders, in points. The Settings and font
/// picker fields commit within it (T0145).
pub const FONT_SIZE_RANGE: std::ops::RangeInclusive<u32> = 6..=96;

/// Prefix of a custom-theme reference in `settings.json`: `"custom:<id>"`.
pub const CUSTOM_THEME_PREFIX: &str = "custom:";

/// Longest custom-theme id body (the part after `t-`), in bytes.
pub const CUSTOM_THEME_ID_MAX_LEN: usize = 64;

/// Whether `id` is a well-formed custom-theme id: `t-` followed by 1 to 64 of
/// `[a-z0-9-]`. Ids are file names (`themes/<id>.json`), so this alone rules
/// out `/`, `\`, `..`, empty names and Windows reserved names (`CON`, ...).
pub fn is_valid_custom_theme_id(id: &str) -> bool {
    let Some(body) = id.strip_prefix("t-") else {
        return false;
    };
    (1..=CUSTOM_THEME_ID_MAX_LEN).contains(&body.len())
        && body
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A light/dark syntax-theme slot: a built-in theme or a custom one (T0079).
///
/// Stored in `settings.json` as the built-in's variant name (`"SolarizedDark"`,
/// unchanged from before custom themes existed) or as `"custom:<id>"`. Read
/// back leniently, per slot (see `lenient_theme_ref`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeRef {
    Builtin(SyntaxTheme),
    Custom(String),
}

impl ThemeRef {
    /// Parse a stored slot value. `None` for anything that is neither a
    /// built-in name nor `custom:` followed by a valid id.
    pub fn parse(value: &str) -> Option<Self> {
        match value.strip_prefix(CUSTOM_THEME_PREFIX) {
            Some(id) => is_valid_custom_theme_id(id).then(|| Self::Custom(id.to_string())),
            None => SyntaxTheme::from_setting_name(value).map(Self::Builtin),
        }
    }

    /// The value stored in `settings.json` for this slot.
    pub fn setting_value(&self) -> String {
        match self {
            Self::Builtin(theme) => theme.setting_name().to_string(),
            Self::Custom(id) => format!("{CUSTOM_THEME_PREFIX}{id}"),
        }
    }

    /// The key this theme has in the syntect `ThemeSet`.
    pub fn theme_key(&self) -> String {
        match self {
            Self::Builtin(theme) => theme.theme_key().to_string(),
            Self::Custom(_) => self.setting_value(),
        }
    }
}

impl From<SyntaxTheme> for ThemeRef {
    fn from(theme: SyntaxTheme) -> Self {
        Self::Builtin(theme)
    }
}

impl Serialize for ThemeRef {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.setting_value())
    }
}

/// Deserialize a theme slot without ever failing: a value that is not a
/// valid reference (wrong type, unknown name, malformed `custom:` id) becomes
/// `default` with a warning, so one bad slot never rejects the whole
/// `settings.json`. A reference to a custom theme that is merely missing is
/// kept here and falls back when the theme is applied.
fn lenient_theme_ref<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
    default: SyntaxTheme,
    slot: &str,
) -> Result<ThemeRef, D::Error> {
    // Buffers any JSON value, so the only error left is malformed JSON.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Text(String),
        Other(serde::de::IgnoredAny),
    }
    let parsed = match Raw::deserialize(deserializer)? {
        Raw::Text(value) => ThemeRef::parse(&value),
        Raw::Other(_) => None,
    };
    Ok(parsed.unwrap_or_else(|| {
        eprintln!(
            "[settings] invalid {slot}, using '{}'",
            default.display_name()
        );
        default.into()
    }))
}

fn de_syntax_theme_light<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ThemeRef, D::Error> {
    lenient_theme_ref(d, DEFAULT_SYNTAX_THEME_LIGHT, "syntax_theme_light")
}

fn de_syntax_theme_dark<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ThemeRef, D::Error> {
    lenient_theme_ref(d, DEFAULT_SYNTAX_THEME_DARK, "syntax_theme_dark")
}

/// The main window's last *normal* (un-maximized) rect, in FLTK units, plus
/// whether it was maximized. `x`/`y` are the client-area origin, as FLTK
/// reports them. Hand-editable, so always validated before use (see
/// `services::window_geometry`).
///
/// Deliberately strict (T0100): no container default, since a geometry
/// without its coordinates is meaningless. A partial object is dropped by
/// the lenient `window` deserializer. Only `maximized` may be missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// One rule for missing keys (T0100): every key absent from settings.json takes
// its `AppSettings::default()` value. No field-level `default`: a bare
// `#[serde(default)]` on a field means the field TYPE's default (false for a
// bool), which is how `tabs_enabled` came to disagree with `Default`.
#[serde(default)]
pub struct AppSettings {
    pub line_numbers_enabled: bool,

    pub word_wrap_enabled: bool,

    pub highlighting_enabled: bool,

    pub theme_mode: ThemeMode,

    pub font: String,

    pub font_size: u32,

    pub auto_check_updates: bool,

    pub update_channel: UpdateChannel,

    pub last_update_check: i64,

    pub skipped_versions: Vec<String>,

    pub tabs_enabled: bool,

    pub session_restore: SessionRestore,

    pub preview_enabled: bool,

    /// Syntax theme for light mode
    #[serde(deserialize_with = "de_syntax_theme_light")]
    pub syntax_theme_light: ThemeRef,

    /// Syntax theme for dark mode
    #[serde(deserialize_with = "de_syntax_theme_dark")]
    pub syntax_theme_dark: ThemeRef,

    /// Tab size in spaces (default 4)
    pub tab_size: u32,

    /// Insert spaces instead of tab characters (default false)
    pub use_spaces: bool,

    /// Whether the plugin system is enabled
    pub plugins_enabled: bool,

    /// Names of explicitly disabled plugins
    pub disabled_plugins: Vec<String>,

    /// Per-plugin permission approvals (plugin_name -> approvals)
    pub plugin_approvals: HashMap<String, PluginApprovals>,

    /// Whether to automatically check for plugin updates
    pub auto_check_plugin_updates: bool,

    /// Timestamp of last plugin update check (UNIX timestamp)
    pub last_plugin_update_check: i64,

    /// Names of plugins to include in "Run All Checks" (empty = all enabled plugins)
    pub run_all_checks_plugins: Vec<String>,

    /// Shortcut for "Run All Checks" command (default: "Ctrl+Shift+L")
    pub run_all_checks_shortcut: String,

    /// Per-plugin configuration (plugin_name -> config)
    pub plugin_configs: HashMap<String, PluginConfig>,

    /// Centralized shortcut overrides (command_id -> override)
    /// Keys: "File/Save" for built-ins, "plugin:name:action" for plugins
    #[serde(deserialize_with = "deserialize_shortcut_overrides")]
    pub shortcut_overrides: HashMap<String, ShortcutOverride>,

    /// File size (MB) above which a warning is shown before loading (default 50)
    pub large_file_warning_mb: u32,

    /// File size (MB) above which editing is blocked — read-only/tail only (default 150)
    pub max_editable_size_mb: u32,

    /// Main window geometry saved on a confirmed close (`None` = 640×480).
    /// Deserialized leniently: a malformed object is dropped on its own
    /// instead of failing the whole file (which would reset every setting).
    #[serde(
        deserialize_with = "deserialize_lenient_geometry",
        skip_serializing_if = "Option::is_none"
    )]
    pub window: Option<WindowGeometry>,

    /// Highlight the line holding the cursor (T0081). On by default, also
    /// for an older settings.json without the field.
    pub highlight_current_line: bool,

    /// Files launched from outside a terminal open as tabs in the FerrisPad
    /// already running (T0134). Off: every launch opens its own window and
    /// no instance listens for others (T0135). On by default, also for an
    /// older settings.json without the field.
    pub open_in_running_window: bool,

    /// The tab bar's text size in points (T0147): titles, the close mark,
    /// the "+" and the group pills, with the whole bar scaled from it.
    /// Clamped to `TAB_FONT_SIZE_RANGE` where it is used.
    pub tab_font_size: u32,

    /// How this run read `settings.json` (T0144), which decides what may
    /// write it back. Never written to the file.
    #[serde(skip)]
    pub file_state: FileState,
}

/// How this run read `settings.json` (T0144).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FileState {
    /// Read as it is, or created: every save writes.
    #[default]
    Ok,
    /// Read with bytes that are not UTF-8 replaced by U+FFFD: the settings
    /// in memory are the user's own, so a save from a user action writes
    /// them (only the damaged value changes, to U+FFFD). Automatic saves do
    /// not.
    Lossy,
    /// Not read at all (no permission, a directory, an I/O error), with the
    /// error: the settings in memory are the defaults. Saves keep their
    /// change for this session only; the Settings dialog's Save asks first.
    Unreadable(String),
}

/// The tab bar's text size when the setting is absent (T0147; the user,
/// 2026-11-30: default 13, range 10–20).
pub const DEFAULT_TAB_FONT_SIZE: u32 = 13;
/// The text sizes the tab bar accepts (T0147): below 10 the titles are too
/// small to read.
pub const TAB_FONT_SIZE_RANGE: std::ops::RangeInclusive<u32> = 10..=20;

/// Anything but a well-formed `window` object (wrong types, out-of-range
/// numbers, missing fields, `null`, an array) yields `None`; the rest of the
/// settings still load.
fn deserialize_lenient_geometry<'de, D>(deserializer: D) -> Result<Option<WindowGeometry>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    if !value.is_object() {
        return Ok(None);
    }
    Ok(serde_json::from_value(value).ok())
}

/// Write `contents` to `path` atomically: a temp file in the same directory,
/// flushed to disk, then renamed over the target. A crash mid-write leaves
/// either the old file or the new one, never a truncated one.
///
/// A symlinked `settings.json` (dotfiles repo, stow, home-manager) is
/// followed: the temp file is renamed onto the link's *target*, so the link
/// survives. The existing file's permissions are carried over.
fn write_atomic(path: &Path, contents: &[u8]) -> Result<(), AppError> {
    // canonicalize() fails when the file does not exist yet: write `path`.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = target.parent().unwrap_or_else(|| Path::new("."));
    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "settings.json".to_string());
    // The pid keeps two instances closing at once from sharing a temp file.
    let tmp = dir.join(format!(".{}.{}.tmp", file_name, std::process::id()));
    let permissions = fs::metadata(&target).ok().map(|m| m.permissions());

    let result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, &target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(AppError::from)
}

/// Give a replaced settings file the owner's read and write rights only
/// (T0144): the atomic write keeps the old file's mode, which may be one
/// that made it unreadable.
fn make_readable(path: &Path) -> Result<(), AppError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn default_line_numbers() -> bool {
    true
}

fn default_word_wrap() -> bool {
    true
}

fn default_highlighting() -> bool {
    true
}

fn default_theme_mode() -> ThemeMode {
    ThemeMode::SystemDefault
}

fn default_font() -> String {
    "Courier".to_string()
}

fn default_font_size() -> u32 {
    16 // Medium size
}

fn default_auto_check_updates() -> bool {
    true
}

fn default_update_channel() -> UpdateChannel {
    UpdateChannel::Stable
}

/// The light-mode slot's default (and fallback) built-in theme.
pub const DEFAULT_SYNTAX_THEME_LIGHT: SyntaxTheme = SyntaxTheme::Base16OceanLight;
/// The dark-mode slot's default (and fallback) built-in theme.
pub const DEFAULT_SYNTAX_THEME_DARK: SyntaxTheme = SyntaxTheme::Base16OceanDark;

/// The default built-in theme of the light (`is_dark == false`) or dark slot.
pub fn default_syntax_theme(is_dark: bool) -> SyntaxTheme {
    if is_dark {
        DEFAULT_SYNTAX_THEME_DARK
    } else {
        DEFAULT_SYNTAX_THEME_LIGHT
    }
}

fn default_syntax_theme_light() -> ThemeRef {
    DEFAULT_SYNTAX_THEME_LIGHT.into()
}

fn default_syntax_theme_dark() -> ThemeRef {
    DEFAULT_SYNTAX_THEME_DARK.into()
}

fn default_tab_size() -> u32 {
    4
}

fn default_plugins_enabled() -> bool {
    true
}

fn default_auto_check_plugin_updates() -> bool {
    true
}

fn default_run_all_checks_shortcut() -> String {
    "Ctrl+Shift+L".to_string()
}

fn default_large_file_warning_mb() -> u32 {
    50
}

fn default_max_editable_size_mb() -> u32 {
    150
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            line_numbers_enabled: default_line_numbers(),
            word_wrap_enabled: default_word_wrap(),
            highlighting_enabled: default_highlighting(),
            theme_mode: default_theme_mode(),
            font: default_font(),
            font_size: default_font_size(),
            auto_check_updates: default_auto_check_updates(),
            update_channel: default_update_channel(),
            last_update_check: 0,
            skipped_versions: Vec::new(),
            tabs_enabled: true,
            session_restore: SessionRestore::Off,
            preview_enabled: false,
            syntax_theme_light: default_syntax_theme_light(),
            syntax_theme_dark: default_syntax_theme_dark(),
            tab_size: default_tab_size(),
            use_spaces: false,
            plugins_enabled: default_plugins_enabled(),
            disabled_plugins: Vec::new(),
            plugin_approvals: HashMap::new(),
            auto_check_plugin_updates: default_auto_check_plugin_updates(),
            last_plugin_update_check: 0,
            run_all_checks_plugins: Vec::new(),
            run_all_checks_shortcut: default_run_all_checks_shortcut(),
            plugin_configs: HashMap::new(),
            shortcut_overrides: HashMap::new(),
            large_file_warning_mb: default_large_file_warning_mb(),
            max_editable_size_mb: default_max_editable_size_mb(),
            window: None,
            highlight_current_line: true,
            open_in_running_window: true,
            tab_font_size: DEFAULT_TAB_FONT_SIZE,
            file_state: FileState::Ok,
        }
    }
}

impl AppSettings {
    /// Resolve the saved font name to an FLTK `Font` handle.
    /// Legacy tags resolve to built-in fonts; arbitrary system font names go through
    /// `Font::by_name`, which falls back to Helvetica when missing.
    pub fn current_font(&self) -> fltk::enums::Font {
        resolve_font(&self.font)
    }

    /// Font size clamped to the renderable range `[6, 96]`. Defends against
    /// hand-edited `settings.json` (or stale settings from older builds with
    /// different limits) that would otherwise leave the editor unreadable
    /// until the user explicitly picks a new size.
    pub fn font_size_clamped(&self) -> i32 {
        self.font_size
            .clamp(*FONT_SIZE_RANGE.start(), *FONT_SIZE_RANGE.end()) as i32
    }

    /// Get the syntax theme for the current mode
    pub fn current_syntax_theme(&self, is_dark: bool) -> ThemeRef {
        if is_dark {
            self.syntax_theme_dark.clone()
        } else {
            self.syntax_theme_light.clone()
        }
    }

    /// Load settings from disk, or create default if not exists
    pub fn load() -> Self {
        Self::load_from(&Self::get_config_path())
    }

    /// Load settings from `path`. Only a missing file gets the defaults
    /// written there (T0144); nothing else ever writes the file on load:
    /// - a file that does not parse is salvaged key by key (T0100);
    /// - bytes that are not UTF-8 are read with each invalid sequence
    ///   replaced by U+FFFD, so every readable setting is kept;
    /// - any other read error (no permission, a directory, an I/O error)
    ///   yields the defaults for this run only.
    ///
    /// The last two cases are marked in `file_state` (`Lossy`,
    /// `Unreadable`), which limits the saves that may write the file.
    pub fn load_from(path: &Path) -> Self {
        match fs::read(path) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(contents) => Self::from_json_or_default(&contents),
                Err(e) => {
                    eprintln!(
                        "[settings] {} is not valid UTF-8; read with the invalid bytes \
                         replaced. It is not saved over automatically.",
                        path.display()
                    );
                    let contents = String::from_utf8_lossy(e.as_bytes());
                    Self {
                        file_state: FileState::Lossy,
                        ..Self::from_json_or_default(&contents)
                    }
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let default = Self::default();
                // Write the defaults, so the next run finds a file.
                let _ = default.save_to(path);
                default
            }
            Err(e) => {
                eprintln!(
                    "[settings] cannot read {}: {e}. Using the defaults for this run; \
                     the file is left as it is.",
                    path.display()
                );
                Self {
                    file_state: FileState::Unreadable(e.to_string()),
                    ..Self::default()
                }
            }
        }
    }

    /// Parse `settings.json` contents. A file that does not parse at all
    /// yields the defaults (logged); individual fields such as the syntax
    /// theme slots fall back on their own without rejecting the rest.
    pub fn from_json_or_default(contents: &str) -> Self {
        serde_json::from_str(contents).unwrap_or_else(|e| Self::salvage(contents, &e))
    }

    /// `contents` did not parse as a whole (T0100): keep every key that is
    /// valid on its own, on top of the defaults, and drop (log) the rest, so
    /// one bad value never resets every other setting. Not JSON at all, or
    /// not an object: all defaults. Only runs on this error path.
    fn salvage(contents: &str, error: &serde_json::Error) -> Self {
        use serde_json::Value;
        let (Ok(Value::Object(user)), Ok(Value::Object(mut merged))) = (
            serde_json::from_str::<Value>(contents),
            serde_json::to_value(Self::default()),
        ) else {
            eprintln!("Failed to parse settings: {error}. Using defaults.");
            return Self::default();
        };
        for (key, value) in user {
            let previous = merged.insert(key.clone(), value);
            if serde_json::from_value::<Self>(Value::Object(merged.clone())).is_err() {
                eprintln!("[settings] Ignoring an invalid value for \"{key}\"; using the default.");
                match previous {
                    Some(previous) => merged.insert(key, previous),
                    None => merged.remove(&key),
                };
            }
        }
        serde_json::from_value(Value::Object(merged)).unwrap_or_default()
    }

    /// Save settings to disk after a user action: the Settings dialog, a
    /// menu, a plugin or a shortcut change. When this run could not read
    /// the file at all (`FileState::Unreadable`), the settings in memory are
    /// the defaults plus that one change: nothing is written, and the change
    /// holds for this session only. The Settings dialog's Save still writes,
    /// since it sets the state back to `Ok`.
    pub fn save(&self) -> Result<(), AppError> {
        self.save_user_to(&Self::get_config_path())
    }

    /// [`AppSettings::save`] to `path`.
    pub fn save_user_to(&self, path: &Path) -> Result<(), AppError> {
        if matches!(self.file_state, FileState::Unreadable(_)) {
            eprintln!("[settings] settings.json could not be read: change kept for this session");
            return Ok(());
        }
        self.save_to(path)
    }

    /// The Settings dialog's Save of these settings (the ones it shows) to
    /// the config file. See [`AppSettings::save_from_dialog_to`].
    pub fn save_from_dialog(
        self,
        confirm_replace: impl FnOnce(&str) -> bool,
    ) -> Result<Self, AppError> {
        self.save_from_dialog_to(&Self::get_config_path(), confirm_replace)
    }

    /// The Settings dialog's Save to `path`; returns the settings as they
    /// stand afterwards (T0144).
    ///
    /// When this run could not read the file (`Unreadable`), the dialog
    /// showed defaults, not the user's settings: `confirm_replace` is asked
    /// first, with the read error. No (keep for this session): nothing is
    /// written, and the state stays `Unreadable`. Yes (replace the file):
    /// the shown settings are written, the file is made readable again
    /// (`0600` on Unix: the write keeps the old mode, which may be `0000`),
    /// and the state becomes `Ok`. Otherwise the settings are written as
    /// before, and a lossy read becomes `Ok` once written back.
    pub fn save_from_dialog_to(
        mut self,
        path: &Path,
        confirm_replace: impl FnOnce(&str) -> bool,
    ) -> Result<Self, AppError> {
        let replacing = match &self.file_state {
            FileState::Unreadable(error) => {
                if !confirm_replace(error) {
                    return Ok(self);
                }
                true
            }
            FileState::Ok | FileState::Lossy => false,
        };
        self.file_state = FileState::Ok;
        self.save_to(path)?;
        if replacing {
            make_readable(path)?;
        }
        Ok(self)
    }

    /// A save nobody asked for, such as the time of a background update
    /// check (T0144). Written only when this run read `settings.json` as it
    /// is (`FileState::Ok`).
    pub fn save_automatic(&self) -> Result<(), AppError> {
        self.save_automatic_to(&Self::get_config_path())
    }

    /// [`AppSettings::save_automatic`] to `path`.
    pub fn save_automatic_to(&self, path: &Path) -> Result<(), AppError> {
        if self.file_state != FileState::Ok {
            return Ok(());
        }
        self.save_to(path)
    }

    /// Save settings to `path`.
    pub fn save_to(&self, path: &Path) -> Result<(), AppError> {
        // Ensure parent directory exists
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let json = serde_json::to_string_pretty(self)?;
        write_atomic(path, json.as_bytes())
    }

    /// Close-time save of the window geometry to the real config file.
    pub fn save_window_geometry(&self, geometry: WindowGeometry) -> Result<(), AppError> {
        self.save_window_geometry_to(&Self::get_config_path(), geometry)
    }

    /// Close-time save of the window geometry to `path`.
    ///
    /// Re-reads the file and replaces only its `window` object, so settings
    /// another instance saved since this one started are kept. If the file
    /// does not parse as a JSON object nothing is written (startup fell back
    /// to defaults; writing them now would destroy the user's file). Only a
    /// missing file is created from `self`.
    pub fn save_window_geometry_to(
        &self,
        path: &Path,
        geometry: WindowGeometry,
    ) -> Result<(), AppError> {
        let contents = match fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut settings = self.clone();
                settings.window = Some(geometry);
                return settings.save_to(path);
            }
            Err(e) => return Err(e.into()),
        };
        let mut value: serde_json::Value = serde_json::from_str(&contents)?;
        let Some(object) = value.as_object_mut() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "settings file is not a JSON object; window geometry not saved",
            )
            .into());
        };
        object.insert("window".to_string(), serde_json::to_value(geometry)?);
        let json = serde_json::to_string_pretty(&value)?;
        write_atomic(path, json.as_bytes())
    }

    /// Get config file path (cross-platform)
    pub fn get_config_path() -> PathBuf {
        let mut path = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        path.push("ferrispad");
        path.push("settings.json");
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T0100: a settings.json that lacks a key (hand-written, or from an
    /// older version) must get that key's `AppSettings::default()` value,
    /// not a different serde fallback. `{}` lacks every key, so it must
    /// parse to exactly the defaults; the message lists every field that
    /// does not.
    #[test]
    fn settings_missing_keys_take_the_defaults() {
        let mut mismatched = Vec::new();
        mismatched.extend(missing_keys_mismatches::<AppSettings>("AppSettings"));
        mismatched.extend(missing_keys_mismatches::<PluginApprovals>(
            "PluginApprovals",
        ));
        mismatched.extend(missing_keys_mismatches::<ShortcutOverride>(
            "ShortcutOverride",
        ));
        mismatched.extend(missing_keys_mismatches::<PluginConfig>("PluginConfig"));
        assert!(mismatched.is_empty(), "\n{}", mismatched.join("\n"));
    }

    /// Parse `{}` as `T` and list every field whose value differs from
    /// `T::default()` (or the parse error).
    fn missing_keys_mismatches<T>(name: &str) -> Vec<String>
    where
        T: Default + Serialize + serde::de::DeserializeOwned,
    {
        let parsed: T = match serde_json::from_str("{}") {
            Ok(parsed) => parsed,
            Err(e) => return vec![format!("{name}: {{}} does not parse: {e}")],
        };
        let parsed = serde_json::to_value(parsed).unwrap();
        let default = serde_json::to_value(T::default()).unwrap();
        let (parsed, default) = (parsed.as_object().unwrap(), default.as_object().unwrap());
        default
            .iter()
            .filter(|(key, value)| parsed.get(*key) != Some(value))
            .map(|(key, value)| {
                format!(
                    "{name}.{key}: missing -> {}, default {value}",
                    parsed
                        .get(key)
                        .map_or("<absent>".to_string(), |v| v.to_string())
                )
            })
            .collect()
    }

    /// One invalid key never resets the others: an unknown enum value, a
    /// partial window geometry or a wrong type drops only that key (logged);
    /// every other key of the file is kept.
    #[test]
    fn settings_one_bad_key_keeps_the_others() {
        let s = AppSettings::from_json_or_default(
            r#"{"theme_mode":"Purple","font_size":17,"window":{"x":1},
                "tabs_enabled":false,"tab_size":"wide","word_wrap_enabled":false}"#,
        );
        let d = AppSettings::default();
        assert_eq!(s.theme_mode, d.theme_mode, "invalid enum -> default");
        assert_eq!(s.tab_size, d.tab_size, "wrong type -> default");
        assert_eq!(s.window, None, "partial geometry -> dropped");
        assert_eq!(s.font_size, 17, "valid keys kept");
        assert!(!s.tabs_enabled);
        assert!(!s.word_wrap_enabled);
    }

    /// A shortcut override without a "shortcut" key is malformed: it is
    /// ignored, so the built-in shortcut stays. Explicit unbinding is
    /// `"shortcut": ""`.
    #[test]
    fn settings_shortcut_override_without_key_is_ignored() {
        use crate::app::services::shortcut_registry::ShortcutRegistry;
        let s = AppSettings::from_json_or_default(
            r#"{"font_size":17,"shortcut_overrides":{
                "File/Save":{"enabled":true},
                "File/Open...":{"shortcut":"","enabled":true}}}"#,
        );
        assert_eq!(s.font_size, 17, "the rest of the file is kept");
        assert!(!s.shortcut_overrides.contains_key("File/Save"));
        let reg = ShortcutRegistry::from_settings(&s.shortcut_overrides);
        assert_eq!(reg.effective_shortcut("File/Save", "Ctrl+S"), "Ctrl+S");
        assert_eq!(reg.effective_shortcut("File/Open...", "Ctrl+O"), "");
    }

    /// WindowGeometry is deliberately strict: without its coordinates a
    /// geometry is meaningless, so a partial object is dropped (the window
    /// opens at 640×480) rather than defaulted to 0×0. Only `maximized` may
    /// be missing (→ false).
    #[test]
    fn settings_window_geometry_is_strict() {
        let s = AppSettings::from_json_or_default(r#"{"window":{}}"#);
        assert_eq!(s.window, None);
        let s = AppSettings::from_json_or_default(
            r#"{"window":{"x":1,"y":2,"width":800,"height":600}}"#,
        );
        assert_eq!(s.window.map(|w| (w.width, w.maximized)), Some((800, false)));
    }

    #[test]
    fn theme_mode_resolve_dark_detects_only_for_system_default() {
        let never = || -> bool { panic!("explicit modes must not query the desktop") };
        assert!(!ThemeMode::Light.resolve_dark(never));
        assert!(ThemeMode::Dark.resolve_dark(never));
        assert!(ThemeMode::SystemDefault.resolve_dark(|| true));
        assert!(!ThemeMode::SystemDefault.resolve_dark(|| false));
    }

    #[test]
    fn test_default_settings() {
        let settings = AppSettings::default();
        assert_eq!(settings.font_size, 16);
        assert!(settings.line_numbers_enabled);
        assert!(settings.word_wrap_enabled);
        assert_eq!(settings.theme_mode, ThemeMode::SystemDefault);
        assert_eq!(settings.font, "Courier");
        assert!(settings.auto_check_updates);
        assert_eq!(settings.update_channel, UpdateChannel::Stable);
        assert_eq!(settings.last_update_check, 0);
        assert!(settings.skipped_versions.is_empty());
        assert_eq!(settings.tab_size, 4);
    }

    #[test]
    fn test_serialize_deserialize() {
        let settings = AppSettings::default();
        let json = serde_json::to_string(&settings).unwrap();
        let loaded: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(settings, loaded);
    }

    #[test]
    fn test_partial_config() {
        // Simulate old config missing new fields
        let json = r#"{"line_numbers_enabled": false}"#;
        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.font_size, 16); // Should use default
        assert!(!settings.line_numbers_enabled); // Should use file value
    }

    #[test]
    fn test_theme_mode_serialization() {
        let settings = AppSettings {
            theme_mode: ThemeMode::Dark,
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"Dark\""));
    }

    #[test]
    fn test_font_serialization() {
        let settings = AppSettings {
            font: "Courier".to_string(),
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"Courier\""));
    }

    #[test]
    fn test_font_custom_name_round_trip() {
        let settings = AppSettings {
            font: "Consolas".to_string(),
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let loaded: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.font, "Consolas");
    }

    #[test]
    fn test_resolve_font_legacy_courier() {
        assert_eq!(resolve_font("Courier"), fltk::enums::Font::Courier);
    }

    #[test]
    fn test_resolve_font_legacy_screenbold() {
        assert_eq!(resolve_font("ScreenBold"), fltk::enums::Font::ScreenBold);
    }

    #[test]
    fn test_resolve_font_legacy_helveticamono() {
        assert_eq!(resolve_font("HelveticaMono"), fltk::enums::Font::Screen);
    }

    #[test]
    fn test_resolve_font_unknown_does_not_panic() {
        // by_name falls back to Helvetica for unknown names — must not panic.
        let _ = resolve_font("NopeFontThatDoesNotExist");
    }

    #[test]
    fn test_is_legacy_font_name() {
        assert!(is_legacy_font_name("Courier"));
        assert!(is_legacy_font_name("ScreenBold"));
        assert!(is_legacy_font_name("HelveticaMono"));
        assert!(!is_legacy_font_name("Consolas"));
        assert!(!is_legacy_font_name(""));
    }

    #[test]
    fn test_load_legacy_settings_with_font_screenbold() {
        // Simulate a settings.json from a previous version that used the closed
        // FontChoice enum. The string tag should round-trip and resolve correctly.
        let json = r#"{"font": "ScreenBold"}"#;
        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.font, "ScreenBold");
        assert_eq!(settings.current_font(), fltk::enums::Font::ScreenBold);
    }

    #[test]
    fn test_update_settings_serialization() {
        let settings = AppSettings {
            auto_check_updates: false,
            update_channel: UpdateChannel::Beta,
            last_update_check: 1234567890,
            skipped_versions: vec!["0.1.5".to_string()],
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let loaded: AppSettings = serde_json::from_str(&json).unwrap();

        assert!(!loaded.auto_check_updates);
        assert_eq!(loaded.update_channel, UpdateChannel::Beta);
        assert_eq!(loaded.last_update_check, 1234567890);
        assert_eq!(loaded.skipped_versions, vec!["0.1.5".to_string()]);
    }

    #[test]
    fn test_backward_compatibility() {
        // Old config without update fields should use defaults
        let json = r#"{
            "line_numbers_enabled": false,
            "word_wrap_enabled": true,
            "theme_mode": "Dark",
            "font": "Courier",
            "font_size": 14
        }"#;
        let settings: AppSettings = serde_json::from_str(json).unwrap();

        // Old fields preserved
        assert!(!settings.line_numbers_enabled);
        assert_eq!(settings.font_size, 14);

        // New fields use defaults
        assert!(settings.auto_check_updates);
        assert_eq!(settings.update_channel, UpdateChannel::Stable);
        assert_eq!(settings.last_update_check, 0);
        assert!(settings.skipped_versions.is_empty());
    }
}
