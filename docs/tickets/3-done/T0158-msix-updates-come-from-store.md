---
id: T0158
title: Run from the Microsoft Store's package, FerrisPad leaves updates to the Store
status: done            # todo | review | done
created: 2026-12-01
severity: ~
area: process
release: 0.9.11
depends-on: []
issue: 326
---

## Goal

FerrisPad is going to the Microsoft Store as an MSIX package (T0159), first
with 0.9.11. A Store app is updated by the Store. FerrisPad's built-in
updater must stay out of the way there, for three reasons:

- the package's folder (`C:\Program Files\WindowsApps\…`) is read-only, so
  the self-replace would fail;
- the Store's policies don't allow an app to update itself;
- the updater would offer GitHub's builds, and those are not the Store's.

The same app run from the .zip or the .exe keeps its updater as today.
FerrisPad already does this for the Flatpak:

- `is_flatpak()` (`src/app/services/updater.rs`) turns off the start-up
  check (`src/main.rs`, `!is_flatpak()`);
- Help → Check for Updates says where updates come from
  (`src/ui/dialogs/update.rs`).

## In scope

- Detect at run time that the process runs from an MSIX package: on
  Windows, `GetCurrentPackageFullName` (windows crate, feature
  `Win32_Storage_Packaging_Appx`) succeeds; it returns
  `APPMODEL_ERROR_NO_PACKAGE` outside one. Elsewhere it is always false.
- One rule for "who delivers updates": a pure function, from (Flatpak,
  MSIX package) to *built-in updater* / *Flatpak* / *Microsoft Store*. The
  start-up check and Help → Check for Updates both use it, in place of
  their two `is_flatpak()` calls.
- In the Store package:
  - no start-up check;
  - Help → Check for Updates says updates come from the Microsoft Store;
  - Settings → Updates' two check boxes are disabled with the same reason.
    Check how the Flatpak shows them today, and do the same for both.
- Unit tests for the rule, and for the detection's "no package" path
  (the plain .exe in winvm, and every non-Windows build).

## Out of scope

- Building the MSIX package and the Store submission (T0159).
- Plugin update checks: they fetch plugins, not FerrisPad, and stay as they
  are.
- Where settings live in a package (Windows redirects `%APPDATA%` writes of
  packaged apps): T0159 checks it on the real package.

## How to test

### Unit tests

```bash
nix develop -c cargo test update_source
```

The rule's table is complete:

| Flatpak | MSIX | Updates come from |
|---|---|---|
| no | no | built-in updater |
| yes | no | Flatpak |
| no | yes | Microsoft Store |

A test also checks that the detection reports "no package" on a non-Windows
build.

### Windows, outside a package (winvm)

1. Put master's and the branch's `.exe` into the VM. Start the branch's
   with `$W launch`, then open Help → Check for Updates.
2. Expect the same dialog as master's. The VM has no network, so both
   report that the check failed, with the same message.

### Windows, inside a package

This needs T0159's package. It is tested there: Help → Check for Updates
names the Microsoft Store.

### Gates

`scripts/gates.sh` green; the Windows CI job builds without warnings.

## Acceptance criteria

- [x] One function decides who delivers updates; both callers use it, and
      no `is_flatpak()` call is left in the update paths.
- [x] Outside a package, on every platform, nothing changes (winvm and
      Linux shots identical to master's).
- [x] Unit tests green; `scripts/gates.sh` green.

## As built

- **The rule** (`src/app/services/updater.rs`): `update_source(in_flatpak,
  in_msix_package)` returns `UpdateSource::{BuiltIn, Flatpak,
  MicrosoftStore}`. The Flatpak is checked first, though the two never
  meet. `current_update_source()` feeds it `is_flatpak()` and
  `is_msix_package()`. Each source carries its texts: `elsewhere_notice()`
  for Help → Check for Updates, `settings_note()` for Settings; both are
  `None` for the built-in updater.
- **The detection:** `is_msix_package()` on Windows calls
  `GetCurrentPackageFullName` with a zero-length length and a null buffer,
  in one commented `unsafe` call. `package_status_is_packaged` reads the
  answer:
  - `ERROR_INSUFFICIENT_BUFFER` (122) means the process is in a package;
    `ERROR_SUCCESS` also counts, though it can't occur with a zero length;
  - `APPMODEL_ERROR_NO_PACKAGE` (15700) means no package;
  - anything else also counts as no package, so the built-in updater
    stays, as before.

  The three codes are literals checked against the windows crate's
  constants by a compile-time assert on Windows. Off Windows,
  `is_msix_package()` is the "no package" answer. The feature
  `Win32_Storage_Packaging_Appx` is added to the `cfg(windows)` windows
  dependency only.
- **The detection keys on the process's package identity, not its path.**
  Starting the .exe by its path inside `WindowsApps` gives no identity;
  the Start entry, the AUMID and the app execution alias do.
- **The callers:**
  - the start-up check in `src/main.rs` runs only when the source is
    `BuiltIn`;
  - `check_for_updates_ui` shows the source's notice and returns.

  No `is_flatpak()` is left in the update paths. It stays in
  `preview.rs`, which is about the preview folder, not updates.
- **Settings** (`build_settings_dialog_for`, with `build_settings_dialog`
  passing the current source):
  - Today the Flatpak's Settings left the boxes active.
  - Now, for the Flatpak and the Store, "Auto-check for updates" and
    "Include pre-releases" are deactivated. They keep their values, which
    Save writes back unchanged.
  - The note under them reads "Updates come from Flatpak." or "Updates
    come from the Microsoft Store.", then "Plugins: checked on GitHub once
    per day."
  - "Auto-check plugin updates" stays active.
  - Outside both, the dialog is unchanged.

## Verification

Outputs in `~/Code/personal/ferrispad-wt/T0158.saved/`.

- **Unit tests:** `nix develop -c cargo test update_source`, 4 passed:
  - `update_source_table_is_complete`, the whole table, including the
    (yes, yes) case;
  - `update_source_notices_name_who_delivers`;
  - `update_source_package_status_reads_the_query` (122 and 0 packaged;
    15700, 87 and `u32::MAX` not);
  - `update_source_no_package_for_a_plain_build`.
- **The Settings UI test** `tests/settings_dialog_layout.rs`
  (`settings_dialog_labels_fit`) builds the dialog for each source. It
  checks that the two boxes are inactive exactly for Flatpak and Store,
  that the plugin box stays active, that the note is there, and that the
  layout fits. Green.
- **Linux:** `compare.sh docs/pr/scenarios/settings.sh`, fonts 16 and 18,
  light and dark. Master's and the branch's shots are byte-identical
  (`cmp`).
- **Linux, Settings as the Flatpak and the Store** (font 18, light and
  dark): two throwaway builds of the branch whose `current_update_source()`
  returns `Flatpak` or `MicrosoftStore`, shot with `shoot.sh` and
  `settings.sh`, never committed. Both boxes are greyed, and the note fits
  its two lines. A longer note that kept "no personal data is sent" wrapped
  to a third line outside its frame, so the note stays as it is. Montage:
  `uitest-T0158/settings18/settings-sources-<theme>.png`.
- **Windows outside a package** (winvm,
  `docs/pr/scenarios/windows/check-updates.sh`):
  - Builds: CI's build of the branch `04f2b4f`, against `5761918` for
    master. `5761918` differs from master `eb849a4` only by a unit test,
    and master's own run kept no Windows artifact.
  - Both show "Update Check Failed": "Failed to connect to update server".
  - The network error's detail differs between runs ("timeout: global"
    against "No such host is known"). That comes from the VM's missing
    network, not the code.
  - Shots: `win-branch/`, `win-master/`.
- **Windows inside a package:** T0159's test package (its winvm run). The
  updates dialog names the Microsoft Store, the two Settings boxes are
  disabled, and there is no start-up check.
- **Gates:** `scripts/gates.sh` green (`gates-1.log`, and the pre-commit
  hook). CI is green on `04f2b4f`, including `build (windows x64)`, which
  fails on any warning.

## Affected files

- `src/app/services/updater.rs` — the rule and the MSIX detection.
- `src/main.rs` — the start-up check.
- `src/ui/dialogs/update.rs`, `src/ui/dialogs/settings_dialog.rs` — the
  messages and the disabled check boxes.
- `tests/settings_dialog_layout.rs` — the Settings dialog for each source.
- `docs/pr/scenarios/windows/check-updates.sh` — Help → Check for Updates
  in winvm.
- `Cargo.toml` — the windows crate feature.

## Notes

- The user, 2026-12-01, after SignPath declined: publish on the Microsoft
  Store from 0.9.11. The Store signs an MSIX package itself, so Store users
  get no SmartScreen warning, and the account is free for individuals.

## Review

- ferrispad-3a approved the branch at 0853969 and again at b285e2f (docs only: the Settings montage for each update source, the scenario's temp-file cleanup). CI 5/5 green on b285e2f. The in-package behaviour was shot in T0159's test package (PR #330).

## User verification

- 2026-12-10: the user verified the PR ("ok 327, 329 e 330").
