---
id: T0161
title: When the Store or Flatpak delivers updates, Settings shows the update boxes greyed and unchecked
status: done            # todo | review | done
created: 2026-12-10
severity: minor
area: ui
release: 0.9.11
depends-on: []
issue: 331
---

## Goal

Since T0158, when the Microsoft Store or Flatpak delivers updates, File →
Settings → Updates disables "Auto-check for updates" and "Include
pre-releases". The boxes still show the saved values, and by default
"Auto-check for updates" is on. So the dialog shows a greyed **ticked**
box above a note that says the built-in updater is not used. The two
contradict each other at a glance.

The user saw it in winvm's Store package on 2026-12-10, and chose to show
both boxes greyed and **unchecked** there. The saved values stay
untouched.

## In scope

- `src/ui/dialogs/settings_dialog.rs`: when `update_source.settings_note()`
  is `Some` (Store or Flatpak), both update boxes are deactivated **and**
  shown unchecked. When it is `None`, nothing changes.
- **Save keeps the saved values.** Today Save writes
  `check_auto_update.value()` and `check_prerelease.value()` back, which
  was harmless while the disabled boxes showed the saved values.
  - Once they show unchecked, Save must take `auto_check_updates` and
    `update_channel` from the current settings whenever the boxes are
    disabled. Otherwise saving any other setting in the Store build would
    turn the updater off for a later plain-.exe install.
  - This is the part to get right; the look is one line.
- Tests in `tests/settings_dialog_layout.rs` (or next to the dialog):
  - for Store and Flatpak, both boxes are inactive and unchecked, with
    the settings' `auto_check_updates = true` and channel Beta;
  - for the built-in source, they are active and show the saved values,
    as today;
  - Save in the Store and Flatpak states returns the saved
    `auto_check_updates` and `update_channel` unchanged.

## Out of scope

- The note's text, the plugin box, the updater itself (T0158).
- Settings in the built-in state: unchanged.

## How to test

1. **Red test first.** Write the Save test for the Store state with
   `auto_check_updates = true`. On master it passes; that is why
   it is not a defect. Then write the "shown unchecked" test. On master
   it fails: the box reads `true`. Record the failing run in the ticket.
2. `nix develop -c cargo test settings` through `scripts/gates.sh`
   (private Xvfb): all green after the change.
3. **Shots** with the new-pr skill, master vs branch, light and dark,
   for each source. Use the same throwaway debug builds T0158 used, where
   `current_update_source()` returns the source; they are never
   committed.
   - Expect Store and Flatpak: both boxes greyed and empty, the plugin box
     active, the note unchanged.
   - Expect built-in: identical to master.
4. `scripts/gates.sh` green.

## Acceptance criteria

- [x] Store and Flatpak: both update boxes greyed and unchecked, whatever
      the saved values are.
- [x] Save in those states keeps `auto_check_updates` and `update_channel`
      as they were (unit test).
- [x] Built-in: no change (shots identical to master).
- [x] `scripts/gates.sh` green.

## Affected files

- `src/ui/dialogs/settings_dialog.rs` — the boxes' value when disabled,
  and Save.
- `tests/settings_dialog_update_source.rs` — the new checks (see As built).

## Notes

- The user, 2026-12-10, after seeing winvm's Store package Settings
  (option 2: "grey and empty, the saved value kept").

## As built

- `src/ui/dialogs/settings_dialog.rs`:
  - when `update_source.settings_note()` is `Some`, the two update boxes
    are deactivated and set to unchecked (`updates_managed`);
  - Save then takes `auto_check_updates` and `update_channel` from the
    current settings instead of the boxes. With the built-in updater
    nothing changes;
  - `SettingsUi::saved_settings()`: what Save left behind, a seam for the
    test, as `font_size_input` is for T0145.
- The checks are in a new file, `tests/settings_dialog_update_source.rs`,
  not in `tests/settings_dialog_layout.rs`, so they don't meet T0162's
  work on that file. One test, `update_boxes_follow_the_update_source`:
  - the settings have `auto_check_updates = true` and channel Beta;
  - for each source it checks both boxes' (active, checked) state: Store
    and Flatpak `(false, false)`, built-in `(true, true)`;
  - for each source it presses Save and checks that `true, Beta` comes
    back;
  - for the built-in source it also clears both boxes, presses Save, and
    checks `false, Stable`: Save still writes what the boxes show.

## Verification

- **Red run** on master's dialog with the new test
  (`../T0161.saved/red.log`, through `scripts/gates.sh`). The Save checks
  pass, as the ticket expected, and the look fails:
  ```
  Flatpak: "Auto-check for updates" (active, checked) = (false, true), want (false, false)
  Flatpak: "Include pre-releases" (active, checked) = (false, true), want (false, false)
  MicrosoftStore: "Auto-check for updates" (active, checked) = (false, true), want (false, false)
  MicrosoftStore: "Include pre-releases" (active, checked) = (false, true), want (false, false)
  ```
- **Save mutant**: the fix with Save writing the boxes' values again,
  which is the bug the ticket warns about (`../T0161.saved/mutant-save.log`):
  ```
  Flatpak: Save wrote auto_check_updates = false, update_channel = Stable; want true, Beta
  MicrosoftStore: Save wrote auto_check_updates = false, update_channel = Stable; want true, Beta
  ```
- **Gates** green on the fix (`../T0161.saved/gates-1.log`).
- **Shots** (font 18, light and dark), scenario
  `docs/pr/scenarios/settings-update-source.sh`, which saves the
  pre-release channel. `shoot.sh` keeps `auto_check_updates` false, so
  "Auto-check for updates" is empty in every shot; the test covers it
  saved on.
  - Flatpak and Store: four throwaway debug builds, master `0b18ce9` and
    the branch `f672711`, whose `current_update_source()` returns
    `Flatpak` or `MicrosoftStore` (never committed). Before, "Include
    pre-releases" is greyed and ticked. After, it is greyed and empty.
    The plugin box stays active, and the note is unchanged. Montage:
    `uitest-T0161/sources-<theme>.png`.
  - Built-in: `compare.sh`, master against the branch. The shots are
    identical, 0 pixels differ in both themes (`compare -metric AE`).
- **Shots with "Auto-check for updates" saved on** (asked by the
  orchestrator: it is the box the user saw ticked), scenario
  `docs/pr/scenarios/settings-update-source-auto-on.sh`, on the same
  four forced builds. Before, both update boxes are greyed and ticked;
  after, greyed and empty. Montage: `uitest-T0161/sources-auto-<theme>.png`.
  - `shoot.sh` writes `"auto_check_updates": false`; the scenario
    repeats the key with `true`. The parser rejects the duplicate, and
    its per-key fallback (T0100) keeps the last value (the run log's
    `settings:` line shows the file).
  - Safe only in the forced builds, whose start-up check needs
    `UpdateSource::BuiltIn`. The scenario refuses any other binary: run
    on `target/debug/FerrisPad`, it exits 2 before the app starts.
    `shoot.sh` is unchanged.

## Review

- ferrispad-3a approved the branch at 030ae89 (5/5 mutants killed), CI 4/4 green.

## User verification

- 2026-12-10: the user verified the PR ("ok 333 e 334").
