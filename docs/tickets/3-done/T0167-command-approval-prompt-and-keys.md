---
id: T0167
title: The command-approval prompt shows every command exactly, and an approval stays with the plugin folder it was given to
status: done            # todo | review | done
created: 2026-12-10
severity: severe
area: security
release: 0.9.11
depends-on: []
issue: 341
---

## Goal

When a plugin asks to run external programs, FerrisPad shows a prompt and
the user approves some commands. The prompt drew the plugin's name and
commands as FLTK labels, so some characters in a name or command could hide
or change part of it, and long values were cut at the edge. The prompt
could show something other than what was being approved.

Approvals were also stored and looked up by the manifest name, which the
plugin chooses. Another plugin that used the same name inherited them, with
no prompt.

Now the prompt shows the plugin's name and every command whole and exactly
as written. An approval belongs to the plugin folder it was given to, and a
plugin's approvals are forgotten when it is uninstalled.

## In scope

- **The prompt's labels** (`plugin_permissions::prompt_labels`), computed
  without FLTK:
  - the column grows up to 640 px, then the name and the commands wrap
    (`dialogs::wrap_lines`, which drops nothing);
  - FLTK label symbols are escaped (`dialogs::escape_symbols` in frames,
    `menu::escape_label_text` in check buttons);
  - only the description is cut, with "…", and its full text is the
    tooltip. It is kept on one line (control and invisible characters
    become spaces) and measured at the size it is drawn
    (`SMALL_LABEL_SIZE`, 11 pt, `measure_description`);
  - the prompt is built in T0106's `build_permission_dialog` seam, and the
    pure `prompt_height` sizes it.
- **Approvals keyed by plugin folder.** `plugins::approval_key_for_dir(dir)`
  is `"dir:<dir>"`, and `LoadedPlugin::approval_key()` uses the plugin's
  folder name. An entry saved under a manifest name (0.9.10 and earlier)
  never matches, so the user is asked once more (fail closed). A folder
  name that is not UTF-8 has no key: its approvals last for the session
  only. `PluginManager::apply_saved_approvals` and
  `PluginController::check_permissions` use the key, and `reload_all`
  carries approvals over by plugin path, not by name.
- **One name, one plugin.** `load_plugins` refuses a plugin whose name is
  already loaded, with a logged reason. Folders load in sorted order, so
  the first one keeps the name.
- **Commands are what runs.** `security::is_plain_command_text`: not empty,
  no whitespace, control characters or invisible characters (Unicode
  format characters and the blank default-ignorables,
  `is_invisible_char`). `loader::parse_plugin_toml_content` drops any other
  `execute` entry with a logged reason, so it is never prompted or run.
- **Limits at load**, fail closed with a logged reason: a name over 64
  characters is not loaded; a command over 96 characters, and every
  command past the eighth, are dropped.
- **Uninstall** forgets the approvals of the plugins it deleted
  (`controllers/plugin.rs::forget_uninstalled_approvals`).
- `docs/pr/scenarios/dialogs.sh` pre-approves its demo plugin under the
  new key, `"dir:dialogs-demo"`.

## Out of scope

- The community install review (T0170), the Plugins menu and the trust
  badge (T0171), browser confirmations (T0172), other confirmations and
  toasts (T0173).
- Signing or hashing the manifest to detect a changed plugin. A changed
  command list is already asked again, because approval is per command.
- The plugin config (`plugin_configs`) stays keyed by name: it grants
  nothing.
- Old name-keyed entries stay in `settings.json`, unused.

## How to test

### Regression tests

```bash
scripts/gates.sh            # fmt, clippy -D warnings, cargo test on a private Xvfb
```

Each of these failed before its fix, for the defect's reason, and passes
now:

- `plugin_permissions::tests::prompt_shows_each_command_exactly`
- `plugin_permissions::tests::prompt_lines_fit_the_column`
- `plugin_permissions::tests::prompt_description_is_one_line`
- `plugin_permissions::tests::prompt_description_is_cut_at_its_own_size`
- `plugins::tests::approvals_bind_to_the_install_dir_not_the_name`
- `plugins::tests::approvals_survive_a_reload_only_in_the_same_dir`
- `plugins::tests::duplicate_plugin_name_is_not_loaded`
- `plugins::tests::an_overlong_plugin_name_is_not_loaded`
- `plugins::loader::tests::command_text_is_what_runs`
- `plugins::loader::tests::requested_commands_are_capped_at_load`
- `controllers::plugin::tests::approvals_are_forgotten_on_uninstall`
- `tests/ui_dialogs.rs`: `permission_description_failures`

Guards: `prompt_shows_the_full_plugin_name`,
`worst_accepted_request_fits_the_screen` (the worst accepted request,
measured at 16 px a character, stays within 640 px) and
`a_legacy_name_keyed_approval_is_not_applied`.

### Manual check (throwaway config)

With every XDG directory in a fresh temp folder:
1. Install a plugin that asks for a few commands, one with an `&` in it.
   Expect each command once, whole and as written; a requested command
   with an invisible character is not shown (the log says "Ignoring
   requested command"). Approve, quit.
2. Replace it with a plugin of the same name in another folder, and
   restart. Expect the prompt again: the approvals are not inherited.

## Acceptance criteria

- [x] Every command and the full plugin name are drawn literally; only the
      description is cut, and it has a tooltip.
- [x] An approval given to one plugin folder never applies to another.
- [x] Two loaded plugins never share a name.
- [x] A command with whitespace, control or invisible characters is
      refused.
- [x] Each regression test failed before its fix.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/ui/dialogs/plugin_permissions.rs`: `prompt_labels`, `prompt_height`,
  the dialog.
- `src/ui/dialogs/mod.rs`: `wrap_lines`, `escape_symbols`, `line_height`.
- `src/app/plugins/mod.rs`: the duplicate-name check, the folder key,
  `apply_saved_approvals`, `reload_all`.
- `src/app/plugins/loader.rs`: the `execute` entry check and the limits.
- `src/app/plugins/security.rs`: `is_plain_command_text`,
  `is_invisible_char`, the `MAX_*` limits.
- `src/app/state.rs`, `src/app/controllers/plugin.rs`: approvals by
  folder; forget on uninstall.
- `tests/ui_dialogs.rs`, `docs/pr/scenarios/dialogs.sh`.

## Behaviour changes

- After the update, each plugin asks once more for the commands you had
  approved, because approvals are now stored per plugin folder.
- A plugin is not loaded when its name is longer than 64 characters or is
  already used by another plugin (the first folder in alphabetical order
  keeps the name).
- A requested command that contains a space (such as a path with spaces)
  or a hidden character, or is longer than 96 characters, is dropped, and
  only the first 8 commands are kept.
- The prompt grows up to 640 px wide so the name and each command fit on
  one line, and wraps them if they don't. A long description is cut with
  "…", and its full text is in the tooltip.

## Review

Reviewed privately before disclosure by the project's reviewer session;
the integration with the other fixes was reviewed and gated as one branch.
Round 1 asked for the limits, a one-line description and a guard on the
`dir:` prefix (mutation check: without the prefix the guard fails). Round 2
approved after one change: 96 characters per command, with the screen
guard measured at 16 px a character. A follow-up made the description
measured at its drawn size; approved with two mutations checked and
nothing clipped in light and dark shots.

## User verification

2026-11-28: verified by the user privately, before disclosure, with a manual
recipe (the prompt's contents, and approvals not carried to another plugin
folder).

## Notes

- Fixed privately and disclosed with 0.9.11.
- Affects 0.9.10 and earlier.
