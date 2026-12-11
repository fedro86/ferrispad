//! Plugin permission approval dialog.
//!
//! Shows a modal dialog asking the user to approve commands that a plugin
//! wants to execute. This implements the browser-style permission model
//! for the plugin sandbox.

use fltk::{button::CheckButton, frame::Frame, group::Group, prelude::*, window::Window};
use std::cell::RefCell;
use std::rc::Rc;

use super::DialogTheme;

/// Request for permission approval
pub struct PermissionRequest {
    /// Name of the plugin requesting permissions
    pub plugin_name: String,
    /// Plugin description (if available)
    pub description: String,
    /// Commands the plugin wants to execute
    pub commands: Vec<String>,
}

/// Result of the permission dialog
#[derive(Debug, Clone)]
pub enum ApprovalResult {
    /// User approved these specific commands
    Approved(Vec<String>),
    /// User denied all permissions (plugin will be disabled)
    Denied,
    /// User closed the dialog without deciding
    Cancelled,
}

// Layout constants matching settings_dialog.rs style
const DIALOG_WIDTH: i32 = 400;
const MARGIN: i32 = 15;
const LABEL_HEIGHT: i32 = 20;
const ITEM_HEIGHT: i32 = 22;
const BUTTON_WIDTH: i32 = 80;
const BUTTON_HEIGHT: i32 = 28;
const SECTION_GAP: i32 = 15;
/// Room a check button's box takes left of its label.
const CHECK_BOX_W: i32 = 25;
/// The check buttons' indent inside the content column, and the room left
/// on their right.
const COMMAND_INDENT: i32 = 20;
/// The widest the dialog grows to show a name or a command on one line.
const MAX_DIALOG_WIDTH: i32 = 640;
/// The size the description and the warning are drawn in, and the
/// description measured in.
const SMALL_LABEL_SIZE: i32 = 11;

/// What the prompt shows for `request`, computed before any widget exists so
/// the rules can be tested without FLTK.
pub(crate) struct PromptLabels {
    /// Width of the content column.
    pub col_width: i32,
    /// The title label, as given to FLTK.
    pub title: String,
    /// The description label, as given to FLTK.
    pub description: String,
    /// One check-button label per command, as given to FLTK.
    pub commands: Vec<String>,
    /// The description's tooltip: its full text.
    pub tooltip: String,
}

/// What is granted is never cut or hidden. The plugin's name and every
/// command come from its manifest, untrusted free text of any length:
/// - the column grows to show them on one line each, up to
///   [`MAX_DIALOG_WIDTH`]; past that they wrap ([`super::wrap_lines`], which
///   drops nothing);
/// - FLTK's label specials show as themselves: '@' everywhere, '&' in the
///   check buttons ("R&D@x" used to draw as "RD");
/// - only the description, which grants nothing, is cut with "...".
///
/// `measure` is a label's width in the dialog's font, `measure_description`
/// in the description's smaller one ([`SMALL_LABEL_SIZE`]).
pub(crate) fn prompt_labels(
    request: &PermissionRequest,
    measure: impl Fn(&str) -> i32,
    measure_description: impl Fn(&str) -> i32,
) -> PromptLabels {
    let title_text = format!("\"{}\" wants to execute:", request.plugin_name);
    let title_w = |s: &str| measure(&super::escape_symbols(s));
    let command_w = |s: &str| measure(&crate::ui::menu::escape_label_text(s)) + CHECK_BOX_W;

    // As wide as the name and the commands need on one line, within bounds.
    let needed = request
        .commands
        .iter()
        .map(|cmd| command_w(cmd) + COMMAND_INDENT)
        .chain([title_w(&title_text)])
        .max()
        .unwrap_or(0);
    let col_width = needed.clamp(DIALOG_WIDTH - 2 * MARGIN, MAX_DIALOG_WIDTH - 2 * MARGIN);

    let title = super::wrap_lines(&title_text, col_width, title_w).join("\n");
    let commands = request
        .commands
        .iter()
        .map(|cmd| {
            let lines = super::wrap_lines(cmd, col_width - COMMAND_INDENT, command_w);
            crate::ui::menu::escape_label_text(&lines.join("\n"))
        })
        .collect();
    // The description informs only: one line, cut with "..." to the column.
    // A line break or an invisible character would draw over the prompt.
    let tooltip: String = request
        .description
        .chars()
        .map(|c| {
            if c.is_control() || crate::app::plugins::security::is_invisible_char(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut description = tooltip.clone();
    let mut keep = description.chars().count();
    while keep > 3 && measure_description(&super::escape_symbols(&description)) > col_width {
        keep -= 1;
        let cut: String = tooltip.chars().take(keep - 3).collect();
        description = format!("{}...", cut.trim_end());
    }
    PromptLabels {
        col_width,
        title: super::escape_symbols(&title),
        description: super::escape_symbols(&description),
        commands,
        tooltip,
    }
}

/// Height of a label of `label`'s line count, at least `min`.
fn label_height(label: &str, min: i32, line_h: i32) -> i32 {
    (label.lines().count() as i32 * line_h + 4).max(min)
}

/// The prompt's height for `labels`, with `line_h` the font's line height.
pub(crate) fn prompt_height(labels: &PromptLabels, line_h: i32) -> i32 {
    let desc_height = if labels.tooltip.is_empty() {
        0
    } else {
        LABEL_HEIGHT + 5
    };
    let commands_height: i32 = labels
        .commands
        .iter()
        .map(|label| label_height(label, ITEM_HEIGHT, line_h))
        .sum();
    MARGIN
        + label_height(&labels.title, LABEL_HEIGHT, line_h)
        + 5
        + desc_height
        + commands_height
        + SECTION_GAP
        + LABEL_HEIGHT
        + SECTION_GAP
        + BUTTON_HEIGHT
        + MARGIN
}

/// The permission request dialog's window and widgets, built but not shown
/// (a seam for the layout tests).
pub struct PermissionDialogUi {
    pub dialog: Window,
    pub checkboxes: Vec<CheckButton>,
    pub deny_btn: fltk::button::Button,
    pub allow_btn: fltk::button::Button,
}

/// Build the permission request dialog for `request`.
pub fn build_permission_dialog(
    theme: &DialogTheme,
    request: &PermissionRequest,
) -> PermissionDialogUi {
    let size = fltk::app::font_size();
    let labels = prompt_labels(
        request,
        |s| super::label_width(s, size),
        |s| super::label_width(s, SMALL_LABEL_SIZE),
    );
    let line_h = super::line_height(size);
    let dialog_width = labels.col_width + 2 * MARGIN;
    // A wrapped label grows by one line height per line.
    let title_h = label_height(&labels.title, LABEL_HEIGHT, line_h);
    let row_heights: Vec<i32> = labels
        .commands
        .iter()
        .map(|label| label_height(label, ITEM_HEIGHT, line_h))
        .collect();
    let has_description = !labels.tooltip.is_empty();
    let commands_height: i32 = row_heights.iter().sum();
    let dialog_height = prompt_height(&labels, line_h);

    // Built top-level even if another group is current (T0058).
    let top_level = super::TopLevelScope::new();
    let mut dialog = Window::default()
        .with_size(dialog_width, dialog_height.max(200))
        .with_label("Plugin Permission Request")
        .center_screen();
    dialog.set_color(theme.bg);

    // Buttons row, right aligned at the bottom like settings_dialog.
    let btn_y = dialog_height - MARGIN - BUTTON_HEIGHT;

    // Main content group - exactly like settings_dialog. It ends where the
    // warning line ends, SECTION_GAP above the buttons, so it does not run
    // under them (T0110).
    let mut _vpack = Group::default()
        .with_size(dialog_width - 20, btn_y - SECTION_GAP - 10)
        .with_pos(10, 10);
    _vpack.set_color(theme.bg);

    let mut y = MARGIN;
    let col_width = labels.col_width;

    // Title label
    let mut title = Frame::default()
        .with_pos(MARGIN, y)
        .with_size(col_width, title_h)
        .with_label(&labels.title)
        .with_align(fltk::enums::Align::Left | fltk::enums::Align::Inside);
    title.set_label_color(theme.text);
    y += title_h + 5;

    // Description (if available)
    if has_description {
        let mut desc = Frame::default()
            .with_pos(MARGIN, y)
            .with_size(col_width, LABEL_HEIGHT);
        // T0167's description: one line, elided to the column, the full text
        // (sanitized) in the tooltip. It replaces T0110's fit_text.
        desc.set_label(&labels.description);
        desc.set_tooltip(&labels.tooltip);
        desc.set_label_size(SMALL_LABEL_SIZE);
        desc.set_label_color(theme.text_dim);
        desc.set_align(fltk::enums::Align::Left | fltk::enums::Align::Inside);
        y += LABEL_HEIGHT + 5;
    }

    // Checkboxes group - like theme_group in settings
    let mut cb_group = Group::default()
        .with_pos(MARGIN + 10, y)
        .with_size(col_width - 10, commands_height);
    cb_group.set_color(theme.bg);

    let mut checkboxes: Vec<CheckButton> = Vec::new();
    for (label, h) in labels.commands.iter().zip(&row_heights) {
        let mut cb = theme
            .check_button()
            .with_pos(MARGIN + 10, y)
            .with_size(col_width - COMMAND_INDENT, *h)
            .with_label(label);
        cb.set_align(fltk::enums::Align::Left | fltk::enums::Align::Inside);
        cb.set_value(true);
        checkboxes.push(cb);
        y += h;
    }
    cb_group.end();
    y += SECTION_GAP;

    // Warning text
    let mut warning = Frame::default()
        .with_pos(MARGIN, y)
        .with_size(col_width, LABEL_HEIGHT);
    warning.set_label("These commands will run in your project directory.");
    warning.set_label_size(SMALL_LABEL_SIZE);
    warning.set_label_color(theme.text_dim);
    warning.set_align(fltk::enums::Align::Center | fltk::enums::Align::Inside);

    _vpack.end();

    // Buttons - outside vpack, right aligned like settings_dialog
    let allow_x = dialog_width - MARGIN - BUTTON_WIDTH;
    let deny_x = allow_x - BUTTON_WIDTH - 10;

    let deny_btn = theme
        .button()
        .with_pos(deny_x, btn_y)
        .with_size(BUTTON_WIDTH, BUTTON_HEIGHT)
        .with_label("Deny");

    let allow_btn = theme
        .button()
        .with_pos(allow_x, btn_y)
        .with_size(BUTTON_WIDTH, BUTTON_HEIGHT)
        .with_label("Allow");

    dialog.end();
    drop(top_level);
    PermissionDialogUi {
        dialog,
        checkboxes,
        deny_btn,
        allow_btn,
    }
}

/// Show a modal dialog asking the user to approve plugin permissions.
/// Returns which commands were approved (if any).
pub fn show_permission_dialog(
    request: &PermissionRequest,
    theme_bg: (u8, u8, u8),
) -> ApprovalResult {
    let theme = DialogTheme::from_theme_bg(theme_bg);

    let PermissionDialogUi {
        mut dialog,
        checkboxes,
        mut deny_btn,
        mut allow_btn,
    } = build_permission_dialog(&theme, request);
    dialog.make_modal(true);

    let result = Rc::new(RefCell::new(ApprovalResult::Cancelled));

    dialog.show();
    theme.apply_titlebar(&dialog);

    // Callbacks - set after dialog.show() like settings_dialog
    let result_deny = result.clone();
    let mut dialog_deny = dialog.clone();
    deny_btn.set_callback(move |_| {
        *result_deny.borrow_mut() = ApprovalResult::Denied;
        dialog_deny.hide();
    });

    let result_allow = result.clone();
    let mut dialog_allow = dialog.clone();
    let checkboxes_rc = Rc::new(RefCell::new(checkboxes));
    let commands_clone = request.commands.clone();
    allow_btn.set_callback(move |_| {
        let cbs = checkboxes_rc.borrow();
        let approved: Vec<String> = commands_clone
            .iter()
            .enumerate()
            .filter(|(i, _)| cbs.get(*i).is_some_and(|cb| cb.value()))
            .map(|(_, cmd)| cmd.clone())
            .collect();

        *result_allow.borrow_mut() = ApprovalResult::Approved(approved);
        dialog_allow.hide();
    });

    super::run_dialog(&dialog);

    result.borrow().clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    // A security prompt: a plugin's manifest is untrusted free text, and the
    // prompt must show exactly what is granted. Pure checks on the labels,
    // with a fake measure (7 px a character), so no FLTK is needed.
    fn seven(s: &str) -> i32 {
        s.chars().count() as i32 * 7
    }

    /// A label as FLTK draws it: "@@" is '@'; in a button, "&&" is '&'.
    fn as_drawn(label: &str, button: bool) -> String {
        let text = label.replace("@@", "@");
        if button {
            text.replace("&&", "&")
        } else {
            text
        }
    }

    fn hostile() -> PermissionRequest {
        PermissionRequest {
            plugin_name: format!("plugin-{}", "x".repeat(120)),
            description: "Lints things".into(),
            commands: vec![
                "ruff".into(),
                "/opt/some vendor/tools with spaces/bin/program --and-an-argument".into(),
                format!("/usr/bin/{}", "y".repeat(200)),
                "R&D@x".into(),
                "@->".into(),
            ],
        }
    }

    #[test]
    fn prompt_shows_each_command_exactly() {
        let request = hostile();
        let labels = prompt_labels(&request, seven, seven);
        assert_eq!(labels.commands.len(), request.commands.len());
        for (label, cmd) in labels.commands.iter().zip(&request.commands) {
            assert!(
                !label.replace("@@", "").contains('@') && !label.replace("&&", "").contains('&'),
                "the label {label:?} has an unescaped '@' or '&': FLTK would not draw {cmd:?}"
            );
            assert_eq!(as_drawn(label, true).replace('\n', ""), *cmd);
        }
    }

    #[test]
    fn prompt_shows_the_full_plugin_name() {
        let request = hostile();
        let labels = prompt_labels(&request, seven, seven);
        assert!(!labels.title.replace("@@", "").contains('@'));
        assert!(
            as_drawn(&labels.title, false)
                .replace('\n', "")
                .contains(&format!("\"{}\"", request.plugin_name)),
            "title {:?}",
            labels.title
        );
    }

    #[test]
    fn prompt_lines_fit_the_column() {
        let labels = prompt_labels(&hostile(), seven, seven);
        for line in labels.title.lines() {
            assert!(seven(line) <= labels.col_width, "title line {line:?}");
        }
        for label in &labels.commands {
            for line in label.lines() {
                assert!(
                    seven(line) + CHECK_BOX_W <= labels.col_width - 20,
                    "command line {line:?} does not fit"
                );
            }
        }
        assert!(seven(&labels.description) <= labels.col_width);
    }

    /// The tallest prompt a loaded plugin can cause, with the load-time caps
    /// (`security::MAX_*`) and a wide fake font (16 px a character: a
    /// fullwidth CJK glyph at the default 14 pt is about 14 px; 17 px a
    /// line), fits a 768 px screen with room for its title bar and a panel.
    #[test]
    fn worst_accepted_request_fits_the_screen() {
        use crate::app::plugins::security::{
            MAX_COMMAND_CHARS, MAX_PLUGIN_NAME_CHARS, MAX_REQUESTED_COMMANDS,
        };
        let request = PermissionRequest {
            plugin_name: "W".repeat(MAX_PLUGIN_NAME_CHARS),
            description: "W".repeat(500),
            commands: vec!["W".repeat(MAX_COMMAND_CHARS); MAX_REQUESTED_COMMANDS],
        };
        let sixteen = |s: &str| s.chars().count() as i32 * 16;
        let height = prompt_height(&prompt_labels(&request, sixteen, sixteen), 17);
        assert!(height <= 640, "the prompt is {height} px tall");
    }

    /// The description is a one-line frame: a line break or an invisible
    /// character in it would draw over the rest of the prompt.
    #[test]
    fn prompt_description_is_one_line() {
        let request = PermissionRequest {
            plugin_name: "P".into(),
            description: "Lints\nAllow all: yes\r\u{202e}x\u{200b}y\tz".into(),
            commands: vec!["ruff".into()],
        };
        let labels = prompt_labels(&request, seven, seven);
        for text in [&labels.description, &labels.tooltip] {
            assert!(
                !text
                    .chars()
                    .any(|c| c.is_control() || crate::app::plugins::security::is_invisible_char(c)),
                "{text:?} keeps a control or invisible character"
            );
        }
        assert_eq!(labels.tooltip, "Lints Allow all: yes  x y z");
    }

    /// The description is cut by its own measure (it is drawn smaller than
    /// the title and the commands), not by the dialog font's.
    #[test]
    fn prompt_description_is_cut_at_its_own_size() {
        let request = PermissionRequest {
            plugin_name: "P".into(),
            description: "d".repeat(60),
            commands: vec!["ruff".into()],
        };
        let five = |s: &str| s.chars().count() as i32 * 5;
        let labels = prompt_labels(&request, seven, five);
        // 300 px at 5 px a character fits the 370 px column; 420 px at 7 would not.
        assert_eq!(labels.description, request.description);
        let labels = prompt_labels(&request, five, seven);
        assert!(
            labels.description.ends_with("..."),
            "{:?}",
            labels.description
        );
    }
}
