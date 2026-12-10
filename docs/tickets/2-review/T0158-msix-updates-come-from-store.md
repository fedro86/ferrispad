---
id: T0158
title: Run from the Microsoft Store's package, FerrisPad leaves updates to the Store
status: review          # todo | review | done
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

- [ ] One function decides who delivers updates; both callers use it, and
      no `is_flatpak()` call is left in the update paths.
- [ ] Outside a package, on every platform, nothing changes (winvm and
      Linux shots identical to master's).
- [ ] Unit tests green; `scripts/gates.sh` green.

## Affected files

- `src/app/services/updater.rs` — the rule and the MSIX detection.
- `src/main.rs` — the start-up check.
- `src/ui/dialogs/update.rs`, `src/ui/dialogs/settings_dialog.rs` — the
  messages and the disabled check boxes.
- `Cargo.toml` — the windows crate feature.

## Notes

- The user, 2026-12-01, after SignPath declined: publish on the Microsoft
  Store from 0.9.11. The Store signs an MSIX package itself, so Store users
  get no SmartScreen warning, and the account is free for individuals.
