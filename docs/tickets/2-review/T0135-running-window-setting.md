---
id: T0135
title: A setting turns off opening files in the running window
status: review
created: 2026-11-29
severity: ~
area: ui
release: 0.9.11
depends-on: [T0134]
issue: 284
---

## Goal

T0134 makes a second launch with files open them as tabs in the window
that is already running (issue #268), and gives `--new-window` as a
per-launch opt-out. A user who always wants a separate window per launch,
as before, needs a lasting choice in the Settings dialog instead of a flag
on every launch.

## In scope

- A setting `open_in_running_window` in `AppSettings`, default **on**;
  a `settings.json` without it reads as on.
- A checkbox "Open files in the running window" in the Settings dialog,
  next to the other startup and session options.
- `main.rs` reads the setting before forwarding: off means the launch
  never forwards and always starts its own window, as before T0134.
- The setting is read by the *launching* process from the shared settings
  file. A running instance does not need to reload anything.

## Out of scope

- The forwarding itself and its endpoint (T0134, T0136).
- A per-session value: the setting is global.

## What was done

- **`AppSettings::open_in_running_window`** (`src/app/domain/settings.rs`):
  default `true` in `Default`, so an older `settings.json` without the
  key reads as on, by the T0100 rule (`#[serde(default)]` on the struct).
- **The Settings dialog** (`src/ui/dialogs/settings_dialog.rs`): a new
  section "Opening Files:" under "Session Restore:", with the checkbox
  "Open files in the running window". Both labels are in the measured
  label lists, so the right column's width covers them.
  - A first try put the checkbox inside "Session Restore:". It read as a
    fourth restore option, so it got a section of its own.
  - The value is saved like the other checkboxes.
- **The decision** (`src/app/services/single_instance.rs`):
  `Launch::setting_off`. With it set, `forwarded_files` returns `None`.
  Test: `single_instance_setting_off_is_not_forwarded`.
- **`src/main.rs`:**
  - Settings now load before the forwarding decision. This is plain
    file reading, still before FLTK starts; the later load is gone and
    the same value is used.
  - The setting off means no forwarding (`setting_off`) and no listener
    (`.filter(|_| tabs_enabled && settings.open_in_running_window)`).
  - The launching process reads the setting from the shared
    `settings.json`. A running instance keeps the listener it started
    with until it is restarted: a launch with the setting off never
    sends to it anyway.
- **Tests:** `test_open_in_running_window_default_on` in
  `tests/settings_persistence.rs` (an old file reads as on, an explicit
  false round-trips), and the full struct literal there gained the field.
- **Seen in the real app** (isolated Xvfb):
  - `settings.sh`: File → Settings…, through `compare.sh`, light and
    dark, at font 16 and 18. No clipping: the longest new label ends
    well inside the right column, and the buttons are whole.
  - `single-instance-setting-off.sh`: with the setting off, the second
    launch keeps a window of its own, and no socket exists in the run's
    `XDG_RUNTIME_DIR`.
  - `single-instance.sh` on this branch still forwards (status 0), with
    0 idle CPU ticks.
- **The branch** was cut from `ticket/T0134`, and `master` was merged in
  once #272 landed (50a9fed). When T0136 (the Windows pipe) lands, its
  `main.rs` code runs under `cfg(any(unix, windows))`. The setting then
  gates the Windows pipe through the same lines.

## How to test

### Tests

```bash
nix develop -c cargo test open_in_running_window
nix develop -c cargo test single_instance_setting_off
```

- A `settings.json` without the field loads with it on; the field
  round-trips through save and load.
- The launch decision is a pure function of the CLI flags and the
  setting: off → never forward; on → forward unless `--new-window` or a
  flag that never forwards.

### Screenshots

`compare.sh` on a scenario that opens Settings, light and dark, at font
18: the new checkbox fits its row with no clipping.

### Manual check (Linux)

1. With throwaway XDG dirs: `target/debug/FerrisPad a.txt`.
2. In another terminal, as a file manager would (stdin not a terminal):
   `target/debug/FerrisPad b.txt </dev/null`. Expected: `b.txt` opens as
   a tab in the first window (T0134).
3. File → Settings… → untick "Open files in the running window" (under
   "Opening Files:") → Save.
4. `target/debug/FerrisPad c.txt </dev/null` again. Expected: a second
   window.
5. Close every window, start `target/debug/FerrisPad a.txt` again (the
   setting still off), then step 2. Expected: a second window, and
   `ls $XDG_RUNTIME_DIR/ferrispad/` shows no `main.sock`.
6. Tick the setting again, Save, restart the first window, repeat
   step 2. Expected: `b.txt` is a tab again.

## Acceptance criteria

- [x] The checkbox exists, defaults on, and is saved.
- [x] Off: every launch opens its own window, and no instance listens.
- [x] The Settings dialog shows no clipping, light and dark, at font 18.
- [x] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `src/app/domain/settings.rs`: the field and its default.
- `src/ui/dialogs/settings_dialog.rs`: the checkbox.
- `src/main.rs`: the launch decision reads the setting.
- `docs/pr/scenarios/`: `settings.sh` (no scenario showed the Settings
  dialog) and `single-instance-setting-off.sh`, listed in its README.
- `tests/settings_persistence.rs`: the default and the round trip.

## Notes

- Part of #268 (split from T0134 by the orchestrator, ferrispad-03).
- Default on is the user's call at review time.
- Order: after T0134 and T0136.
