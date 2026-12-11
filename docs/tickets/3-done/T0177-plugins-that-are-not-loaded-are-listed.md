---
id: T0177
title: A plugin that FerrisPad does not load is listed in the Plugin Manager with the reason, and can be uninstalled
status: done            # todo | review | done
created: 2026-12-10
severity: minor
area: security
release: 0.9.11
depends-on: [T0176]
issue: 351
---

## Goal

T0167 and T0171 refuse to load some plugins: a name that is not allowed, a
name another plugin already uses, an over-long name. A Lua or manifest
error refuses a plugin too. Such a plugin was only written to the log. The
Installed tab listed loaded plugins only, so the user could not see the
refused one or uninstall it from the UI, and its folder stayed.

Uninstall also guessed a plugin's folder from its name, so a manually
installed plugin whose folder name differs from its plugin name was left
in place.

Now a plugin that FerrisPad refuses to load is listed in the Installed tab
as "⚠ Not loaded" with the reason, and can be uninstalled from there.
Uninstall removes the plugin's own folder.

## In scope

- `PluginManager::refused_plugins()`: one `RefusedPlugin { dir, reason }`
  per folder found but not loaded, cleared on each load or reload. The
  reasons are typed (`RefusalReason`, and `LoadFailure` from
  `load_single_plugin`) and fixed:
  - "Its name is not allowed";
  - "Another plugin already uses its name";
  - "It could not be loaded (details in the log)" (Lua or manifest
    errors; their text can hold the plugin's name or its Lua messages, so
    it stays in the log);
  - "Its folder name is not valid text" (`dir` is `None`; listed only,
    with no Uninstall).
- **Plugin Manager.** `InstalledPluginEntry` gains `dir` and `refused`. A
  refused entry renders as a row titled by its folder name, with
  "FerrisPad did not load this plugin." and "⚠ Not loaded · <reason>",
  and an Uninstall button only: no Enable, no Settings. The title shows
  control and invisible characters as `<U+XXXX>` (`refused_title`, through
  `dialogs::reveal_invisible`), and every row's title is escaped once, in
  `row_labels`. A title without a version no longer ends in " v"
  (`row_title`).
- **Uninstall by folder.** `PluginManagerResult::Changed.uninstalled` is
  `Vec<UninstalledPlugin { dir, name }>`:
  - `apply_plugin_uninstalls` deletes the plugin's own folder, refusing
    anything but a plain folder name;
  - `forget_uninstalled_approvals` uses the folder (T0167's key);
  - the menu clean-up uses the names.
- **Reinstall in the same session.** Each install records the folder it
  wrote (`record_install(dir)` for URL, official and community installs;
  `install_community_plugin` returns the folder name it wrote).
  `apply_plugin_uninstalls` and the dialog compare folders without case,
  so only an install into the same folder cancels an uninstall.
- The integration tests in `tests/plugin_manager_changes.rs` move to the
  folder-based API, each case keeping its meaning. The `ui_dialogs`
  fixture gains a refused row with a long folder name, so the layout check
  covers it.

## Out of scope

- Repairing a refused plugin.

## How to test

### Regression tests

```bash
scripts/gates.sh            # fmt, clippy -D warnings, cargo test on a private Xvfb
```

Each of these failed before its fix, for the defect's reason, and passes
now:

- `plugins::tests::refused_plugins_are_listed_with_a_reason`
- `plugins::tests::a_non_utf8_plugin_directory_is_listed_but_not_deletable`
- `controllers::plugin::tests::uninstall_removes_the_plugins_own_directory`
  (a plugin in `my-tools/` named "Python Lint")
- `controllers::plugin::tests::an_install_elsewhere_does_not_cancel_an_uninstall`
- `plugin_manager::tests::refused_title_is_one_visible_line`
- `plugin_manager::tests::refused_row_title_is_the_revealed_name`

New: `plugins::tests::a_reserved_name_is_refused_as_not_allowed`,
`plugin_manager::tests::refused_row_shows_the_directory_and_the_reason`,
and `tests/plugin_manager_changes.rs`'s
`reinstall_same_dir_other_case_skips_deletion`.

### Manual check (isolated, through the new-pr skill's compare.sh)

Install a plugin whose name has a non-ASCII letter (for example "Pythön
Lint") next to a normal one, and open Plugin Manager → Installed. Expect a
second row titled by its folder, "⚠ Not loaded · Its name is not allowed",
with an Uninstall button only; the normal row is unchanged. Uninstall it:
its folder is removed.

## Acceptance criteria

- [x] Every refused plugin folder is listed with its reason and can be
      uninstalled (a folder name that is not text is listed only).
- [x] Uninstall deletes the plugin's own folder and forgets its approvals.
- [x] Each regression test failed before its fix.
- [x] The look is approved by the user (before/after montage).
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/app/plugins/mod.rs`: `refused_plugins`, `RefusedPlugin`,
  `RefusalReason`, `LoadFailure`.
- `src/app/controllers/plugin.rs`: `apply_plugin_uninstalls`,
  `forget_uninstalled_approvals`, `record_install`.
- `src/app/services/plugin_registry.rs`: `install_community_plugin`
  returns the folder it wrote.
- `src/ui/dialogs/plugin_manager.rs`: the refused row, `row_title`,
  `refused_title`, uninstall by folder.
- `tests/plugin_manager_changes.rs`, `tests/ui_dialogs.rs`.

## Behaviour changes

- A plugin that is not loaded is listed as "⚠ Not loaded" in the Installed
  tab, with the reason and an Uninstall button.
- Uninstall now removes a manually installed plugin whose folder name
  differs from its plugin name. Before, the folder was left in place.

## Review

Reviewed privately before disclosure by the project's reviewer session;
the integration with the other fixes was reviewed and gated as one branch.
Round 1 asked for reinstall bookkeeping by folder, a non-text folder name
that is listed but not deletable, and a refused title on one visible
line; each fixed red first. Round 2 approved. A follow-up made the
refused row's header show the revealed title, red first; the integration
review checked that putting the raw folder name back is caught.

## User verification

2026-11-28: the user approved the new look.
2026-12-11: verified by the user privately on the build with all twelve 0.9.11 security fixes applied together:
three plugins FerrisPad refuses are listed with their reason and only an
Uninstall button; Uninstall removes the plugin's own folder, also when its
name differs from the plugin's name.

## Notes

- Fixed privately and disclosed with 0.9.11.
- In the 0.9.11 CHANGELOG this is under Added (the listing) and Fixed
  (uninstalling manually installed plugins).
