//! The main window's side panels follow the theme like the dialogs (T0179):
//! the tree panel and the diagnostics panel, built in a real window, pass
//! the dialogs' themed-component guard (`unthemed_widgets`) on every
//! built-in theme, and their text reads (WCAG 4.5:1) on what it is drawn
//! on: labels, the tree's search box while you type in it, and the
//! diagnostics list's entries.
//!
//! Building windows opens the display: this is its own test binary, with
//! one test function, as `ui_dialogs.rs` explains. It runs on the gates'
//! private Xvfb (T0122).

mod support;

use ferris_pad::app::Message;
use ferris_pad::app::domain::settings::SyntaxTheme;
use ferris_pad::app::plugins::{Diagnostic, DiagnosticLevel};
use ferris_pad::ui::color::wcag_contrast;
use ferris_pad::ui::diagnostic_panel::DiagnosticPanel;
use ferris_pad::ui::dialogs::DialogTheme;
use ferris_pad::ui::theme::{PanelTheme, Themeable};
use ferris_pad::ui::tree_panel::TreePanel;
use fltk::enums::{Color, Event};
use fltk::prelude::*;
use fltk::widget::Widget;
use fltk::window::Window;
use support::ui_layout::{display_available, unthemed_widgets};

/// WCAG 2.x minimum for text (1.4.3).
const TEXT_CONTRAST: f64 = 4.5;

/// Every widget under `group`, depth first.
fn widgets_of(group: &fltk::group::Group, out: &mut Vec<Widget>) {
    for i in 0..group.children() {
        let Some(kid) = group.child(i) else { continue };
        if let Some(inner) = kid.as_group() {
            widgets_of(&inner, out);
        }
        out.push(kid);
    }
}

fn all_widgets(window: &Window) -> Vec<Widget> {
    let mut out = Vec::new();
    widgets_of(&window.as_group().unwrap(), &mut out);
    out
}

/// `what` fails when `fg` on `bg` is below the text contrast.
fn check(failures: &mut Vec<String>, what: String, fg: Color, bg: Color) {
    let ratio = wcag_contrast(fg.to_rgb(), bg.to_rgb());
    if ratio < TEXT_CONTRAST {
        failures.push(format!(
            "{what}: {:?} on {:?} is {ratio:.2}:1",
            fg.to_rgb(),
            bg.to_rgb()
        ));
    }
}

/// Labels drawn inside their widget (frames, buttons) read on its color.
fn label_contrast(window: &Window, name: &str, failures: &mut Vec<String>) {
    for w in all_widgets(window) {
        let label = w.label();
        if label.trim().is_empty() || w.as_group().is_some() {
            continue;
        }
        let inside = fltk::frame::Frame::from_dyn_widget(&w).is_some()
            || fltk::button::Button::from_dyn_widget(&w).is_some();
        if inside {
            check(
                failures,
                format!("{name}: label {label:?}"),
                w.label_color(),
                w.color(),
            );
        }
    }
}

/// The browser's entries, in their `@C<n>` color (an FLTK color: a palette
/// index or an RGB value) or FLTK's foreground, read on the browser.
fn browser_contrast(window: &Window, name: &str, failures: &mut Vec<String>) {
    for w in all_widgets(window) {
        let Some(list) = fltk::browser::HoldBrowser::from_dyn_widget(&w) else {
            continue;
        };
        for line in 1..=list.size() {
            let Some(text) = list.text(line) else {
                continue;
            };
            let color = text
                .strip_prefix("@C")
                .and_then(|rest| {
                    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                    digits.parse::<u32>().ok()
                })
                .map(Color::from_rgbi)
                // FLTK's browser text is the global foreground.
                .unwrap_or(Color::Foreground);
            check(
                failures,
                format!("{name}: list entry {text:?}"),
                color,
                list.color(),
            );
        }
    }
}

/// The tree panel's search box.
fn search_box(window: &Window) -> fltk::input::Input {
    all_widgets(window)
        .iter()
        .find_map(fltk::input::Input::from_dyn_widget)
        .expect("the tree panel has a search box")
}

/// The search box shows typed text in the theme's text color, readable on
/// the box.
fn check_typed_text(
    input: &fltk::input::Input,
    name: &str,
    theme: &DialogTheme,
    failures: &mut Vec<String>,
) {
    // Compared as RGB: the same color can be held as an index or a value.
    if input.text_color().to_rgb() != theme.text.to_rgb() {
        failures.push(format!(
            "{name}: search box text while typing {:?} != theme text {:?}",
            input.text_color().to_rgb(),
            theme.text.to_rgb()
        ));
    }
    check(
        failures,
        format!("{name}: search box text while typing"),
        input.text_color(),
        input.color(),
    );
}

/// The colors of `syntax`'s theme, with its own dark flag.
fn themes_of(syntax: SyntaxTheme) -> (DialogTheme, PanelTheme) {
    let bg = syntax.background();
    let theme = DialogTheme::from_theme_bg(bg);
    let panel_theme = PanelTheme {
        is_dark: theme.is_dark(),
        bg,
    };
    (theme, panel_theme)
}

/// A built-in theme of the opposite brightness: what a theme switch comes
/// from (T0179 review).
fn opposite_of(theme: &DialogTheme) -> PanelTheme {
    SyntaxTheme::all()
        .iter()
        .map(|s| themes_of(*s))
        .find(|(other, _)| other.is_dark() != theme.is_dark())
        .expect("the built-in themes are light and dark")
        .1
}

fn diagnostic(level: DiagnosticLevel) -> Diagnostic {
    Diagnostic {
        line: 3,
        column: Some(7),
        message: "unused variable".into(),
        level,
        source: "lint".into(),
        fix_message: None,
        url: None,
    }
}

#[test]
fn side_panels_follow_the_theme() {
    if !display_available() {
        return;
    }
    let (sender, _receiver) = fltk::app::channel::<Message>();
    let mut failures = Vec::new();

    let tree_window = Window::new(0, 0, 300, 400, "tree panel");
    let mut tree = TreePanel::new(sender);
    tree_window.end();
    // Shown, as when a plugin opens it: the guard checks visible widgets.
    tree.widget().clone().show();

    let diag_window = Window::new(0, 0, 600, 160, "diagnostics panel");
    let mut diag = DiagnosticPanel::new(sender);
    diag_window.end();

    for syntax in SyntaxTheme::all() {
        let (theme, panel_theme) = themes_of(*syntax);
        let other = opposite_of(&theme);
        let name = format!("{syntax:?}");
        // As `dispatch::retheme_panels` does after re-theming the panels.
        let (r, g, b) = ferris_pad::ui::theme::menu_foreground(panel_theme);
        fltk::app::foreground(r, g, b);

        tree.apply_theme(panel_theme);
        let tree_name = format!("tree panel, {name}");
        failures.extend(unthemed_widgets(&tree_window, &tree_name, &theme, |_| {
            false
        }));
        label_contrast(&tree_window, &tree_name, &mut failures);
        // Typing: a click focuses the box, and its handler clears the
        // placeholder.
        let mut input = search_box(&tree_window);
        input.handle_event(Event::Focus);
        check_typed_text(&input, &tree_name, &theme, &mut failures);
        input.handle_event(Event::Unfocus);
        // Typing under the opposite theme, then switching to this one while
        // the box is focused.
        tree.apply_theme(other);
        input.handle_event(Event::Focus);
        tree.apply_theme(panel_theme);
        check_typed_text(
            &input,
            &format!("{tree_name} (switched while focused)"),
            &theme,
            &mut failures,
        );
        input.handle_event(Event::Unfocus);
        // Left empty, the box shows the placeholder again, in this theme's
        // placeholder color, readable on the box.
        if input.text_color().to_rgb() != theme.placeholder().to_rgb() {
            failures.push(format!(
                "{tree_name}: search placeholder {:?} != theme placeholder {:?}",
                input.text_color().to_rgb(),
                theme.placeholder().to_rgb()
            ));
        }
        check(
            &mut failures,
            format!("{tree_name}: search placeholder"),
            input.text_color(),
            input.color(),
        );

        let states: [(&str, Vec<Diagnostic>); 4] = [
            ("all passed", vec![]),
            (
                "errors",
                vec![
                    diagnostic(DiagnosticLevel::Error),
                    diagnostic(DiagnosticLevel::Warning),
                    diagnostic(DiagnosticLevel::Info),
                    diagnostic(DiagnosticLevel::Hint),
                ],
            ),
            ("warnings", vec![diagnostic(DiagnosticLevel::Warning)]),
            ("info", vec![diagnostic(DiagnosticLevel::Info)]),
        ];
        for (state, diagnostics) in states {
            // The diagnostics arrive after the theme ("theme first"), or the
            // theme switches from the opposite one while they are shown
            // ("theme after"): the entries must be re-colored.
            for order in ["theme first", "theme after"] {
                if order == "theme first" {
                    diag.apply_theme(panel_theme);
                    diag.update_diagnostics(diagnostics.clone());
                } else {
                    diag.apply_theme(other);
                    diag.update_diagnostics(diagnostics.clone());
                    diag.apply_theme(panel_theme);
                }
                let diag_name = format!("diagnostics panel ({state}, {order}), {name}");
                failures.extend(unthemed_widgets(&diag_window, &diag_name, &theme, |_| {
                    false
                }));
                label_contrast(&diag_window, &diag_name, &mut failures);
                browser_contrast(&diag_window, &diag_name, &mut failures);
            }
        }
    }
    failures.dedup();
    assert!(
        failures.is_empty(),
        "{} failure(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
}
