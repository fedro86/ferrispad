//! What FLTK draws a menu without a widget in (T0276), the one a right click
//! opens in a text: its global colors, read back after a theme change.
//!
//! In a binary of its own, as one test: these colors are global to the
//! process, and the unit tests of the library run next to each other.

mod support;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ferris_pad::app::controllers::theme_manager::ThemeManagerModel;
use ferris_pad::app::domain::settings::{SyntaxTheme, ThemeRef};
use ferris_pad::app::services::custom_themes::ThemeStore;
use ferris_pad::ui::color::{fltk_rgb, wcag_contrast};
use ferris_pad::ui::contrast;
use ferris_pad::ui::dialogs::theme_manager::show_theme_manager;
use ferris_pad::ui::theme::{
    MENU_HIGHLIGHT_CONTRAST, PanelTheme, apply_menu_colors, apply_syntax_theme_colors,
    derived_editor_colors,
};
use fltk::enums::Color;
use fltk::prelude::*;
use support::ui_layout::display_available;

#[test]
fn fltks_global_colors_make_a_clear_menu() {
    if !display_available() {
        return;
    }
    contrast::install();
    let failures = [menus_without_a_widget(), after_the_theme_manager()].concat();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// For every built-in theme and a sweep of grays: the highlighted row is told
/// from the menu, the text FLTK draws reads on both, and the marks of check
/// and radio buttons keep their dark blue.
fn menus_without_a_widget() -> Vec<String> {
    let mut bgs: Vec<(String, (u8, u8, u8))> = SyntaxTheme::all()
        .iter()
        .map(|t| (format!("{t:?}"), t.background()))
        .collect();
    let grays = (0..=255).step_by(15).chain([127, 130]);
    bgs.extend(grays.map(|v| (format!("gray {v}"), (v, v, v))));
    let navy = fltk_rgb(0, 0, 128);
    let mut editor = fltk::text::TextEditor::default();
    let mut failures = Vec::new();
    for (theme, bg) in bgs {
        apply_syntax_theme_colors(&mut editor, &derived_editor_colors(bg, (128, 128, 128)));
        apply_menu_colors(PanelTheme { is_dark: true, bg });
        let (menu, row, text) = (Color::Background, Color::Selection, Color::Foreground);
        // As `Fl_Menu_Item::draw` picks it.
        let text_on_row = Color::contrast(text, row);
        for (what, min, a, b) in [
            ("row on menu", MENU_HIGHLIGHT_CONTRAST, row, menu),
            ("text", 4.5, text, menu),
            ("text on row", 4.5, text_on_row, row),
        ] {
            let (a, b) = (a.to_rgb(), b.to_rgb());
            let ratio = wcag_contrast(a, b);
            if ratio < min {
                failures.push(format!("{theme}: {what} {a:?} on {b:?} {ratio:.2}:1"));
            }
        }
        for (what, mark, want) in [
            ("a", row, navy),
            ("a disabled", row.inactive(), navy.inactive()),
        ] {
            let drawn = Color::contrast(mark, Color::Background2).to_rgb();
            if drawn != want.to_rgb() {
                failures.push(format!("{theme}: {what} mark is drawn in {drawn:?}"));
            }
        }
    }
    fltk::app::delete_widget(editor);
    failures
}

/// The theme manager puts back the highlight of the window behind it: after
/// each preview, which sets the one of the theme it shows, and when it closes.
fn after_the_theme_manager() -> Vec<String> {
    let behind = (1, 2, 3);
    let set = |(r, g, b)| fltk::app::set_selection_color(r, g, b);
    let preview = move || set((200, 0, 0));

    // A custom theme with a color of its own, shown: Reset previews it.
    let dir = tempfile::tempdir().unwrap();
    let mut store = ThemeStore::empty(dir.path().to_path_buf());
    let dark = SyntaxTheme::Base16OceanDark;
    let custom = store.clone_from(&dark.into(), "mine").unwrap();
    let shown = ThemeRef::Custom(custom);
    let light = SyntaxTheme::Base16OceanLight;
    let model = ThemeManagerModel::new(store, light.into(), dark.into(), true, shown);

    set(behind);
    let previewed = Rc::new(Cell::new(false));
    let after_preview = Rc::new(RefCell::new(None));
    let (done, seen) = (previewed.clone(), after_preview.clone());
    let mut clicked = false;
    let watch = fltk::app::add_timeout3(0.05, move |timeout| {
        if let Some(mut window) = fltk::app::modal() {
            if !clicked {
                clicked = true;
                reset_button(&window).do_callback();
            } else if done.get() {
                *seen.borrow_mut() = Some(Color::Selection.to_rgb());
                // Closed with the colors of a preview still set.
                preview();
                window.hide();
                return;
            }
        }
        fltk::app::repeat_timeout3(0.05, timeout);
    });
    show_theme_manager(dark.background(), model, |_, _| {
        preview();
        previewed.set(true);
    });
    fltk::app::remove_timeout3(watch);

    let closed = Some(Color::Selection.to_rgb());
    [
        ("after a preview", after_preview.take()),
        ("when it closes", closed),
    ]
    .into_iter()
    .filter(|(_, highlight)| *highlight != Some(behind))
    .map(|(when, highlight)| format!("theme manager, {when}: {highlight:?}, not {behind:?}"))
    .collect()
}

/// The first color's Reset button.
fn reset_button(window: &impl GroupExt) -> fltk::widget::Widget {
    (0..window.children())
        .filter_map(|i| window.child(i))
        .find(|w| w.label() == "Reset")
        .unwrap()
}
