use crate::ui::color::fltk_rgb;
use fltk::{
    app,
    enums::{Font, FrameType},
    frame::Frame,
    group::Flex,
    prelude::*,
    text::{TextBuffer, WrapMode},
    window::Window,
};
use std::cell::RefCell;
use std::rc::Rc;

use super::DialogTheme;
use crate::app::AppSettings;
use crate::app::domain::messages::Message;
use crate::app::services::updater;

/// Check for updates and show UI dialog (manual check)
pub fn check_for_updates_ui(
    parent: &Window,
    settings: &Rc<RefCell<AppSettings>>,
    theme_bg: (u8, u8, u8),
    sender: app::Sender<Message>,
) {
    use crate::app::services::updater::{
        UpdateCheckResult, check_for_updates, current_timestamp, current_update_source,
    };

    let current_version = env!("CARGO_PKG_VERSION");

    // The Flatpak and the Microsoft Store deliver their own updates (T0158)
    if let Some(notice) = current_update_source().elsewhere_notice() {
        super::show_themed_message(theme_bg, "Updates", notice);
        return;
    }
    let settings_borrowed = settings.borrow();
    let channel = settings_borrowed.update_channel;
    let skipped = settings_borrowed.skipped_versions.clone();
    drop(settings_borrowed);

    let result = check_for_updates(current_version, channel, &skipped);

    match result {
        UpdateCheckResult::UpdateAvailable(release) => {
            show_update_available_dialog(parent, release, settings, theme_bg, sender);
        }
        UpdateCheckResult::NoUpdate => {
            super::show_themed_message(
                theme_bg,
                "Up to Date",
                &format!(
                    "\u{2705} You're up to date!\n\nFerrisPad {} is the latest version.",
                    current_version
                ),
            );
        }
        UpdateCheckResult::Error(err) => {
            super::show_themed_message(
                theme_bg,
                "Update Check Failed",
                &format!(
                    "Failed to check for updates:\n\n{}\n\nPlease try again later.",
                    err
                ),
            );
        }
    }

    let mut settings_mut = settings.borrow_mut();
    settings_mut.last_update_check = current_timestamp();
    let _ = settings_mut.save_automatic();
}

/// The update is installed, but this version stays open (T0260).
pub fn show_update_installed(theme_bg: (u8, u8, u8)) {
    super::show_themed_message(
        theme_bg,
        "Update Installed",
        "The update is installed.\n\nThe new version runs the next time you start FerrisPad.",
    );
}

/// Smallest size of the Update Available dialog; it widens when the
/// measured button row needs more room.
const DW: i32 = 500;
const DH: i32 = 480;
/// Margin around the dialog's content column, and spacing between buttons.
const MARGIN: i32 = 10;
const BUTTON_SPACING: i32 = 10;
/// Width (rounded up) each of the four buttons had when they shared the 480px row
/// equally; a measured width never goes below it.
const OLD_BUTTON_W: i32 = 113;

/// Widths of the Install, View on GitHub, Skip and Remind Later buttons,
/// measured from every label each can show (T0110), at label size `size`.
fn button_widths(size: i32) -> [i32; 4] {
    let width = |labels: &[&str]| super::max_label_width(labels, size).max(OLD_BUTTON_W);
    [
        width(&["Install Now", "Manual Update Only"]),
        width(&["View on GitHub"]),
        width(&["Skip This Version"]),
        width(&["Remind Later"]),
    ]
}

/// The dialog width that fits the measured button row: at least [`DW`].
fn dialog_width(widths: &[i32; 4]) -> i32 {
    let row: i32 = widths.iter().sum::<i32>() + 3 * BUTTON_SPACING;
    (row + 2 * MARGIN).max(DW)
}

/// The Update Available dialog's window and widgets, built but not shown (a
/// seam for the layout tests).
pub struct UpdateAvailableUi {
    pub dialog: Window,
    pub progress: fltk::misc::Progress,
    pub status_frame: Frame,
    pub button_row: Flex,
    pub install_btn: fltk::button::Button,
    pub download_btn: fltk::button::Button,
    pub skip_btn: fltk::button::Button,
    pub later_btn: fltk::button::Button,
}

/// Build the Update Available dialog for `release`. Without
/// `install_available` (no asset for this platform) the install button is
/// disabled and reads "Manual Update Only".
pub fn build_update_available_dialog(
    theme: &DialogTheme,
    theme_bg: (u8, u8, u8),
    release: &updater::ReleaseInfo,
    install_available: bool,
) -> UpdateAvailableUi {
    let dialog_bg = fltk_rgb(theme_bg.0, theme_bg.1, theme_bg.2);
    let current_version = env!("CARGO_PKG_VERSION");

    // Regular xdg_toplevel (not modal) — on Wayland/GNOME, make_modal(true) on the
    // first invocation maps the surface before the decoration + modal-hint round-trip
    // completes, yielding an undecorated, ungrabbed window with no input (and the
    // parent window also stops receiving input). See session_picker.rs for the same fix.
    // Built top-level even if another group is current (T0058).
    let top_level = super::TopLevelScope::new();
    // Buttons use FLTK's default label size.
    let widths = button_widths(app::font_size());
    let dialog_w = dialog_width(&widths);
    let mut dialog = Window::default()
        .with_size(dialog_w, DH)
        .with_label("Update Available")
        .center_screen();
    dialog.set_color(dialog_bg);

    let mut flex = Flex::new(MARGIN, MARGIN, dialog_w - 2 * MARGIN, DH - 2 * MARGIN, None);
    flex.set_type(fltk::group::FlexType::Column);
    flex.set_spacing(10);
    flex.set_color(dialog_bg);

    // Title
    let mut title = Frame::default().with_label("\u{1f980} FerrisPad Update Available");
    title.set_label_size(18);
    title.set_label_font(Font::HelveticaBold);
    title.set_label_color(theme.text);
    title.set_frame(FrameType::FlatBox);
    title.set_color(dialog_bg);
    flex.fixed(&title, 30);

    // Version info
    let version_text = format!(
        "Current version: {}\nLatest version:  {}",
        current_version,
        release.version()
    );
    let mut version_frame = Frame::default().with_label(&version_text);
    version_frame.set_label_size(14);
    version_frame.set_label_color(theme.text);
    version_frame.set_frame(FrameType::FlatBox);
    version_frame.set_color(dialog_bg);
    flex.fixed(&version_frame, 50);

    // Release notes
    let mut notes_label = Frame::default().with_label("What's new:");
    notes_label.set_label_size(14);
    notes_label.set_label_font(Font::HelveticaBold);
    notes_label.set_label_color(theme.text);
    notes_label.set_frame(FrameType::FlatBox);
    notes_label.set_color(dialog_bg);
    flex.fixed(&notes_label, 25);

    let mut notes_editor = theme.text_editor();
    notes_editor.set_buffer(TextBuffer::default());
    notes_editor.buffer().unwrap().set_text(&release.body);
    notes_editor.wrap_mode(WrapMode::AtBounds, 0);
    notes_editor.set_scrollbar_size(super::SCROLLBAR_SIZE);

    // Progress bar (initially hidden)
    let mut progress = theme.progress().with_size(0, 25);
    progress.set_minimum(0.0);
    progress.set_maximum(1.0);
    progress.hide();
    flex.fixed(&progress, 25);

    let mut status_frame = Frame::default().with_size(0, 20);
    status_frame.set_label_size(11);
    status_frame.set_label_color(theme.text_dim);
    status_frame.set_frame(FrameType::FlatBox);
    status_frame.set_color(dialog_bg);
    status_frame.hide();
    flex.fixed(&status_frame, 20);

    // Buttons row
    let mut button_row = Flex::default();
    button_row.set_type(fltk::group::FlexType::Row);
    button_row.set_spacing(BUTTON_SPACING);
    button_row.set_color(dialog_bg);

    let mut install_btn = theme.button().with_label("Install Now");

    let download_btn = theme.button().with_label("View on GitHub");

    let skip_btn = theme.button().with_label("Skip This Version");

    let later_btn = theme.button().with_label("Remind Later");

    if !install_available {
        install_btn.deactivate();
        install_btn.set_label("Manual Update Only");
    }

    // Every button at its measured width (T0110); `dialog_width` made the
    // row exactly as wide as the four plus their spacing.
    button_row.fixed(&install_btn, widths[0]);
    button_row.fixed(&download_btn, widths[1]);
    button_row.fixed(&skip_btn, widths[2]);
    button_row.fixed(&later_btn, widths[3]);

    button_row.end();
    flex.fixed(&button_row, 35);

    flex.end();
    dialog.end();
    drop(top_level);
    UpdateAvailableUi {
        dialog,
        progress,
        status_frame,
        button_row,
        install_btn,
        download_btn,
        skip_btn,
        later_btn,
    }
}

/// Show update available dialog with options.
/// `parent` is the main window used to center the dialog (reliable on Wayland).
pub fn show_update_available_dialog(
    parent: &Window,
    release: updater::ReleaseInfo,
    settings: &Rc<RefCell<AppSettings>>,
    theme_bg: (u8, u8, u8),
    sender: app::Sender<Message>,
) {
    let theme = DialogTheme::from_theme_bg(theme_bg);
    let direct_asset = updater::get_platform_asset_name()
        .and_then(|name| release.assets.iter().find(|a| a.name.ends_with(name)));

    let UpdateAvailableUi {
        mut dialog,
        progress,
        status_frame,
        button_row,
        mut install_btn,
        mut download_btn,
        mut skip_btn,
        mut later_btn,
    } = build_update_available_dialog(&theme, theme_bg, &release, direct_asset.is_some());
    // The built size (widened to fit the measured buttons), kept for the
    // re-centring after show().
    let (dialog_w, dialog_h) = (dialog.w(), dialog.h());

    // Install Now button
    if direct_asset.is_some() {
        let mut progress_bar = progress.clone();
        let mut status = status_frame.clone();
        let mut btn_row = button_row.clone();
        let release_for_install = release.clone();
        let dialog_installed = dialog.clone();
        install_btn.set_callback(move |_| {
            progress_bar.show();
            status.show();
            status.set_label("Starting download...");
            btn_row.deactivate();

            let release_clone = release_for_install.clone();
            let p_bar = progress_bar.clone();
            let s_frame_download = status.clone();
            let s_frame_install = status.clone();
            let btn_row_download_err = btn_row.clone();
            let btn_row_install_err = btn_row.clone();
            let mut dialog_done = dialog_installed.clone();

            std::thread::spawn(move || {
                let temp_dir = std::env::temp_dir();
                let temp_file = temp_dir.join("ferrispad_update");

                // Use verified download
                let result = updater::download_and_verify(&release_clone, &temp_file, |p| {
                    let mut p_val = p_bar.clone();
                    let mut s_val = s_frame_download.clone();
                    app::awake_callback(move || {
                        p_val.set_value(p as f64);
                        if p < 0.5 {
                            s_val.set_label(&format!("Downloading: {:.0}%", p * 200.0));
                        } else if p < 0.9 {
                            s_val.set_label("Verifying signature...");
                        } else {
                            s_val.set_label("Verified! Writing to disk...");
                        }
                    });
                });

                match result {
                    Ok(_) => {
                        let mut s_install = s_frame_install.clone();
                        app::awake_callback(move || {
                            s_install.set_label("Installing update...");
                        });

                        match updater::install_update(&temp_file) {
                            Ok(_) => {
                                app::awake_callback(move || {
                                    super::show_themed_message(theme_bg, "Update Installed", "Update installed successfully!\n\nFerrisPad will now restart.");
                                    // The main loop quits: it takes messages
                                    // once this dialog is closed.
                                    dialog_done.hide();
                                    sender.send(Message::RestartAfterUpdate);
                                });
                            }
                            Err(e) => {
                                let mut br = btn_row_install_err.clone();
                                let mut s_err = s_frame_install.clone();
                                app::awake_callback(move || {
                                    s_err.set_label("Installation failed");
                                    super::show_themed_message(theme_bg, "Update Failed", &format!("Failed to install update: {}", e));
                                    br.activate();
                                });
                            }
                        }
                    }
                    Err(e) => {
                        let mut br = btn_row_download_err.clone();
                        let mut s_err = s_frame_download.clone();
                        app::awake_callback(move || {
                            s_err.set_label("Download/verification failed");
                            super::show_themed_message(theme_bg, "Update Failed", &format!("Failed to download update: {}", e));
                            br.activate();
                        });
                    }
                }
            });
        });
    }

    // View on GitHub button
    let release_url = release.html_url.clone();
    download_btn.set_callback(move |_| {
        // The release page comes from the network: only a web URL whose
        // host is the one opened goes to the OS opener (T0172).
        if !crate::app::plugins::security::is_web_url(&release_url) {
            super::show_themed_message(
                theme_bg,
                "Updates",
                "The release page's address is not a web address, so it was not opened.",
            );
            return;
        }
        if let Err(e) = open::that(&release_url) {
            super::show_themed_message(
                theme_bg,
                "Updates",
                &format!("Failed to open browser: {}", e),
            );
        }
    });

    // Skip button
    let settings_skip = settings.clone();
    let version_to_skip = release.version();
    let mut dialog_skip = dialog.clone();
    skip_btn.set_callback(move |_| {
        let mut settings_mut = settings_skip.borrow_mut();
        if !settings_mut.skipped_versions.contains(&version_to_skip) {
            settings_mut.skipped_versions.push(version_to_skip.clone());
            let _ = settings_mut.save();
        }
        dialog_skip.hide();
    });

    // Later button
    let mut dialog_later = dialog.clone();
    later_btn.set_callback(move |_| {
        dialog_later.hide();
    });

    dialog.show();
    theme.apply_titlebar(&dialog);
    // Reposition to center on the parent AFTER show().
    dialog.resize(
        parent.x() + (parent.w() - dialog_w) / 2,
        parent.y() + (parent.h() - dialog_h) / 2,
        dialog_w,
        dialog_h,
    );
    super::run_dialog(&dialog);
}
