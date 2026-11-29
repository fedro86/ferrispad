---
id: T0135
title: A setting turns off opening files in the running window
status: done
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

## User verification, and the change it asked for

The user tested #285 on 2026-11-29: it works. The user's test showed that
switching it on took a restart. The running instance decided to listen
only at startup, while **off** took effect at once, because the next
launch reads `settings.json`. The user chose to apply it immediately,
both ways.

- **`single_instance::Server`** (Unix): `Listener::serve` now returns a
  `Server` instead of a bare thread handle. `Server::stop` stops it
  cleanly: it raises a stop flag, wakes the blocking `accept` with a
  connection of its own (the thread sees the flag and ends), joins the
  thread, and removes the socket if it is still ours.
  - There is no timer and no polling.
  - A request in progress finishes first, within its 2 s deadline.
  - A self-connect was chosen over `shutdown(2)` on the listening socket,
    which wakes `accept` on Linux but not on macOS.
- **`controllers::single_instance::SingleInstanceController`:** holds
  this instance's endpoint and a factory for the request handler.
  - `set_listening(true)` starts serving, with the private directory
    checked again and a stale socket replaced, as at startup.
  - `set_listening(false)` stops serving and removes the socket.
  - A live instance on the endpoint keeps it.
- **`AppState::settings_saved`** (the Settings dialog's Save) applies the
  settings, then `sync_single_instance`: it listens while tabs are on
  (fixed for the run) and the option is on. `main.rs` builds the
  controller after `AppState`, calls the same sync at startup, and stops
  the listener at exit. That replaces its own bind, serve and remove.
- **For Windows,** after #276 lands: the controller only uses `endpoint`,
  `listen`, `serve` and `Server::stop`. The pipe's `Server::stop` will
  wake `ConnectNamedPipe` the same way, with a client connection of its
  own.
- **Tests:**
  - `single_instance_listener_stops_and_restarts_in_process`: Sent, then
    stop: no socket and NoServer, then a new start: the socket is back
    and Sent.
  - `single_instance_controller_follows_the_setting` and
    `..._without_endpoint_never_listens`.
  - `tests/running_window_setting.rs`: the real main window and
    `AppState`, with `settings_saved` off, then on. A UI test, run on the
    gates' private display.
- **In the real app:** `single-instance-live-toggle.sh` switches the
  option in the Settings dialog, off and then on, with no restart. The
  log after each Save:
  - on at startup: 1 socket, a launch forwarded;
  - off: 0 sockets, a launch with a window of its own;
  - on again: 1 socket, a launch forwarded.

### ferrispad-90's should-fix on the live toggle (approved at 1774cf6)

- **Bind early again.** The live-toggle change had moved the bind to
  after `AppState::new`, which left a window of tens to hundreds of
  milliseconds at startup. In that window a burst of launches, such as
  several files opened together from a file manager, each opened a
  window of its own.
  - `main.rs` binds right after the settings load, before FLTK starts,
    when tabs and the option are on, as before the live toggle.
  - It hands the bound `Listener` to the controller
    (`SingleInstanceController::new_with`). The startup
    `set_listening(true)` then only starts serving it, and connections
    made in between wait in its backlog.
  - A bound listener that is never served (the option switched off
    first) is dropped with its socket.
  - Tests: `single_instance_controller_adopts_a_listener_bound_early`
    (a launch that connects before the controller exists is served
    once, when serving starts) and
    `single_instance_controller_drops_an_unserved_listener`.
- **`Exec=FerrisPad %F`** in `ferrispad.desktop` and the FlatPark
  `.desktop`, in place of `%f`. With `%f` a file manager starts one
  process per file; with `%F` one process gets them all, since the
  command line already takes several files. This also changes what
  master did for a multi-file open, for the better: one window with all
  the files as tabs, where each file used to get a window of its own.
- **A comment on the wake-up.** `Server::stop`'s self-connect has no
  timeout, so a same-user flood of connections could make it wait on a
  full backlog.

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
5. Without restarting anything: `ls $XDG_RUNTIME_DIR/ferrispad/`.
   Expected: no `main.sock`; the first window stopped listening on Save.
6. Settings → tick the option again → Save, still with no restart.
   `ls` shows `main.sock` again, and step 2 opens `b.txt` as a tab.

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

## User verification

The user verified PR #285 at e04b65e on 2026-11-29 and approved it
("ok 285", relayed by the orchestrator, ferrispad-03). Verified:
"Open files in the running window" switched in File → Settings… →
Opening Files, off and then on again, with no restart, each change
holding at once for the next launch. The ticket moves to `3-done/`.

## Notes

- Part of #268 (split from T0134 by the orchestrator, ferrispad-03).
- Default on is the user's call at review time.
- Order: after T0134 and T0136.
