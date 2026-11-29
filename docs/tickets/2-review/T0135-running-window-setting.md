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

## How to test

### Tests

```bash
nix develop -c cargo test open_in_running_window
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

1. With throwaway XDG dirs: `cargo run -- a.txt`.
2. In another terminal: `cargo run -- b.txt`. Expected: `b.txt` opens as a
   tab in the first window (T0134).
3. Settings → untick "Open files in the running window" → OK.
4. `cargo run -- c.txt` again. Expected: a second window.

## Acceptance criteria

- [ ] The checkbox exists, defaults on, and is saved.
- [ ] Off: every launch opens its own window.
- [ ] The Settings dialog shows no clipping, light and dark, at font 18.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `src/app/domain/settings.rs`: the field and its default.
- `src/ui/dialogs/settings_dialog.rs`: the checkbox.
- `src/main.rs`: the launch decision reads the setting.
- `docs/pr/scenarios/`: a Settings scenario, if none shows the row.

## Notes

- Part of #268 (split from T0134 by the orchestrator, ferrispad-03).
- Default on is the user's call at review time.
- Order: after T0134 and T0136.
