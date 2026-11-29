//! T0145: a font size can be typed digit by digit. The Settings dialog's
//! Font Size field accepts any digits while the user types, and applies its
//! 6–96 range only when the value is committed (leaving the field, Enter,
//! Save). It builds the real dialog, so it needs a display: it is skipped
//! without one unless `FERRISPAD_REQUIRE_UI_TESTS=1` (CI and the gates run
//! it under xvfb-run).
//!
//! One test function on purpose: fltk-rs pins its "UI thread" to the first
//! thread that creates a window.

mod support;

use ferris_pad::app::AppSettings;
use ferris_pad::ui::dialogs::settings_dialog::build_settings_dialog;
use fltk::enums::Event;
use fltk::prelude::*;
use support::ui_layout::display_available;

#[test]
fn ranged_number_field_takes_digits_in_order_and_clamps_on_commit() {
    if !display_available() {
        return;
    }
    let ui = build_settings_dialog(&AppSettings::default(), (239, 241, 245), &[]);
    let mut size = ui.font_size_input.clone();

    // Typing "18" key by key: `insert` goes through FLTK's own edit path,
    // which runs the field's Changed callback like a keystroke does.
    size.set_value("");
    size.insert("1").unwrap();
    assert_eq!(size.value(), "1", "after typing \"1\"");
    size.insert("8").unwrap();
    assert_eq!(size.value(), "18", "after typing \"1\", \"8\"");

    // Leaving the field commits the value: below the range becomes 6.
    size.set_value("3");
    size.handle_event(Event::Unfocus);
    assert_eq!(size.value(), "6", "\"3\" after leaving the field");

    // Above the range becomes 96; an empty field goes back to the last
    // committed value.
    size.set_value("200");
    size.handle_event(Event::Unfocus);
    assert_eq!(size.value(), "96", "\"200\" after leaving the field");
    size.set_value("");
    size.handle_event(Event::Unfocus);
    assert_eq!(size.value(), "96", "an empty field after leaving it");
}
