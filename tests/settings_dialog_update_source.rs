//! T0161: when the Flatpak or the Microsoft Store delivers FerrisPad's
//! updates, Settings shows both update boxes greyed **and unchecked**, and
//! Save keeps the saved update settings, so a later plain install still
//! finds its updater as the user left it. With the built-in updater the
//! boxes show the saved values and Save writes what they show.
//!
//! One test function on purpose: fltk-rs pins its UI thread to the first
//! thread that creates a window.

mod support;

use ferris_pad::app::AppSettings;
use ferris_pad::app::UpdateChannel;
use ferris_pad::app::services::updater::UpdateSource;
use ferris_pad::ui::dialogs::settings_dialog::{SettingsUi, build_settings_dialog_for};
use fltk::button::CheckButton;
use fltk::prelude::*;
use support::ui_layout::display_available;

/// The check box labelled `label`, searched depth-first from the dialog.
fn check_box(ui: &SettingsUi, label: &str) -> CheckButton {
    fn find(group: &fltk::group::Group, label: &str) -> Option<CheckButton> {
        for i in 0..group.children() {
            let w = group.child(i)?;
            if w.label() == label
                && let Some(b) = CheckButton::from_dyn_widget(&w)
            {
                return Some(b);
            }
            if let Some(g) = w.as_group()
                && let Some(b) = find(&g, label)
            {
                return Some(b);
            }
        }
        None
    }
    let top = ui.dialog.as_group().expect("the dialog is a group");
    find(&top, label).unwrap_or_else(|| panic!("no {label:?} box"))
}

/// Press Save and return what it saved.
fn save(ui: &SettingsUi) -> AppSettings {
    let top = ui.dialog.as_group().expect("the dialog is a group");
    let mut save = (0..top.children())
        .filter_map(|i| top.child(i))
        .find(|w| w.label() == "Save")
        .expect("a Save button");
    save.do_callback();
    ui.saved_settings().expect("Save leaves settings")
}

#[test]
fn update_boxes_follow_the_update_source() {
    if !display_available() {
        return;
    }
    // Both saved values on, so "unchecked" can't come from the defaults.
    let saved = AppSettings {
        auto_check_updates: true,
        update_channel: UpdateChannel::Beta,
        ..AppSettings::default()
    };
    let mut failures = Vec::new();
    for source in [
        UpdateSource::BuiltIn,
        UpdateSource::Flatpak,
        UpdateSource::MicrosoftStore,
    ] {
        let elsewhere = source.settings_note().is_some();
        let ui = build_settings_dialog_for(&saved, (239, 241, 245), &[], source);
        for label in ["Auto-check for updates", "Include pre-releases"] {
            let b = check_box(&ui, label);
            // Elsewhere: greyed and empty. Built-in: active, the saved value.
            let want = (!elsewhere, !elsewhere);
            let got = (b.active(), b.value());
            if got != want {
                failures.push(format!(
                    "{source:?}: {label:?} (active, checked) = {got:?}, want {want:?}"
                ));
            }
        }
        let after = save(&ui);
        if (after.auto_check_updates, after.update_channel) != (true, UpdateChannel::Beta) {
            failures.push(format!(
                "{source:?}: Save wrote auto_check_updates = {}, update_channel = {:?}; \
                 want true, Beta",
                after.auto_check_updates, after.update_channel
            ));
        }
    }
    // Built-in: Save writes what the boxes show.
    let ui = build_settings_dialog_for(&saved, (239, 241, 245), &[], UpdateSource::BuiltIn);
    check_box(&ui, "Auto-check for updates").set_value(false);
    check_box(&ui, "Include pre-releases").set_value(false);
    let after = save(&ui);
    if (after.auto_check_updates, after.update_channel) != (false, UpdateChannel::Stable) {
        failures.push(format!(
            "BuiltIn, boxes cleared: Save wrote {}, {:?}; want false, Stable",
            after.auto_check_updates, after.update_channel
        ));
    }
    assert!(
        failures.is_empty(),
        "update boxes and Save:\n{}",
        failures.join("\n")
    );
}
