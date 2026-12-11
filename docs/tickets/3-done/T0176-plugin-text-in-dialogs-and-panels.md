---
id: T0176
title: Plugin text in dialogs, panels and lists is shown as written, on one line
status: done            # todo | review | done
created: 2026-12-10
severity: minor
area: security
release: 0.9.11
depends-on: [T0175]
issue: 350
---

## Goal

Beyond the tree view (T0175), plugin and registry text was drawn with
FLTK's label specials active in several more places: Plugin Settings,
Plugin Config, Key Shortcuts, the Plugin Manager's rows and messages, the
diagnostics list, and the split and terminal panel titles. Each place
could hide or change a few words, or draw over other rows. None of them
granted anything. A Plugin Config Choice could also show one option and
save another.

Now plugin text in these places is shown as written, on one line, and a
Choice setting saves the option you picked.

## In scope

- **Two shared helpers** (`ui/dialogs/mod.rs`) instead of one fix per
  place:
  - `plugin_text_label(text)`, for frames: `one_line`, then FLTK's `@`
    escaped;
  - `plugin_button_text(text)`, for buttons and check buttons: `one_line`,
    then `menu::escape_label_text`.

  `one_line` (control and invisible characters become spaces) was the
  toast rule (T0173) and is now shared: `toast_label` and the permission
  prompt's description (T0167) use it.
- **Where they are used:** Plugin Settings rows (`plugin_row_label`);
  Plugin Config's title, parameter labels and error messages
  (`config_title`, `param_label`); Key Shortcuts' plugin section, command
  rows and error messages; the split, terminal and tree panel headers and
  the split view's action buttons; the Plugin Manager rows (`row_labels`:
  title, description, meta) and its fetch-error messages.
- **Plugin Manager rows: fit, then escape.** `row_labels` makes the text
  one line, fits it to the frame left of the buttons (T0110's
  `fit_text`), then escapes it. Escaping first could let the fit cut an
  escape in half.
- **Plugin Config Choice:** options are added with T0175's
  `menu::add_literal_items`, never `add_choice` (which split on `|` and
  `/`). The n-th item saves the n-th kept value; an option FLTK merges
  into an earlier one gets no item.
- **Diagnostics** (`diagnostic_panel::diagnostic_row`): the message and
  source are each on one line, so one diagnostic is one row, and a row's
  index (go to line, docs URL) is its own diagnostic's.
- **Key Shortcuts IDs** (`menu::plugin_command_id`): the plugin name's `%`
  and `:` are percent-encoded, so two plugins can no longer share an ID.
  An ordinary name keeps its ID, so saved overrides still apply.
  `plugin_command_name` decodes it for display. Every plugin shortcut ID
  (menu items, Key Shortcuts) is built through it.

## Out of scope

- The tree view (T0175).
- Theme names and file names (user-controlled).

## How to test

### Regression tests

```bash
scripts/gates.sh            # fmt, clippy -D warnings, cargo test on a private Xvfb
```

Each of these failed before its fix, for the defect's reason, and passes
now:

- `dialogs::tests::plugin_text_literal_labels`
- `plugin_settings::tests::plugin_text_literal_settings_row`
- `plugin_manager::tests::meta_line_author_is_escaped_once` (an author or tag
  with `@` in an Official or Community row is escaped once, so it draws as
  written)
- `plugin_config::tests::plugin_text_literal_config_labels`
- `plugin_manager::tests::plugin_text_literal_manager_rows`
- `plugin_manager::tests::row_title_is_fitted_before_it_is_escaped`
  (red by mutation: escape, then fit)
- `diagnostic_panel` tests: `diagnostic_row_is_one_line`
- `menu::tests::plugin_command_ids_are_unambiguous`
- `plugin_config::main_thread_checks::choice_options_are_literal` (FLTK,
  main thread, registered in `tests/fltk_main_thread.rs`)

### Manual check (isolated, through the new-pr skill's compare.sh)

T0106's dialog scenarios (every dialog reachable offline, Plugin Config,
Settings and Manager included): identical before and after, so ordinary
text is unchanged.

## Acceptance criteria

- [x] Each place above draws plugin text literally, on one line.
- [x] A Choice option's saved value is the one shown and picked.
- [x] Each regression test failed before its fix.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/ui/dialogs/mod.rs`: `plugin_text_label`, `plugin_button_text`,
  `one_line`.
- `src/ui/dialogs/plugin_config.rs`, `src/ui/dialogs/plugin_settings.rs`,
  `src/ui/dialogs/shortcut_dialog.rs`, `src/ui/dialogs/plugin_manager.rs`.
- `src/ui/dialogs/plugin_permissions.rs`: the description through
  `one_line`.
- `src/ui/diagnostic_panel.rs`, `src/ui/split_panel.rs`,
  `src/ui/terminal_panel.rs`, `src/ui/tree_panel.rs`, `src/ui/toast.rs`.
- `src/ui/menu.rs`: `plugin_command_id`, `plugin_command_name`.
- `tests/fltk_main_thread.rs`: the Choice check registered.

## Behaviour changes

- A Choice option that FerrisPad cannot tell apart from an earlier one
  (for example "R&D" after "RD") is not shown.
- The shortcut ID of a plugin whose name contains `:` or `%` changes, so a
  saved shortcut override for such a plugin is not carried over.
- A diagnostic message with line breaks is shown on one row.

## Review

Reviewed privately before disclosure by the project's reviewer session;
the integration with the other fixes was reviewed and gated as one branch.
Approved in one round: the red evidence and the before/after shots read,
FLTK's browser formatting rules checked in its source, and the command-ID
encoding's round trip checked exact.

## User verification

2026-12-11: verified by the user privately on the build with all twelve 0.9.11 security fixes applied together:
panel and tree titles, diagnostics rows, Plugin Manager rows and Plugin
Config labels and choices show plugin text as written, on one line, and a
Choice saves the option picked. One defect found afterwards while taking
this page's screenshots (an author's `@` drawn doubled in Official and
Community rows) was fixed in this commit with the regression test
`meta_line_author_is_escaped_once`; the screenshots show the fixed rows.

## Notes

- Fixed privately and disclosed with 0.9.11.
- Affects 0.9.10 and earlier.
- With T0171's ASCII-only names, a plugin name cannot hold `:` or `%`, so
  the ID encoding stays as defence in depth.
