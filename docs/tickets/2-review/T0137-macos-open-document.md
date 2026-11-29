---
id: T0137
title: On macOS, files opened from Finder open in FerrisPad
status: review          # todo | review | done
created: 2026-11-29
severity: ~
area: ui
release: 0.9.11
depends-on: []        # T0134 dropped by ferrispad-03: the event arrives inside the running app
issue: 278
---

## Goal

On macOS, Finder does not start a second process to open a document.
LaunchServices sends an open-document event to the app instead: to the
running FerrisPad, or to a new one at launch, with no file in `argv`.
FerrisPad registers no handler for that event, so a file opened from
Finder (double-click, "Open With", a drop on the Dock icon) probably
does not open at all. The fix belongs with #268: files opened from
Finder land as tabs in the running window.

## In scope

- **First, confirm today's behaviour** on macOS, and record it in the
  ticket: a double-click at launch, and while FerrisPad runs.
- **The handler:** register FLTK's open callback (`fl_open_callback`,
  through fltk-rs). It sends a `Message` that opens each path through the
  same CLI open path as T0134's forwarded files.
- **Both moments:** at launch (the event arrives once the app runs, after
  the window is built) and while running. Files from a launch event and
  from `argv` open in order, without duplicates.
- Paths from the event are treated like the forwarded ones: absolute,
  canonicalized, with the same checks as File → Open.

## Out of scope

- The Unix socket (T0134): a second process started from a terminal on
  macOS still uses it.
- The `Info.plist` document types, unless the check shows they are
  missing. Then they get a ticket of their own.

## How to test

### Tests

```bash
nix develop -c cargo test open_document
```

- The path handling of an event is a pure function: relative or
  non-UTF-8 input is rejected; duplicates of `argv` files are dropped.

### Manual check (pending the user on macOS)

1. Quit FerrisPad. Double-click a `.txt` file associated with FerrisPad.
   Expected: FerrisPad starts with the file in a tab.
2. With FerrisPad running and minimized, double-click another file.
   Expected: it opens as a tab in the running window, which comes to the
   front.
3. Drop a file on the Dock icon: same as step 2.

## Acceptance criteria

- [ ] Today's behaviour is recorded.
- [ ] Finder opens land in the running window, at launch and while
      running.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings (CI macOS job green).

## Affected files

- `src/main.rs`: register the open callback.
- `src/app/domain/messages.rs`, `src/dispatch.rs`: reuse T0134's message.

## Notes

- Part of #268 (split from T0134 by the orchestrator, ferrispad-03).
- Order: last, after T0134, T0136 and T0135.

## What was done

### Today's behaviour (from the code; to be confirmed on a Mac)

This session runs on Linux, so today's behaviour was read from the
sources, not seen.
- FerrisPad registers no open-document handler: no
  `raw_open_callback`/`Fl_open_callback` anywhere in `src/`.
- FLTK 1.4.5 (`Fl_cocoa.mm`, `application:openFile:`) returns `NO` when no
  handler is set. A launch event's files are queued while the app starts,
  then thrown away by `drain_dropped_files_list` because no handler is set.
- So a file opened from Finder does not open, at launch or while
  FerrisPad runs. At launch FerrisPad starts with no file, since argv
  holds none.
- The user's macOS check (recipe below) confirms or corrects this.

### The handler

- **`src/app/services/open_document.rs`** (new):
  - `open_document_path(raw: &[u8]) -> Option<String>` is the pure check:
    valid UTF-8, absolute, non-empty, no NUL. A relative or non-UTF-8 name
    is dropped and logged.
  - `on_open_document` is the FLTK callback. It reads the C string FLTK
    passes (one path per call, main thread), checks it, and queues
    `Message::DeferredOpenCliFile(path)` with `defer_send` after
    `OPEN_DOCUMENT_DELAY` (0.01 s). There, as for a path from the command
    line, `resolve_cli_open_target` canonicalizes the parent and refuses a
    folder or a missing parent, and `open_cli_path` opens the file.
  - The delay puts a launch event's file after the session restore and
    the argv files, which are queued at 0 to about 0.01 s after the
    window is built. Events come later, so their files open after those,
    in arrival order.
  - A file already open switches to its tab (`open_file`'s
    `find_by_path`), so a file from both argv and an event never makes a
    second tab. With tabs off, the T0138 prompt applies as for any open.
  - `register_open_document_handler` (macOS only) installs it with
    `fltk::app::raw_open_callback`.
- **`src/main.rs`** registers it right after the message channel is
  created. That is before any window is built and before the event loop
  first runs, because FLTK drops a launch event's files if no handler is
  set when they are delivered.
- **Orchestrator's decision (ferrispad-03):** this does not depend on
  T0134's socket. The event arrives inside the running app, so the paths
  take the same message path as the command line (`DeferredOpenCliFile`).
  `depends-on` is cleared.
- **Compiled where:** the callback is built for macOS and for the tests
  (`cfg(any(target_os = "macos", test))`), so its code compiles and
  partly runs on Linux too. `register_open_document_handler` and the
  `main.rs` call are macOS-only. Only CI's macOS job compiles them, and
  there the macOS clippy and tests run as well.

### Tests

`nix develop -c cargo test open_document` (Linux, here):
- `open_document_absolute_utf8_path_is_kept`;
- `open_document_relative_empty_or_non_utf8_is_dropped`: relative, `./`,
  empty, non-UTF-8 and NUL-containing names;
- `open_document_callback_ignores_what_it_must_not_open`: the real
  callback with a null pointer, a relative path and a non-UTF-8 name
  returns before any FLTK call.

There is no red test. The defect is the missing macOS event handler, which
no test on Linux can drive, and an event from LaunchServices can't be
synthesized in CI. The manual macOS recipe below is the evidence (UI-only,
as `engineering-standards.md` allows).

### Info.plist: no document types

The `.app`'s `Info.plist` (`release.yml`, `build-releases.sh`) declares
no `CFBundleDocumentTypes`. So FerrisPad is not offered in Finder's
"Open With" list for any file type. It can still be chosen through "Open
With → Other…" with "All Applications". The Dock icon probably refuses
dropped files. Per the ticket, that needs its own ticket, which was
reported to ferrispad-03. The recipe below works around it.

## macOS recipe (pending the user)

Use a FerrisPad.app built from this branch: the CI macOS job's build, or
`./scripts/build-releases.sh` on the Mac, option 3. Use a throwaway
config: `export XDG_CONFIG_HOME=$(mktemp -d)` does not apply to an app
started by Finder, so back up `~/Library/Application Support/ferrispad`,
or accept that its session and settings are used.

1. **At launch.** Quit FerrisPad. In Finder, select a `.txt` file, then
   File → Get Info → "Open with:" → Other… → enable "All Applications" →
   FerrisPad.app → Add; then double-click the file.
   Expected: FerrisPad starts with the file in a tab (after the restored
   session's tabs, if any). Before this branch: it starts with no file.
2. **While running.** With FerrisPad open (and minimized), double-click a
   second such file.
   Expected: it opens as a new tab in the running window, and FerrisPad
   comes to the front. Whether a minimized window restores itself is
   macOS's choice: note what happens.
3. **Open With.** Right-click a file of another type (for example `.md`) →
   Open With → Other… → FerrisPad.
   Expected: as in step 2.
4. **Dock.** Drag a file onto FerrisPad's Dock icon.
   Expected without document types in `Info.plist`: the Dock probably
   refuses the drop (no highlight). If it accepts it, the file opens as in
   step 2. Report which.
5. **The same file twice.** Double-click the file from step 2 again.
   Expected: FerrisPad switches to its tab; no second tab.
