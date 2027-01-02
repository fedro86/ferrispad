//! Every surface of the main window reads on every built-in theme (T0179):
//! text at WCAG 4.5:1 on what it is drawn on, and glyphs that carry meaning
//! (a close ×, a dirty dot, the scroll arrows) at 3:1 (WCAG 1.4.11).
//!
//! Two kinds of check:
//! - **widgets**: the real main window (`build_main_window`), the start page
//!   and the Find / Replace dialogs, themed as the app themes them, walked
//!   widget by widget: labels on their box (or on the nearest box behind
//!   them), text fields, text displays and their line numbers, lists,
//!   menus and their popups, and FLTK's tooltip;
//! - **drawn colors**: what the tab bar, the terminal and the split view
//!   draw themselves, from the functions that pick those colors.
//!
//! Building windows opens the display: this is its own test binary, with
//! one test function, as `ui_dialogs.rs` explains. It runs on the gates'
//! private Xvfb (T0122).

mod support;

use ferris_pad::app::GroupColor;
use ferris_pad::app::Message;
use ferris_pad::app::domain::settings::{AppSettings, SyntaxTheme, TreePanelPosition};
use ferris_pad::app::services::terminal::grid::DEFAULT_FG;
use ferris_pad::app::services::terminal::vte_handler::ansi_to_color;
use ferris_pad::app::services::window_geometry::ScreenRect;
use ferris_pad::ui::color::{ThemeRgb, wcag_contrast};
use ferris_pad::ui::dialogs::DialogTheme;
use ferris_pad::ui::dialogs::color_picker::build_color_picker;
use ferris_pad::ui::dialogs::find::{build_find_dialog, build_replace_dialog};
use ferris_pad::ui::dialogs::settings_dialog::build_settings_dialog;
use ferris_pad::ui::main_window::build_main_window;
use ferris_pad::ui::start_page::StartPage;
use ferris_pad::ui::tab_bar::{close_mark_color, group_fill, theme_colors_from_bg};
use ferris_pad::ui::terminal_panel::{effective_fg, terminal_background};
use ferris_pad::ui::theme::{
    MENU_HIGHLIGHT_CONTRAST, PanelTheme, Themeable, apply_menu_colors, diff_tab_tint_from_bg,
};
use ferris_pad::ui::toast::ToastLevel;
use fltk::enums::{Color, FrameType};
use fltk::prelude::*;
use fltk::widget::Widget;
use support::ui_layout::display_available;

/// WCAG 2.x minimum for text (1.4.3).
const TEXT: f64 = 4.5;
/// WCAG 2.x minimum for a graphical object that carries meaning (1.4.11).
const GLYPH: f64 = 3.0;

/// Known failures: each is owned by the open ticket that fixes it, or is a
/// user's decision that keeps it. A failure is excused when its line
/// contains every part of an entry. An entry that no longer matches any
/// failure fails the guard, so it cannot outlive its reason.
const EXCEPTIONS: &[(&[&str], &str)] = &[
    // Permanent: the white group name on its pill or chip, at rest and
    // under the pointer. The user chose to keep the original group colors
    // (T0180), so yellow and orange, among others, stay below 4.5:1.
    (
        &[": tab bar ", " group name"],
        "tab group pill text: original colors kept by the user's decision (T0180)",
    ),
];

struct Report {
    failures: Vec<String>,
}

impl Report {
    fn pair(&mut self, min: f64, what: &str, fg: (u8, u8, u8), bg: (u8, u8, u8)) {
        let ratio = wcag_contrast(fg, bg);
        if ratio < min {
            self.failures.push(format!(
                "{what}: {fg:?} on {bg:?} is {ratio:.2}:1 (< {min})"
            ));
        }
    }

    fn colors(&mut self, min: f64, what: &str, fg: Color, bg: Color) {
        self.pair(min, what, fg.to_rgb(), bg.to_rgb());
    }
}

/// Every widget under `group`, depth first, with the color of the nearest
/// box behind it (what a label without a box of its own is drawn on).
fn walk(group: &fltk::group::Group, behind: Color, out: &mut Vec<(Widget, Color)>) {
    for i in 0..group.children() {
        let Some(kid) = group.child(i) else { continue };
        let own = if kid.frame() == FrameType::NoBox {
            behind
        } else {
            kid.color()
        };
        out.push((kid.clone(), behind));
        if let Some(inner) = kid.as_group() {
            walk(&inner, own, out);
        }
    }
}

fn widgets_of(window: &fltk::window::Window) -> Vec<(Widget, Color)> {
    let mut out = Vec::new();
    walk(&window.as_group().unwrap(), window.color(), &mut out);
    out
}

/// The text of every widget in `window` reads on what it is drawn on.
/// `skip` is left out: the main editor, whose text is the syntax theme's own
/// colors (its style table), not the app's.
fn check_widgets(
    window: &fltk::window::Window,
    name: &str,
    skip: Option<&Widget>,
    report: &mut Report,
) {
    use fltk::{browser, button, frame, input, menu, text};
    for (w, behind) in widgets_of(window) {
        if skip.is_some_and(|s| s.as_widget_ptr() == w.as_widget_ptr()) {
            continue;
        }
        let label = w.label();
        let what = |part: &str| format!("{name}: {part} {label:?}");
        if let Some(m) = menu::MenuBar::from_dyn_widget(&w)
            .map(|m| m.as_base_widget())
            .or_else(|| menu::MenuButton::from_dyn_widget(&w).map(|m| m.as_base_widget()))
            .or_else(|| menu::Choice::from_dyn_widget(&w).map(|m| m.as_base_widget()))
        {
            let m = unsafe { menu::MenuButton::from_widget_ptr(m.as_widget_ptr()) };
            report.colors(TEXT, &what("menu items"), m.text_color(), m.color());
            report.colors(
                TEXT,
                &what("menu item under the pointer"),
                m.text_color(),
                m.selection_color(),
            );
            report.colors(
                MENU_HIGHLIGHT_CONTRAST,
                &what("the highlighted row"),
                m.selection_color(),
                m.color(),
            );
            continue;
        }
        if let Some(i) = input::Input::from_dyn_widget(&w) {
            report.colors(TEXT, &what("typed text"), i.text_color(), i.color());
        } else if let Some(t) = text::TextDisplay::from_dyn_widget(&w).or_else(|| {
            text::TextEditor::from_dyn_widget(&w)
                .map(|e| unsafe { text::TextDisplay::from_widget_ptr(e.as_widget_ptr()) })
        }) {
            report.colors(TEXT, &what("text"), t.text_color(), t.color());
            if t.linenumber_width() > 0 {
                report.colors(
                    TEXT,
                    &what("line numbers"),
                    t.linenumber_fgcolor(),
                    t.linenumber_bgcolor(),
                );
            }
        } else if let Some(b) = browser::Browser::from_dyn_widget(&w).or_else(|| {
            browser::HoldBrowser::from_dyn_widget(&w)
                .map(|h| unsafe { browser::Browser::from_widget_ptr(h.as_widget_ptr()) })
        }) {
            for line in 1..=b.size() {
                let entry = b.text(line).unwrap_or_default();
                let fg = entry
                    .strip_prefix("@C")
                    .and_then(|rest| {
                        let digits: String =
                            rest.chars().take_while(char::is_ascii_digit).collect();
                        digits.parse::<u32>().ok()
                    })
                    .map(Color::from_rgbi)
                    .unwrap_or(Color::Foreground);
                report.colors(
                    TEXT,
                    &format!("{name}: list entry {entry:?}"),
                    fg,
                    b.color(),
                );
            }
        }
        if label.trim().is_empty() || w.as_group().is_some() {
            continue;
        }
        let inside = frame::Frame::from_dyn_widget(&w).is_some()
            || button::Button::from_dyn_widget(&w).is_some();
        if !inside && button::CheckButton::from_dyn_widget(&w).is_none() {
            continue;
        }
        let bg = if w.frame() == FrameType::NoBox
            || button::CheckButton::from_dyn_widget(&w).is_some()
        {
            behind
        } else {
            w.color()
        };
        report.colors(TEXT, &what("label"), w.label_color(), bg);
    }
}

/// The colors of `syntax`'s theme, with the matching dark flag.
fn panel_theme_of(syntax: SyntaxTheme) -> PanelTheme {
    let bg = syntax.background();
    PanelTheme {
        is_dark: DialogTheme::from_theme_bg(bg).is_dark(),
        bg,
    }
}

/// What the tab bar draws itself (`draw_tab_bar`).
fn check_tab_bar(theme: PanelTheme, name: &str, report: &mut Report) {
    let c = theme_colors_from_bg(&ThemeRgb::from_tuple(theme.bg));
    let n = |part: &str| format!("{name}: tab bar {part}");
    report.colors(TEXT, &n("active tab title"), c.active_text, c.active_bg);
    report.colors(
        TEXT,
        &n("inactive tab title"),
        c.inactive_text,
        c.inactive_bg,
    );
    // The × of a tab the pointer is not on is in the inactive text color.
    report.colors(
        GLYPH,
        &n("× on the active tab"),
        c.inactive_text,
        c.active_bg,
    );
    report.colors(
        GLYPH,
        &n("× on an inactive tab"),
        c.inactive_text,
        c.inactive_bg,
    );
    // The × under the pointer, on its hover square, of an active and of
    // an inactive tab (`close_mark_color`, T0180).
    report.colors(
        GLYPH,
        &n("× under the pointer"),
        close_mark_color(&c, c.active_text, true, true),
        c.close_hover_bg,
    );
    report.colors(
        GLYPH,
        &n("× (inactive tab) under the pointer"),
        close_mark_color(&c, c.inactive_text, true, true),
        c.close_hover_bg,
    );
    report.colors(GLYPH, &n("\"+\""), c.inactive_text, c.active_bg);
    report.colors(
        GLYPH,
        &n("\"+\" under the pointer"),
        c.active_text,
        c.close_hover_bg,
    );
    report.colors(GLYPH, &n("scroll arrow"), c.inactive_text, c.inactive_bg);
    report.colors(
        GLYPH,
        &n("scroll arrow under the pointer"),
        c.active_text,
        c.close_hover_bg,
    );
    let tint = diff_tab_tint_from_bg(theme.bg, theme.is_dark);
    report.colors(TEXT, &n("active diff tab title"), c.active_text, tint);
    // Group pills and collapsed chips: white text on `group_fill` (T0180).
    for g in GroupColor::ALL {
        for (state, hovered) in [("", false), (" under the pointer", true)] {
            report.colors(
                TEXT,
                &n(&format!("{g:?} group name{state}")),
                Color::White,
                group_fill(g, theme.is_dark, hovered),
            );
        }
    }
}

/// What the split (diff) view draws: the text on the diff line backgrounds
/// (`SplitPanel::apply_theme`'s style table, literals mirrored here).
fn check_split_lines(theme: PanelTheme, name: &str, report: &mut Report) {
    let dt = DialogTheme::from_theme_bg(theme.bg);
    type Rgb = (u8, u8, u8);
    // (line, dark background, light background)
    let lines: [(&str, Rgb, Rgb); 5] = [
        ("added", (20, 60, 20), (200, 255, 200)),
        ("removed", (60, 20, 20), (255, 200, 200)),
        ("modified", (60, 50, 10), (255, 255, 200)),
        ("added span", (40, 100, 40), (150, 255, 150)),
        ("removed span", (100, 40, 40), (255, 150, 150)),
    ];
    for (line, dark, light) in lines {
        let bg = if dt.is_dark() { dark } else { light };
        report.pair(
            TEXT,
            &format!("{name}: split view text on a {line} line"),
            dt.text.to_rgb(),
            bg,
        );
    }
}

/// What the terminal draws: the default text (no color set) and the whole
/// 256-color palette, on the terminal's background, through the panel's
/// own functions (T0181).
fn check_terminal(theme: PanelTheme, name: &str, report: &mut Report) {
    let bg = terminal_background(theme.is_dark, theme.bg);
    let default_text = effective_fg(DEFAULT_FG, Color::TransparentBg, bg);
    report.pair(
        TEXT,
        &format!("{name}: terminal default text"),
        default_text.to_rgb(),
        bg.to_rgb(),
    );
    for idx in 0..=255u8 {
        let fg = effective_fg(ansi_to_color(idx), Color::TransparentBg, bg);
        report.pair(
            TEXT,
            &format!("{name}: terminal ANSI {idx}"),
            fg.to_rgb(),
            bg.to_rgb(),
        );
    }
}

#[test]
fn every_surface_reads_on_every_theme() {
    if !display_available() {
        return;
    }
    let (sender, _receiver) = fltk::app::channel::<Message>();
    let mut report = Report {
        failures: Vec::new(),
    };
    let mut main = build_main_window(
        true,
        &sender,
        TreePanelPosition::Left,
        ScreenRect {
            x: 0,
            y: 0,
            w: 1100,
            h: 740,
        },
    );
    main.wind.end();

    for syntax in SyntaxTheme::all() {
        let theme = panel_theme_of(*syntax);
        let name = format!("{syntax:?}");
        let dt = DialogTheme::from_theme_bg(theme.bg);
        // As `AppState::apply_theme_to_owned_widgets` and
        // `dispatch::retheme_panels` do.
        ferris_pad::ui::theme::apply_theme(
            &mut main.wind,
            &mut main.menu,
            Some(&mut main.update_banner_frame),
            theme.is_dark,
            theme.bg,
        );
        main.update_banner_frame
            .set_label("A new version is available");
        if let Some(tab_bar) = main.tab_bar.as_mut() {
            tab_bar.apply_theme(theme);
        }
        main.split_panel.apply_theme(theme);
        main.diagnostic_panel.apply_theme(theme);
        main.tree_panel.apply_theme(theme);
        main.terminal_panel.apply_theme(theme);
        main.status_bar.apply_theme(theme);
        main.toast.apply_theme(theme);
        apply_menu_colors(theme);

        let editor = main.editor_container.editor().as_base_widget();
        check_widgets(
            &main.wind,
            &format!("main window, {name}"),
            Some(&editor),
            &mut report,
        );
        for level in [
            ToastLevel::Success,
            ToastLevel::Info,
            ToastLevel::Warning,
            ToastLevel::Error,
        ] {
            main.toast.show(level, "Saved");
            let t = main.toast.widget();
            report.colors(
                TEXT,
                &format!("{name}: toast {level:?}"),
                t.label_color(),
                t.color(),
            );
        }
        // FLTK's tooltip, over any widget with one.
        report.colors(
            TEXT,
            &format!("{name}: tooltip"),
            fltk::misc::Tooltip::text_color(),
            fltk::misc::Tooltip::color(),
        );

        // The start page, as `sync_start_page` builds it.
        let page_window = fltk::window::Window::new(0, 0, 1100, 740, "start page");
        let mut page = StartPage::new();
        page_window.end();
        page.show(
            sender,
            theme.bg,
            "default",
            &["/home/someone/notes.txt".to_string()],
        );
        check_widgets(
            &page_window,
            &format!("start page, {name}"),
            None,
            &mut report,
        );
        // Hover states the walk cannot see.
        report.colors(
            TEXT,
            &format!("{name}: start page button under the pointer"),
            dt.text,
            dt.tab_active_bg,
        );
        report.colors(
            TEXT,
            &format!("{name}: start page wiki button"),
            Color::White,
            dt.accent,
        );
        report.colors(
            TEXT,
            &format!("{name}: start page wiki button under the pointer"),
            Color::White,
            dt.accent_hover,
        );
        fltk::window::Window::delete(page_window);

        // The Settings dialog, for its choices.
        let settings = build_settings_dialog(&AppSettings::default(), theme.bg, &[]);
        check_widgets(
            &settings.dialog,
            &format!("Settings, {name}"),
            None,
            &mut report,
        );
        fltk::window::Window::delete(settings.dialog);

        // The color picker, for the mode choice FLTK's color chooser has.
        let (picker, _) = build_color_picker(theme.bg, "Color", (120, 60, 20));
        check_widgets(&picker, &format!("Color picker, {name}"), None, &mut report);
        fltk::window::Window::delete(picker);

        // The two menus of FLTK's file chooser, as `file_dialogs` styles them.
        let chooser = fltk::window::Window::new(0, 0, 200, 100, "file chooser");
        let mut show = fltk::menu::Choice::new(0, 0, 90, 25, "Show");
        let mut favorites = fltk::menu::MenuButton::new(100, 0, 90, 25, "Favorites");
        chooser.end();
        dt.style_foreign_menu(&mut show);
        dt.style_foreign_menu_button(&mut favorites);
        check_widgets(
            &chooser,
            &format!("File chooser, {name}"),
            None,
            &mut report,
        );
        fltk::window::Window::delete(chooser);

        // Find and Replace.
        let find = build_find_dialog(&dt);
        check_widgets(
            &find.dialog_win,
            &format!("Find, {name}"),
            None,
            &mut report,
        );
        fltk::window::Window::delete(find.dialog_win);
        let replace = build_replace_dialog(&dt);
        check_widgets(
            &replace.dialog_win,
            &format!("Replace, {name}"),
            None,
            &mut report,
        );
        fltk::window::Window::delete(replace.dialog_win);

        check_tab_bar(theme, &name, &mut report);
        check_split_lines(theme, &name, &mut report);
        check_terminal(theme, &name, &mut report);
    }
    report.failures.dedup();
    let excused = |line: &str, parts: &[&str]| parts.iter().all(|p| line.contains(p));
    // Stale entries are collected apart and added after the excused
    // failures are dropped: their message names the entry's parts, so it
    // would excuse itself (T0179 review).
    let stale: Vec<String> = EXCEPTIONS
        .iter()
        .filter(|(parts, _)| !report.failures.iter().any(|f| excused(f, parts)))
        .map(|(parts, ticket)| {
            format!("exception {parts:?} ({ticket}) matches no failure any more: delete it")
        })
        .collect();
    report
        .failures
        .retain(|f| !EXCEPTIONS.iter().any(|(parts, _)| excused(f, parts)));
    report.failures.extend(stale);
    assert!(
        report.failures.is_empty(),
        "{} failure(s):\n{}",
        report.failures.len(),
        report.failures.join("\n")
    );
}
