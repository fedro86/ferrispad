//! File → Open / Save As dialogs.
//!
//! On Linux/BSD, FLTK's `Fl_Native_File_Chooser` picks its backend at run
//! time (`Fl_Native_File_Chooser_GTK.cxx`): zenity if `OPTION_FNFC_USES_ZENITY`
//! is on (off by default), then GTK if `dlopen("libgtk-3.so.0")` works, then
//! its own `Fl_File_Chooser`. That last fallback is drawn with FLTK's global
//! colours (black text on a navy selection bar in light themes) and cannot be
//! reached through `NativeFileChooser`. A binary built in the Nix dev shell
//! gets it on any desktop, because the Nix loader cannot see the system GTK
//! (T0046). So when GTK cannot be loaded we pick the backend ourselves: zenity
//! when it is installed, else the same `Fl_File_Chooser`, built here so it
//! follows the theme. Where GTK loads, nothing changes.

use std::sync::OnceLock;

use fltk::{
    app,
    browser::FileBrowser,
    dialog::{FileChooser, FileChooserType, NativeFileChooser, NativeFileChooserType},
    enums::{Color, FrameType},
    group::Group,
    input::FileInput,
    menu::{Choice, MenuButton},
    prelude::*,
};

use crate::ui::dialogs::DialogTheme;

/// The `app::Option` that FLTK reads as `OPTION_FNFC_USES_ZENITY`.
///
/// fltk-rs 1.5.14's `app::Option` leaves out FLTK 1.4's
/// `OPTION_FNFC_USES_ZENITY` (5) and `OPTION_FNFC_USES_KDIALOG` (6), so its
/// later variants are off: `FnfcUsesZenity` is 7, which FLTK reads as
/// `OPTION_PRINTER_USES_GTK`, and `PrinterUsesGtk` is 5 — the zenity option.
const FNFC_USES_ZENITY: app::Option = app::Option::PrinterUsesGtk;

/// Which file dialog File → Open / Save As shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Backend {
    /// `NativeFileChooser` as is: GTK on Linux/BSD, the OS dialog elsewhere.
    Native,
    /// `NativeFileChooser` with FLTK's zenity backend switched on.
    Zenity {
        /// See [`zenity_confirms`].
        confirms: bool,
    },
    /// Our own `Fl_File_Chooser`, styled from the theme.
    Themed,
}

/// GTK first (unchanged behaviour where it loads), then zenity, then the
/// themed FLTK chooser. The zenity probe runs only when GTK is missing.
fn pick_backend(gtk_loadable: bool, zenity: impl FnOnce() -> Option<String>) -> Backend {
    if gtk_loadable {
        Backend::Native
    } else if let Some(version) = zenity() {
        Backend::Zenity {
            confirms: zenity_confirms(&version),
        }
    } else {
        Backend::Themed
    }
}

/// Probed once, at the first file dialog (not at startup).
fn backend() -> Backend {
    static BACKEND: OnceLock<Backend> = OnceLock::new();
    *BACKEND.get_or_init(|| pick_backend(gtk_loadable(), zenity_version))
}

/// Whether zenity's Save As asks by itself before a file is replaced
/// (T0251). From 4.0 it does, always: it uses GTK 4, whose save dialog has
/// no way to turn the question off. Before, it asks only when told to, and
/// it is not. An unknown version counts as one that does not ask.
fn zenity_confirms(version: &str) -> bool {
    version
        .trim()
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        .is_some_and(|major| major >= 4)
}

impl Backend {
    /// Whether its Save As asks by itself before a file is replaced (T0251).
    /// Only zenity 4 does. The others are not told to (FLTK's
    /// `SAVEAS_CONFIRM` is off): GTK 3, Windows' and macOS' dialogs then ask
    /// nothing, and `Fl_File_Chooser` has no question.
    fn confirms(self) -> bool {
        match self {
            Self::Zenity { confirms } => confirms,
            Self::Native | Self::Themed => false,
        }
    }
}

/// Whether the Save As dialog itself asks before a file is replaced, so
/// that the caller of [`native_save_dialog`] does not ask again (T0251).
pub fn save_dialog_confirms() -> bool {
    backend().confirms()
}

/// Whether FLTK's GTK probe will succeed: the same `dlopen` from the same
/// binary, so the same loader search path. GTK3 first, then GTK2, as FLTK does.
#[cfg(all(unix, not(target_os = "macos")))]
fn gtk_loadable() -> bool {
    use std::ffi::{c_char, c_int, c_void};
    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    }
    const RTLD_LAZY: c_int = 0x0001;
    const RTLD_GLOBAL: c_int = 0x0100;
    [c"libgtk-3.so.0", c"libgtk-x11-2.0.so.0"]
        .iter()
        .any(|name| {
            // SAFETY: `name` is a NUL-terminated literal. On success this runs
            // GTK's initialisers, exactly as FLTK's own probe does right after
            // with the same flags; the handle is deliberately never closed
            // (FLTK keeps the same library loaded for the process lifetime).
            !unsafe { dlopen(name.as_ptr(), RTLD_LAZY | RTLD_GLOBAL) }.is_null()
        })
}

/// macOS and Windows always have a native dialog.
#[cfg(not(all(unix, not(target_os = "macos"))))]
fn gtk_loadable() -> bool {
    true
}

/// What `zenity --version` prints; `None` when there is no zenity. FLTK's
/// own check: it prints something.
fn zenity_version() -> Option<String> {
    let out = std::process::Command::new("zenity")
        .arg("--version")
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    (out.status.success() && !out.stdout.trim_ascii().is_empty())
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// FLTK hands the start folder to zenity as `--filename=<dir>`, and zenity
/// opens *inside* it only when the path ends with `/` (else it opens the
/// parent with the folder selected).
fn zenity_folder(directory: &str) -> String {
    if directory.ends_with('/') {
        directory.to_string()
    } else {
        format!("{directory}/")
    }
}

/// The preset name with the start folder in front, `<folder>/<name>`, for the
/// backends that read a bare name against the working folder (T0202): FLTK's
/// zenity backend passes only the preset (`--filename=<preset>`) and drops
/// the folder, and `Fl_File_Chooser::value` makes a bare name absolute from
/// the process's working folder and moves the list there.
fn preset_in_folder(directory: Option<&str>, name: &str) -> String {
    match directory.filter(|dir| !dir.is_empty()) {
        Some(dir) => format!("{}{name}", zenity_folder(dir)),
        None => name.to_string(),
    }
}

/// Show the chooser and return the chosen paths (empty when cancelled).
/// `preset` is a file name typed into the name field in advance (Save As);
/// whatever the person leaves there is returned as is.
fn choose(
    title: &str,
    native_type: NativeFileChooserType,
    themed_type: FileChooserType,
    directory: Option<&str>,
    preset: Option<&str>,
    theme_bg: (u8, u8, u8),
) -> Vec<String> {
    // An empty folder is no folder: zenity and the themed chooser would read
    // it as the root (review of #415).
    let directory = directory.filter(|dir| !dir.is_empty());
    match backend() {
        Backend::Native => show_native(title, native_type, directory, preset),
        Backend::Zenity { .. } => {
            app::set_option(FNFC_USES_ZENITY, true);
            let folder = directory.map(zenity_folder);
            let preset = preset.map(|name| preset_in_folder(directory, name));
            show_native(title, native_type, folder.as_deref(), preset.as_deref())
        }
        Backend::Themed => show_themed(title, themed_type, directory, preset, theme_bg),
    }
}

/// The filter of the OS's own Save As panel, by `std::env::consts::OS`
/// (T0202). macOS only: NSSavePanel hides a known extension (Finder's
/// default) and keeps a hidden `.txt` under a name typed over the selected
/// basename, so `Makefile` became `Makefile.txt` with nothing visible. With
/// a filter, FLTK's Quartz driver calls `setExtensionHidden:NO`: the panel
/// shows `Untitled.txt` and a "Save As: Text Documents (*.txt)" row, and a
/// `.txt` kept under a typed name is in plain sight. FLTK sets no allowed
/// types without `USE_FILTER_EXT`, so nothing is appended or enforced, and
/// the file list is not narrowed. One entry, not an All Files entry too:
/// with no allowed types it would choose nothing different. GTK and zenity
/// show the name as typed; Windows has its own dialog
/// (`windows_save_dialog`).
fn native_save_filter(os: &str) -> Option<&'static str> {
    (os == "macos").then_some("Text Documents\t*.txt")
}

/// The OS dialog. Never a default extension (T0202): a name typed without
/// one (`Makefile`) stays that way. A Save As gets the filter of
/// `native_save_filter`, which is only on macOS and only keeps the preset's
/// `.txt` visible; Windows Save As goes through `windows_save_dialog`.
fn show_native(
    title: &str,
    chooser_type: NativeFileChooserType,
    directory: Option<&str>,
    preset: Option<&str>,
) -> Vec<String> {
    let mut chooser = NativeFileChooser::new(chooser_type);
    chooser.set_title(title);
    if let Some(dir) = directory {
        chooser.set_directory(&dir.to_string()).ok();
    }
    if let Some(name) = preset {
        // Only Save As has a preset. The filter comes first: FLTK's macOS
        // driver reads it when the panel is built.
        if let Some(filter) = native_save_filter(std::env::consts::OS) {
            chooser.set_filter(filter);
        }
        chooser.set_preset_file(name);
    }
    chooser.show();
    chooser
        .filenames()
        .into_iter()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_string_lossy().to_string())
        .collect()
}

/// FLTK's fallback chooser, built by us so its widgets can be styled; the
/// show/wait/read sequence mirrors `Fl_Native_File_Chooser_FLTK_Driver::show`.
pub(crate) fn show_themed(
    title: &str,
    chooser_type: FileChooserType,
    directory: Option<&str>,
    preset: Option<&str>,
    theme_bg: (u8, u8, u8),
) -> Vec<String> {
    let theme = DialogTheme::from_theme_bg(theme_bg);
    let mut chooser = FileChooser::new(directory.unwrap_or("."), "*", chooser_type, title);
    if let Some(name) = preset {
        // Typed into the Filename field, as `Fl_Native_File_Chooser_FLTK_Driver`
        // does with its preset file; the folder keeps the list where it was.
        chooser.set_value(&preset_in_folder(directory, name));
    }
    let mut window = chooser.window();
    window.set_color(theme.bg);
    window.set_label_color(theme.text);
    style_children(&window, &theme);
    // The file list (`Fl_File_Chooser::color` / `textcolor`).
    // Rows in the theme text; a selected row's text is picked by the
    // contrast rule on the registered selection (T0097, T0105).
    chooser.set_color(theme.input_bg);
    chooser.set_text_color(theme.text);
    chooser.show();
    while chooser.shown() {
        app::wait();
        if app::should_program_quit() {
            // `hide` alone would keep the typed/selected name as the result.
            chooser.hide();
            return Vec::new();
        }
    }
    (1..=chooser.count())
        .filter_map(|i| chooser.value(i))
        .filter(|p| !p.is_empty())
        .collect()
}

/// Theme every widget under `group`. Per-widget colours only: FLTK's global
/// colours (also used by every other window) are left alone.
fn style_children(group: &impl GroupExt, theme: &DialogTheme) {
    for i in 0..group.children() {
        let Some(mut child) = group.child(i) else {
            continue;
        };
        // Keep colours FLTK picked on purpose (the red error message).
        if child.label_color() == Color::Foreground {
            child.set_label_color(theme.text);
        }
        if let Some(mut list) = FileBrowser::from_dyn_widget(&child) {
            // The shared, registered list selection (its background and row
            // text are set through the chooser).
            theme.style_list(&mut list);
        } else if let Some(mut input) = FileInput::from_dyn_widget(&child) {
            // The path-segment buttons above the Filename field are drawn
            // with this box type; no box keeps them clickable but invisible.
            input.set_down_frame(FrameType::NoBox);
            theme.style_foreign_input(&mut input);
        } else if let Some(mut menu) = Choice::from_dyn_widget(&child) {
            theme.style_foreign_menu(&mut menu);
        } else if let Some(mut menu) = MenuButton::from_dyn_widget(&child) {
            theme.style_foreign_menu_button(&mut menu);
        } else {
            child.set_color(theme.bg);
        }
        if let Some(inner) = Group::from_dyn_widget(&child) {
            style_children(&inner, theme);
        }
    }
}

pub fn native_open_dialog(directory: Option<&str>, theme_bg: (u8, u8, u8)) -> Option<String> {
    choose(
        "Open File",
        NativeFileChooserType::BrowseFile,
        FileChooserType::Single,
        directory,
        None,
        theme_bg,
    )
    .into_iter()
    .next()
}

pub fn native_open_multi_dialog(directory: Option<&str>, theme_bg: (u8, u8, u8)) -> Vec<String> {
    choose(
        "Open Files",
        NativeFileChooserType::BrowseMultiFile,
        FileChooserType::Multi,
        directory,
        None,
        theme_bg,
    )
}

/// Save As, with `suggested_name` typed into the name field (T0202). On
/// every system but Windows the returned path is exactly what the person
/// accepted: no filter, nothing appended. The caller asks before a file at
/// that path is replaced, unless [`save_dialog_confirms`] (T0251).
#[cfg(not(target_os = "windows"))]
pub fn native_save_dialog(
    directory: Option<&str>,
    suggested_name: &str,
    theme_bg: (u8, u8, u8),
) -> Option<String> {
    choose(
        "Save As",
        NativeFileChooserType::BrowseSaveFile,
        FileChooserType::Create,
        directory,
        Some(suggested_name),
        theme_bg,
    )
    .into_iter()
    .next()
}

/// Windows' Save As filters, Notepad's (T0202, the user's decision of
/// 2026-12-14): FLTK shows this one as "Text Documents (*.txt)" and always
/// appends its own "All Files (*.*)" (`Fl_Native_File_Chooser_WIN32.cxx`,
/// `filter()`), so naming All Files here listed it twice. FLTK's Windows
/// chooser sets no default extension (`lpstrDefExt`), so Windows appends
/// nothing: FerrisPad does it, after the dialog, with
/// `with_text_filter_extension`.
#[cfg(target_os = "windows")]
const WINDOWS_SAVE_FILTERS: &str = "Text Documents\t*.txt";

/// Save As on Windows: see `windows_save_dialog`.
#[cfg(target_os = "windows")]
pub fn native_save_dialog(
    directory: Option<&str>,
    suggested_name: &str,
    _theme_bg: (u8, u8, u8),
) -> Option<String> {
    windows_save_dialog(directory, suggested_name)
}

/// The index of "Text Documents" in `WINDOWS_SAVE_FILTERS`.
#[cfg(target_os = "windows")]
const TEXT_FILTER: i32 = 0;

/// Save As on Windows: the OS dialog with the name preset and Notepad's
/// filters, Text selected. With Text, a name without an extension gets
/// `.txt`; with All Files, the path is kept exactly as returned.
#[cfg(target_os = "windows")]
fn windows_save_dialog(directory: Option<&str>, suggested_name: &str) -> Option<String> {
    let mut chooser = NativeFileChooser::new(NativeFileChooserType::BrowseSaveFile);
    chooser.set_title("Save As");
    if let Some(dir) = directory.filter(|dir| !dir.is_empty()) {
        chooser.set_directory(&dir.to_string()).ok();
    }
    chooser.set_filter(WINDOWS_SAVE_FILTERS);
    chooser.set_filter_value(TEXT_FILTER);
    chooser.set_preset_file(suggested_name);
    chooser.show();
    let path = chooser
        .filenames()
        .into_iter()
        .find(|p| !p.as_os_str().is_empty())?
        .to_string_lossy()
        .to_string();
    Some(with_text_filter_extension(
        &path,
        chooser.filter_value() == TEXT_FILTER,
    ))
}

/// `path` with `.txt` added when the Text filter was chosen and the file
/// name has no extension (no `.` in it: `notes` gets one, `a.rs`,
/// `Untitled.txt` and `.gitignore` do not), as Notepad does. With any other
/// filter the path is returned unchanged. Both `\` and `/` separate folders.
#[cfg(any(target_os = "windows", test))]
fn with_text_filter_extension(path: &str, text_filter: bool) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    if text_filter && !name.is_empty() && !name.contains('.') {
        format!("{path}.txt")
    } else {
        path.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::domain::settings::SyntaxTheme;
    use crate::ui::color::wcag_contrast;

    /// The text colour `Fl_File_Browser::item_draw` really uses on a selected
    /// row: `fl_contrast(textcolor(), selection_color())`, through FerrisPad's
    /// contrast rule with the dialog list selection registered (T0097, see
    /// `ui::contrast`).
    fn fltk_drawn_text(fg: (u8, u8, u8), bg: (u8, u8, u8)) -> (u8, u8, u8) {
        use crate::ui::contrast::{EditorSelectionBgs, ferrispad_contrast};
        let c = |(r, g, b): (u8, u8, u8)| crate::ui::color::fltk_rgb(r, g, b);
        ferrispad_contrast(
            c(fg),
            c(bg),
            EditorSelectionBgs::default().with_list_selection(bg),
        )
        .to_rgb()
    }

    /// The selected row of the fallback chooser must be readable in every
    /// syntax theme: the text FLTK actually draws on the selection bar meets
    /// WCAG AA (4.5:1). Failed on FLTK's default pair (black on navy, T0046).
    #[test]
    fn fallback_selected_row_is_readable_in_every_theme() {
        let mut failures = Vec::new();
        for &syntax in SyntaxTheme::all() {
            let theme = DialogTheme::from_theme_bg(syntax.background());
            let (bg, fg) = theme.list_selection();
            let (bg, fg) = (bg.to_rgb(), fg.to_rgb());
            let drawn = fltk_drawn_text(fg, bg);
            let ratio = wcag_contrast(drawn, bg);
            if ratio < 4.5 {
                failures.push(format!(
                    "{syntax:?}: text {drawn:?} on selection {bg:?} has contrast {ratio:.2}:1"
                ));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// Where GTK loads the dialog is unchanged and zenity is not even probed;
    /// zenity comes next, our themed chooser last.
    #[test]
    fn backend_prefers_gtk_then_zenity_then_themed() {
        let mut probed = false;
        let backend = pick_backend(true, || {
            probed = true;
            Some("4.2.2".to_string())
        });
        assert_eq!(backend, Backend::Native);
        assert!(!probed, "zenity must not be probed when GTK loads");
        assert_eq!(pick_backend(false, || None), Backend::Themed);
        // zenity 4 asks before it replaces a file, an older one does not
        // (T0251).
        for (version, confirms) in [
            ("4.2.2\n", true),
            ("10.0", true),
            ("3.44.5\n", false),
            ("what", false),
        ] {
            assert_eq!(
                pick_backend(false, || Some(version.to_string())),
                Backend::Zenity { confirms },
                "zenity {version}"
            );
        }
    }

    /// T0251: only a zenity that asks by itself switches FerrisPad's own
    /// question off.
    #[test]
    fn only_zenity_4_asks_before_it_replaces() {
        for (backend, confirms) in [
            (Backend::Native, false),
            (Backend::Themed, false),
            (Backend::Zenity { confirms: false }, false),
            (Backend::Zenity { confirms: true }, true),
        ] {
            assert_eq!(backend.confirms(), confirms, "{backend:?}");
        }
    }

    /// Windows' Text filter, like Notepad: a name without an extension gets
    /// `.txt`, a name with one keeps it; All Files keeps every name as
    /// typed (T0202, the user's decision of 2026-12-14).
    #[test]
    fn text_filter_adds_txt_only_to_a_name_without_extension() {
        let text = true;
        assert_eq!(
            with_text_filter_extension(r"C:\t\notes", text),
            r"C:\t\notes.txt"
        );
        assert_eq!(
            with_text_filter_extension(r"C:\t\Untitled.txt", text),
            r"C:\t\Untitled.txt"
        );
        assert_eq!(with_text_filter_extension(r"C:\t\a.rs", text), r"C:\t\a.rs");
        assert_eq!(
            with_text_filter_extension(r"C:\t\.gitignore", text),
            r"C:\t\.gitignore"
        );
        // A trailing dot counts as an extension: the name is left to Windows,
        // which drops the dot (review of #415).
        assert_eq!(
            with_text_filter_extension(r"C:\t\name.", text),
            r"C:\t\name."
        );
        // A dot in a folder name is not the file's extension.
        assert_eq!(
            with_text_filter_extension(r"C:\v1.2\notes", text),
            r"C:\v1.2\notes.txt"
        );
        assert_eq!(
            with_text_filter_extension("C:/v1.2/notes", text),
            "C:/v1.2/notes.txt"
        );
        let all_files = false;
        assert_eq!(
            with_text_filter_extension(r"C:\t\Makefile", all_files),
            r"C:\t\Makefile"
        );
        assert_eq!(
            with_text_filter_extension(r"C:\t\notes", all_files),
            r"C:\t\notes"
        );
    }

    /// macOS's save panel hides a known extension unless it has a filter,
    /// and keeps a hidden one under a name typed over the selected
    /// basename: so its native Save As gets the Text Documents filter
    /// (FLTK then calls `setExtensionHidden:NO`). No other system gets one
    /// here: GTK and zenity show the name as typed, Windows has its own
    /// dialog (T0202).
    #[test]
    fn only_macos_save_panel_gets_the_text_filter() {
        assert_eq!(native_save_filter("macos"), Some("Text Documents\t*.txt"));
        assert_eq!(native_save_filter("linux"), None);
        assert_eq!(native_save_filter("freebsd"), None);
        assert_eq!(native_save_filter("windows"), None);
    }

    /// zenity and the themed chooser read the preset as a path, so it
    /// carries the start folder (T0202).
    #[test]
    fn preset_in_folder_carries_the_folder() {
        assert_eq!(
            preset_in_folder(Some("/home/me/src"), "Untitled.txt"),
            "/home/me/src/Untitled.txt"
        );
        assert_eq!(
            preset_in_folder(Some("/home/me/"), "Makefile"),
            "/home/me/Makefile"
        );
        assert_eq!(preset_in_folder(None, "Untitled 2.txt"), "Untitled 2.txt");
        // An empty folder is no folder, not the root (review of #415).
        assert_eq!(preset_in_folder(Some(""), "notes.txt"), "notes.txt");
    }

    #[test]
    fn zenity_folder_ends_with_one_slash() {
        assert_eq!(zenity_folder("/home/me/src"), "/home/me/src/");
        assert_eq!(zenity_folder("/home/me/src/"), "/home/me/src/");
        assert_eq!(zenity_folder("/"), "/");
    }

    /// FLTK 1.4's `Fl::Fl_Option` (FL/Fl.H) numbers `OPTION_FNFC_USES_ZENITY`
    /// 5. If fltk-rs fixes its `app::Option` numbering this fails: switch
    /// `FNFC_USES_ZENITY` to the variant that is 5 then.
    #[test]
    fn zenity_option_has_fltks_number() {
        assert_eq!(FNFC_USES_ZENITY as i32, 5);
    }
}
