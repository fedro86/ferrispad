//! Per-plugin configuration dialog.
//!
//! Allows users to configure plugin-specific settings like:
//! - Plugin parameters defined in plugin.toml [config] section
//!
//! Supported parameter types:
//! - "string": Text input field
//! - "number": Text input field (validated as number)
//! - "boolean": Checkbox
//! - "choice": Dropdown with predefined options
//!
//! Validation:
//! - Number: Validates that value is a valid number
//! - cli_args: Validates CLI arguments (blocks shell metacharacters)
//! - regex:PATTERN: Validates against a custom regex pattern

use fltk::{prelude::*, *};
use regex_lite::Regex;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::app::domain::settings::PluginConfig;
use crate::app::plugins::ConfigParamDef;

use super::DialogTheme;

/// Characters that are dangerous in shell contexts and should be blocked in CLI args
const SHELL_METACHARACTERS: &[char] = &[
    ';', '&', '|', '$', '`', '(', ')', '{', '}', '<', '>', '\n', '\r', '\\', '"', '\'', '!', '*',
    '?', '[', ']', '#', '~', '^',
];

/// Validate a value according to a validation rule
/// Returns Ok(()) if valid, Err(message) if invalid
fn validate_param_value(value: &str, validate_rule: &str, label: &str) -> Result<(), String> {
    // Empty values are always allowed (will use default)
    if value.is_empty() {
        return Ok(());
    }

    if validate_rule == "cli_args" {
        // Check for dangerous shell metacharacters
        for ch in SHELL_METACHARACTERS {
            if value.contains(*ch) {
                return Err(format!(
                    "'{}' contains invalid character '{}'. Shell metacharacters are not allowed.",
                    label, ch
                ));
            }
        }
        Ok(())
    } else if let Some(pattern) = validate_rule.strip_prefix("regex:") {
        // Validate against regex pattern
        match Regex::new(pattern) {
            Ok(re) => {
                if re.is_match(value) {
                    Ok(())
                } else {
                    Err(format!("'{}' does not match required format", label))
                }
            }
            Err(_) => {
                // Invalid regex pattern in plugin manifest - allow the value
                eprintln!(
                    "[plugins] Warning: invalid regex pattern '{}' in config validation",
                    pattern
                );
                Ok(())
            }
        }
    } else {
        // Unknown validation rule - allow the value
        eprintln!(
            "[plugins] Warning: unknown validation rule '{}' for '{}'",
            validate_rule, label
        );
        Ok(())
    }
}

const DIALOG_WIDTH: i32 = 480;
const MIN_DIALOG_HEIGHT: i32 = 200;
const ROW_HEIGHT: i32 = 55; // Label (20) + gap (5) + field (25) + spacing (5)
const SPACING: i32 = 5;
const LABEL_HEIGHT: i32 = 20;
const FIELD_Y_OFFSET: i32 = 25; // Field starts below label
const FIELD_X: i32 = 20; // Aligned with label
const FIELD_WIDTH: i32 = 440; // Full width minus margins
const ERROR_ROW_HEIGHT: i32 = 20;

/// Result from the plugin config dialog
pub struct PluginConfigResult {
    /// Plugin-specific parameters
    pub params: HashMap<String, String>,
}

/// Widget types for parameter values
pub enum ParamWidget {
    Input(input::Input),
    Check(button::CheckButton),
    Choice(menu::Choice),
}

/// Stored info about a parameter widget for validation and value retrieval
pub struct ParamWidgetInfo {
    pub key: String,
    pub label: String,
    pub widget: ParamWidget,
    pub option_values: Vec<String>,
    pub param_type: String,
    pub validate: Option<String>,
}

/// The dialog's heading: the plugin's name as written (T0176).
fn config_title(plugin_name: &str) -> String {
    super::plugin_text_label(&format!("Configure {plugin_name}"))
}

/// A parameter's label, as the plugin wrote it (T0176).
fn param_label(label: &str) -> String {
    super::plugin_text_label(&format!("{label}:"))
}

/// Parse an option string into (value, display_label)
/// Supports format: "value" or "value|Display Label"
fn parse_option(opt: &str) -> (String, String) {
    if let Some((value, label)) = opt.split_once('|') {
        (value.to_string(), label.to_string())
    } else {
        (opt.to_string(), opt.to_string())
    }
}

/// The per-plugin configuration dialog's window and widgets, built but not
/// shown (a seam for the layout tests).
pub struct PluginConfigDialogUi {
    pub dialog: window::Window,
    /// One entry per parameter definition, in definition order.
    pub param_widgets: Vec<ParamWidgetInfo>,
    pub error_label: frame::Frame,
    pub save_btn: button::Button,
    pub cancel_btn: button::Button,
}

/// Build the per-plugin configuration dialog for `plugin_name`, with one
/// field per `param_defs` entry filled from `current_config`.
pub fn build_plugin_config_dialog(
    theme: &DialogTheme,
    plugin_name: &str,
    param_defs: &[ConfigParamDef],
    current_config: &PluginConfig,
) -> PluginConfigDialogUi {
    // Theme colors from DialogTheme
    let bg_color = theme.bg;
    let text_color = theme.text;
    let placeholder_color = theme.placeholder();
    let error_color = theme.error_color();

    // Calculate dialog height based on number of params
    // 1 row for title, N for params, 1 for error, 1 for buttons
    let content_rows = 1 + param_defs.len();
    let dialog_height = MIN_DIALOG_HEIGHT
        .max(60 + (content_rows as i32 * (ROW_HEIGHT + SPACING)) + ERROR_ROW_HEIGHT + 50);

    // Built top-level even if another group is current (T0058).
    let top_level = super::TopLevelScope::new();
    let mut dialog = window::Window::default()
        .with_size(DIALOG_WIDTH, dialog_height)
        .with_label(&format!("{} Settings", plugin_name));
    dialog.set_color(bg_color);

    let mut y = 15;

    // Title
    let mut title = frame::Frame::default()
        .with_pos(20, y)
        .with_size(DIALOG_WIDTH - 40, 25)
        .with_label(&config_title(plugin_name));
    title.set_label_size(14);
    title.set_label_color(text_color);
    y += ROW_HEIGHT + SPACING;

    // Store references to input widgets for retrieval and validation
    let mut param_widgets: Vec<ParamWidgetInfo> = Vec::new();

    for def in param_defs {
        // Stacked layout: label above input field
        let mut label = frame::Frame::default()
            .with_pos(20, y)
            .with_size(FIELD_WIDTH, LABEL_HEIGHT)
            .with_label(&param_label(&def.label));
        label.set_label_color(text_color);
        label.set_align(enums::Align::Left | enums::Align::Inside);

        let field_y = y + FIELD_Y_OFFSET;

        // Get current value or default
        let current_value = current_config
            .params
            .get(&def.key)
            .cloned()
            .unwrap_or_else(|| def.default.clone());

        match def.param_type.as_str() {
            "boolean" => {
                let mut cb = theme
                    .check_button()
                    .with_pos(FIELD_X, field_y)
                    .with_size(FIELD_WIDTH, 25)
                    .with_label("Enabled");
                cb.set_value(current_value.eq_ignore_ascii_case("true"));
                param_widgets.push(ParamWidgetInfo {
                    key: def.key.clone(),
                    label: def.label.clone(),
                    widget: ParamWidget::Check(cb),
                    option_values: vec![],
                    param_type: "boolean".to_string(),
                    validate: def.validate.clone(),
                });
            }
            "choice" => {
                let mut choice = theme
                    .choice()
                    .with_pos(FIELD_X, field_y)
                    .with_size(FIELD_WIDTH, 25);

                // One literal item per option label FLTK tells apart, and
                // the n-th item saves the n-th kept value (T0176):
                // `add_choice` split labels on '|' and '/', and a merged
                // label shifted every later value.
                let parsed: Vec<(String, String)> =
                    def.options.iter().map(|opt| parse_option(opt)).collect();
                let labels: Vec<&str> = parsed.iter().map(|(_, label)| label.as_str()).collect();
                let mut option_values: Vec<String> = Vec::new();
                let mut selected_idx: i32 = 0;

                for i in crate::ui::menu::add_literal_items(&mut choice, &labels) {
                    let value = &parsed[i].0;
                    if *value == current_value {
                        selected_idx = option_values.len() as i32;
                    }
                    option_values.push(value.clone());
                }

                // Set current selection
                if !def.options.is_empty() {
                    choice.set_value(selected_idx);
                }

                param_widgets.push(ParamWidgetInfo {
                    key: def.key.clone(),
                    label: def.label.clone(),
                    widget: ParamWidget::Choice(choice),
                    option_values,
                    param_type: "choice".to_string(),
                    validate: def.validate.clone(),
                });
            }
            param_type => {
                // "string" or "number" - use Input widget
                let mut inp = theme
                    .input()
                    .with_pos(FIELD_X, field_y)
                    .with_size(FIELD_WIDTH, 25);
                inp.set_value(&current_value);

                // Show placeholder if available and value is empty
                if current_value.is_empty()
                    && let Some(ref placeholder) = def.placeholder
                {
                    inp.set_value(placeholder);
                    inp.set_text_color(placeholder_color);
                    // Clear placeholder on focus (simple approach)
                    let placeholder_clone = placeholder.clone();
                    let text_color_clone = text_color;
                    inp.set_callback(move |i| {
                        if i.value() == placeholder_clone {
                            i.set_value("");
                            i.set_text_color(text_color_clone);
                        }
                    });
                }

                param_widgets.push(ParamWidgetInfo {
                    key: def.key.clone(),
                    label: def.label.clone(),
                    widget: ParamWidget::Input(inp),
                    option_values: vec![],
                    param_type: param_type.to_string(),
                    validate: def.validate.clone(),
                });
            }
        }

        y += ROW_HEIGHT + SPACING;
    }

    // Error label (hidden by default, shown when validation fails)
    let mut error_label = frame::Frame::default()
        .with_pos(20, y)
        .with_size(DIALOG_WIDTH - 40, ERROR_ROW_HEIGHT)
        .with_label("");
    error_label.set_label_color(error_color);
    error_label.set_label_size(11);
    error_label.set_align(enums::Align::Left | enums::Align::Inside);
    error_label.hide();

    // Buttons at the bottom
    let button_y = dialog_height - 45;

    let save_btn = theme
        .button()
        .with_pos(DIALOG_WIDTH - 180, button_y)
        .with_size(75, 30)
        .with_label("Save");

    let cancel_btn = theme
        .button()
        .with_pos(DIALOG_WIDTH - 95, button_y)
        .with_size(75, 30)
        .with_label("Cancel");

    dialog.end();
    drop(top_level);
    PluginConfigDialogUi {
        dialog,
        param_widgets,
        error_label,
        save_btn,
        cancel_btn,
    }
}

/// Show the per-plugin configuration dialog
///
/// # Arguments
/// * `plugin_name` - Name of the plugin
/// * `param_defs` - Configuration parameter definitions from plugin.toml
/// * `current_config` - Current config values from settings
/// * `theme_bg` - Syntax theme background color for consistent styling
///
/// # Returns
/// Some(result) if user clicked Save and validation passed, None if cancelled
pub fn show_plugin_config_dialog(
    plugin_name: &str,
    param_defs: &[ConfigParamDef],
    current_config: &PluginConfig,
    theme_bg: (u8, u8, u8),
) -> Option<PluginConfigResult> {
    // Theme colors from DialogTheme
    let theme = DialogTheme::from_theme_bg(theme_bg);

    let PluginConfigDialogUi {
        mut dialog,
        param_widgets,
        error_label,
        mut save_btn,
        mut cancel_btn,
    } = build_plugin_config_dialog(&theme, plugin_name, param_defs, current_config);
    dialog.make_modal(true);

    let result: Rc<RefCell<Option<PluginConfigResult>>> = Rc::new(RefCell::new(None));
    // Store references to input widgets for retrieval and validation
    let param_widgets: Rc<RefCell<Vec<ParamWidgetInfo>>> = Rc::new(RefCell::new(param_widgets));

    // Callbacks
    let param_widgets_save = param_widgets.clone();
    let result_save = result.clone();
    let mut dialog_save = dialog.clone();
    let error_label = Rc::new(RefCell::new(error_label));
    let error_label_save = error_label.clone();

    save_btn.set_callback(move |_| {
        // Validate param fields
        for info in param_widgets_save.borrow().iter() {
            // Number validation
            if info.param_type == "number"
                && let ParamWidget::Input(inp) = &info.widget
            {
                let value = inp.value();
                // Allow empty (will use default)
                if !value.is_empty() && value.parse::<f64>().is_err() {
                    let mut err = error_label_save.borrow_mut();
                    err.set_label(&super::plugin_text_label(&format!(
                        "'{}' must be a valid number",
                        info.label
                    )));
                    err.show();
                    err.redraw();
                    return;
                }
            }

            // Custom validation rules (e.g., cli_args, regex:PATTERN)
            if let Some(ref validate_rule) = info.validate
                && let ParamWidget::Input(inp) = &info.widget
            {
                let value = inp.value();
                if let Err(error_msg) = validate_param_value(&value, validate_rule, &info.label) {
                    let mut err = error_label_save.borrow_mut();
                    err.set_label(&super::plugin_text_label(&error_msg));
                    err.show();
                    err.redraw();
                    return;
                }
            }
        }

        // All validation passed, build result
        let mut params = HashMap::new();
        for info in param_widgets_save.borrow().iter() {
            let value = match &info.widget {
                ParamWidget::Input(inp) => inp.value(),
                ParamWidget::Check(cb) => {
                    if cb.value() {
                        "true".to_string()
                    } else {
                        "false".to_string()
                    }
                }
                ParamWidget::Choice(choice) => {
                    let idx = choice.value();
                    if idx >= 0 && (idx as usize) < info.option_values.len() {
                        info.option_values[idx as usize].clone()
                    } else {
                        String::new()
                    }
                }
            };
            params.insert(info.key.clone(), value);
        }

        *result_save.borrow_mut() = Some(PluginConfigResult { params });
        dialog_save.hide();
    });

    let mut dialog_cancel = dialog.clone();
    cancel_btn.set_callback(move |_| {
        dialog_cancel.hide();
    });

    dialog.show();
    theme.apply_titlebar(&dialog);
    // Shared modal loop with quit handling (T0017): closing the main window
    // while this dialog is open exits cleanly instead of hanging.
    super::run_dialog(&dialog);

    result.borrow_mut().take()
}

/// FLTK widget checks that must run on the process main thread (T0089):
/// called by `tests/fltk_main_thread.rs`; not part of the public API.
#[doc(hidden)]
pub mod main_thread_checks {
    use super::*;

    /// T0176: a Choice parameter shows one item per option, as written, and
    /// saves the value of the item picked. `add_choice` split a label on
    /// '|', made a submenu of '/', hid a '&', and replaced an item added
    /// again under the same label, so the n-th item no longer matched the
    /// n-th value: picking one option saved another.
    pub fn choice_options_are_literal() {
        let options = [
            "a|One",
            "b|Two/Three",
            "c|R&D",
            "d|One",
            "e|x|y",
            "f|_under",
        ];
        let defs = [ConfigParamDef {
            key: "k".to_string(),
            label: "Mode".to_string(),
            param_type: "choice".to_string(),
            options: options.iter().map(|o| o.to_string()).collect(),
            ..ConfigParamDef::default()
        }];
        let theme = DialogTheme::from_theme_bg((40, 44, 52));
        let ui = build_plugin_config_dialog(&theme, "Demo", &defs, &PluginConfig::default());
        let info = &ui.param_widgets[0];
        let ParamWidget::Choice(choice) = &info.widget else {
            panic!("a choice parameter builds a Choice");
        };
        let items: Vec<String> = (0..choice.size())
            .filter_map(|i| choice.at(i))
            .filter_map(|item| item.label())
            .collect();
        // "d|One" repeats a label already shown: one item per label.
        let want_labels: Vec<String> = ["One", "Two/Three", "R&D", "x|y", "_under"]
            .iter()
            .map(|l| crate::ui::menu::escape_label_text(l))
            .collect();
        assert_eq!(items, want_labels, "one literal item per option label");
        assert_eq!(
            info.option_values,
            ["a", "b", "c", "e", "f"],
            "the n-th item saves the n-th value"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::dialogs::as_drawn;

    /// T0176: the plugin's name and its parameter labels are drawn as written.
    #[test]
    fn plugin_text_literal_config_labels() {
        assert_eq!(
            as_drawn(&config_title("Lint@home"), false),
            "Configure Lint@home"
        );
        assert_eq!(as_drawn(&param_label("Max@len"), false), "Max@len:");
    }
}
