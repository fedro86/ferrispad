---
id: T0128
title: Session restore reopens the tab that was active, not the last one
status: review
created: 2026-11-28
severity: minor
area: ui
release: 0.9.11
depends-on: []
issue: 260
---

## Goal

Restoring a session should leave the same tab active as when FerrisPad was
closed. Instead, the last restored tab is always active: with `a`, `b` and
`c` open and `a` active, FerrisPad reopens on `c`.

## Cause (confirmed by the red test)

`src/app/controllers/session.rs` restores the documents in order and calls
`tab_manager.set_active(id)` when `i == target_index`
(`session_data.active_index`). But every later `add_from_file`,
`add_from_buffer` or `add_untitled` in `src/app/controllers/tabs.rs` sets
`self.active_id = Some(id)` again, so the last document added wins.

## In scope

- A red test first, in the session controller's tests (or `tests/`): restore
  three documents with `active_index = 0`, and assert that the active
  document is the first. On master it must fail because the third one is
  active.
- The fix, in one rule: the restore picks the active document once, after
  every document is added, through the id it recorded for `target_index`.
  An out-of-range or missing index falls back to the last document, as today.
- The same for every restore path in that function (files, large or
  read-only files, temp-backed unsaved documents), so none of them can move
  the active tab after the choice.

## What was done

- `SessionController::restore_data` (`src/app/controllers/session.rs`)
  records the id of the document at `active_index` while it restores, for
  a file and for an unsaved untitled document alike. It activates that id
  once, after the last document is added. If that document was not
  restored (skipped, unreadable, or an index past the end), no choice is
  made and the last document added stays active, as before. This function
  has two restore paths (a file, and an untitled document from its temp
  file); a large file is skipped, never restored, so it has no third one.
- Red test first: `restore_keeps_the_active_document`, a main-thread check
  (`session::main_thread_checks`, run by `tests/fltk_main_thread.rs`,
  because it builds real `TextBuffer`s). Four cases, all through
  `restore_data`:
  - three files, `active_index` 0, SavedFiles: `a.txt` is active;
  - three files, `active_index` 1, Full: `b.txt`;
  - two unsaved untitled documents and a file, `active_index` 1, Full:
    `Untitled 2`;
  - three files, `active_index` 7: `c.txt`, the last (the fallback).

  On master (fd02f86, with only the test added) it failed for the bug's
  reason:
  ```
  thread 'main' panicked at src/app/controllers/session.rs:427:9:
  assertion `left == right` failed: active_index 0 over three files
    left: "c.txt"
   right: "a.txt"
  test restore_keeps_the_active_document ... FAILED
  ```
  The run is saved in `~/Code/personal/ferrispad-wt/T0128.saved/red-T0128.txt`.
- Gates via `scripts/gates.sh` on the private Xvfb: fmt and clippy clean,
  lib 718 passed, `fltk_main_thread` 13 passed (the new check included),
  every other binary ok (`T0128.saved/gates-T0128.txt`).
- The scenario `docs/pr/scenarios/session-active-tab.sh` writes a saved
  session (three fixtures, the first one active) into the run's own
  `XDG_DATA_HOME` before the app starts. compare.sh, master against this
  branch, light and dark: before, `hello.rs` (the last tab) is active;
  after, `notes.txt`, and the status bar shows its path.

### Review (ferrispad-90, on c8299ef): **APPROVE**

Gates rerun green (lib 718 passed). A red probe (master's `set_active`
put back on both paths) fails the check with `left: c.txt`,
`right: a.txt`. Nothing after `restore_data` activates another tab, and
the T0101 merge appends foreign entries, so it does not shift the index.
The save-side note below checks out.

## Out of scope

- The order of the tabs and tab groups, cursor and scroll positions.
- Making `add_from_file` stop activating the new tab: other callers (open
  file, new tab) rely on it.

## How to test

1. `scripts/gates.sh`: green, including `restore_keeps_the_active_document`
   in `tests/fltk_main_thread.rs`. Alone, under a private Xvfb (as
   `gates.sh` runs it): `cargo test --test fltk_main_thread`. Before the fix
   it fails with `left: "c.txt"`, `right: "a.txt"` (see What was done).
2. Manual: open `a.txt`, `b.txt` and `c.txt` with session restore on, click
   the `a.txt` tab, quit, and start FerrisPad again. `a.txt` is active, and
   the status bar shows its path. On master, `c.txt` is active.

## Acceptance criteria

- [x] The red test fails on master for the reason above, and passes with
  the fix.
- [x] No other session test changes behaviour.

## Affected files

- `src/app/controllers/session.rs`: the fix and the main-thread check.
- `tests/fltk_main_thread.rs`: runs the check.
- `docs/pr/scenarios/session-active-tab.sh` and the scenario table in
  `docs/pr/scenarios/README.md`.

## Notes

- Found by ferrispad-3b while working on T0127's tab-bar scenario.
- Seen while fixing, not changed here (reported to the orchestrator):
  the save side writes `active_index` as the active tab's position among
  all tabs, but the saved list skips some tabs (an empty untitled tab in
  Full mode, every untitled tab in SavedFiles mode). With such a tab before
  the active one, the index points one entry too far, and a restore
  activates the next tab.
- Also seen, in the montages (ferrispad-90, not investigated): before and
  after alike, the restored tab opens with the cursor at the end of the
  file, although the session says `cursor_position` 0. Cursor positions
  are out of scope here; reported to the orchestrator.
