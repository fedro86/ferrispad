---
id: T0171
title: Plugin names cannot change the Plugins menu or hide the trust badge
status: done            # todo | review | done
created: 2026-12-10
severity: severe
area: security
release: 0.9.11
depends-on: [T0170]
issue: 345
---

## Goal

Plugin names and menu-item labels went into FLTK menu paths unescaped
(`ui/menu.rs`), and the loader checked only `/` in item labels and nothing
in the name. A plugin's name or menu items could replace or remove
FerrisPad's own entries in the Plugins menu, including Enable Plugins.

In the Plugin Manager, registry text was drawn before the trust badge on
the Official tab, so it could hide the badge. And an installed plugin's
tier was looked up by its name, so a plugin named like an official one
could show that one's badge.

Now names and menu labels are shown as written and cannot change the
menu's structure. The trust badge comes first on each line, and an
installed plugin's badge is read from its own folder.

## In scope

- **Names at load.** `security::plugin_name_problem`: only ASCII letters,
  digits, space, `-`, `_` and `.`, plus the rules of
  `plugin_text_problem` (not empty, no `/` or `\`, no leading `_`, no
  control or invisible character). `security::is_reserved_plugin_name`:
  "General", without case, on the name and on its display form. A plugin
  whose name breaks a rule, or is reserved, is refused with a logged
  reason. Descriptions stay Unicode.
- **Menu items at load.** A menu item whose label has a
  `plugin_text_problem` is dropped (this replaces the old `/`-only check).
- **Menu paths.** `plugin_menu_base` and `plugin_item_path` escape the name
  and the label (`menu::escape_menu_item`), and the menu rebuild uses them
  everywhere. `remove_plugin_menu_entries` returns at once for a reserved
  or invalid name: such a name was never loaded, and it never removes a
  built-in item.
- **The trust badge first.** On the Official tab the badge starts the meta
  line ("⚠ Unverified · by … · tags"), and the author and tags are escaped;
  the Community line escapes the author.
- **Tier by folder.** The installed tier is read from the folder the plugin
  was loaded from (`installed_dir_name`), not from one derived from its
  name.
- **The community install review** (T0170) refuses a name the loader would
  refuse (`plugin_name_problem`, `is_reserved_plugin_name`), before any
  file is written.

## Out of scope

- The Plugin Manager's other rows and messages (T0176).
- Listing a plugin that is no longer loaded because of these rules: T0177.

## How to test

### Regression tests

```bash
scripts/gates.sh            # fmt, clippy -D warnings, cargo test on a private Xvfb
```

Each of these failed before its fix, for the defect's reason, and passes
now:

- `menu::tests::plugin_item_path_keeps_untrusted_text_literal`
- `menu::main_thread_checks::plugin_named_general_keeps_builtin_menu`
  (registered in `tests/fltk_main_thread.rs`)
- `plugins::tests::unsafe_plugin_names_are_not_loaded`
- `plugins::tests::plugin_names_are_ascii_only`
- `plugins::loader::tests::unsafe_menu_item_labels_are_dropped`
- `plugin_manager::tests::meta_line_badge_cannot_be_hidden`
- `plugin_manager::tests::installed_tier_is_looked_up_by_directory`
- `community_install::tests::review_refuses_names_the_loader_refuses`

### Manual check (isolated, through the new-pr skill's shoot.sh)

1. Install a plugin named "General". Expect: it is not loaded, and
   Plugins → General → Enable Plugins and Plugin Manager are still there.
2. Open Plugin Manager → Official. Expect each row's meta line to start
   with its badge, for example "⚠ Unverified · by ann · lint".

## Acceptance criteria

- [x] No plugin name or label can add, replace or remove a built-in menu
      item.
- [x] Enable Plugins and Plugin Manager are always in the menu.
- [x] The badge is always visible and reflects the plugin's own tier.
- [x] Each regression test failed before its fix.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/app/plugins/security.rs`: `plugin_text_problem`,
  `plugin_name_problem`, `is_reserved_plugin_name`.
- `src/app/plugins/loader.rs`, `src/app/plugins/mod.rs`: the checks at
  load.
- `src/ui/menu.rs`: escaped menu paths, `remove_plugin_menu_entries`.
- `src/ui/dialogs/plugin_manager.rs`: the badge first, the tier by folder.
- `src/ui/dialogs/community_install.rs`: the name rule in the review.
- `tests/fltk_main_thread.rs`: the menu check registered.

## Behaviour changes

- A plugin is not loaded when its name uses characters other than ASCII
  letters, digits, spaces, `-`, `_` and `.`, or is "General".
- A plugin menu item whose label contains `/` or `\`, starts with `_`, or
  holds a hidden character is not added.
- Plugin Manager, Official tab: the trust badge comes first on each line
  ("⚠ Unverified · by … · tags").

## Review

Reviewed privately before disclosure by the project's reviewer session;
the integration with the other fixes was reviewed and gated as one branch.
Round 1 asked that names differing only by whitespace from a reserved or
existing name be refused too, fixed red first. Round 2 approved. Round 3
approved the ASCII-only rule for names. The badge's new place was shot
before and after in light and dark; the Installed tab is unchanged.

## User verification

2026-11-28: the user approved the new look.
2026-12-11: verified by the user privately on the build with all twelve 0.9.11 security fixes applied together:
a plugin named "General" is listed as not loaded and the General menu
keeps its own items; menu labels show `&` and `@` as written; the trust
badge comes first on Official rows.

## Notes

- Fixed privately and disclosed with 0.9.11.
- Affects 0.9.10 and earlier.
- The official plugins' names (Rust Lint, Python Lint, yaml-json-viewer,
  file-explorer, git-diff) pass the new rules.
