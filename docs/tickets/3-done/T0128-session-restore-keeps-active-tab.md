---
id: T0128
title: Session restore reopens the tab that was active, not the last one
status: done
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
- The save side (added by the orchestrator, ferrispad-03, 2026-11-29):
  `active_index` is saved as the active tab's entry among the saved tabs,
  not its position among all tabs. The saved list skips some tabs (every
  untitled tab in SavedFiles mode, an empty one in Full mode), so with such
  a tab before the active one the restore opened the next tab. If the
  active tab itself is not saved, the nearest saved tab, or 0. Red test
  first: [Untitled (modified), a.txt (active), b.txt] in SavedFiles must
  restore on `a.txt`.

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

### The save side (added to the scope on 2026-11-29)

- `services::session::session_documents` is split out of `save_session`,
  with the session directory passed in, so a check can build the saved
  entries without the real data directory. A refactor: the same entries,
  the same temp files. Its `SessionRestore::Off` arm, an `unreachable!()`
  that a caller could now reach, saves nothing instead.
- While it builds the entries it records each one's tab position, and
  `saved_active_index` picks the active tab's entry. If the active tab is
  not saved, it picks the nearest saved tab, the earlier one on a tie; with
  no active tab or nothing saved, 0.
- Red test first: `save_keeps_the_active_document`, a main-thread check
  next to the restore one. It opens tabs, saves them through
  `session_documents`, restores the result through `restore_data`, and
  reads the active tab. Four cases:
  - SavedFiles, [Untitled (modified), a.txt (active), b.txt]: `a.txt`;
  - Full, [Untitled (empty), a.txt (active), b.txt]: `a.txt`;
  - SavedFiles, [a.txt, Untitled (active), b.txt]: `a.txt`, the nearer
    one on a tie;
  - SavedFiles, [a.txt, b.txt, Untitled (active)]: `b.txt`.

  On the branch before this fix (c8299ef's code, with the split and the
  check added) it failed:
  ```
  assertion `left == right` failed: SavedFiles, a modified untitled tab before the active a.txt
    left: "b.txt"
   right: "a.txt"
  test save_keeps_the_active_document ... FAILED
  ```
  Saved in `T0128.saved/red-T0128-save.txt`.
- Unit test `saved_active_index_counts_only_saved_tabs` pins the index
  rule (ties, an unsaved active tab first or last, nothing saved).
- Gates via `scripts/gates.sh`: lib 719 passed, `fltk_main_thread` 14
  passed (`T0128.saved/gates-T0128-save.txt`).

### Review (ferrispad-90, on c8299ef): **APPROVE**

Gates rerun green (lib 718 passed). A red probe (master's `set_active`
put back on both paths) fails the check with `left: c.txt`,
`right: a.txt`. Nothing after `restore_data` activates another tab, and
the T0101 merge appends foreign entries, so it does not shift the index.
The save-side note below checks out.

### Delta review (ferrispad-90, on 11e26ec): **APPROVE**

A red probe (the old index put back) fails `save_keeps_the_active_document`
with `left: b.txt`, `right: a.txt`. Gates green (lib 719). Checked: opening
a file keeps a modified Untitled tab (FileController closes only a lone,
clean, empty one), quit saves the session after "Quit Without Saving", and
`merge_and_persist` appends foreign entries after ours, so the index stays
valid. Nits: the tie key `tab > active` is redundant (`min_by_key` keeps
the first minimum) and stays as documentation; the manual steps now name
the throwaway directories.

## User verification

- Approved by the user on 2026-11-29 ("ok per tutti e tre", relayed by the
  orchestrator, ferrispad-03).
- Reviewer: ferrispad-90, APPROVE on c8299ef (restore) and 11e26ec (save
  side). CI green on c147dc0.

## Out of scope

- The order of the tabs and tab groups, cursor and scroll positions.
- Making `add_from_file` stop activating the new tab: other callers (open
  file, new tab) rely on it.

## How to test

1. `scripts/gates.sh`: green, including `restore_keeps_the_active_document`
   in `tests/fltk_main_thread.rs`. Alone, under a private Xvfb (as
   `gates.sh` runs it): `cargo test --test fltk_main_thread`. Before the fix
   it fails with `left: "c.txt"`, `right: "a.txt"` (see What was done).
   `save_keeps_the_active_document` passes too; before the save-side fix
   it failed with `left: "b.txt"`, `right: "a.txt"`.
2. Manual, with throwaway `XDG_CONFIG_HOME` and `XDG_DATA_HOME` (as in
   the PR page's end-to-end steps): open `a.txt`, `b.txt` and `c.txt` with
   session restore on, click
   the `a.txt` tab, quit, and start FerrisPad again. `a.txt` is active, and
   the status bar shows its path. On master, `c.txt` is active.
3. Manual, the save side, in the same throwaway directories, with session
   restore set to "Saved files": start
   with no file, type `draft` in the Untitled tab, open `a.txt` and
   `b.txt` (File → Open), click `a.txt`, quit with "Quit Without Saving",
   and start again. `a.txt` is active. On master, and before the save-side
   fix, `b.txt` is.

## Acceptance criteria

- [x] The red test fails on master for the reason above, and passes with
  the fix.
- [x] No other session test changes behaviour.

## Affected files

- `src/app/controllers/session.rs`: the restore fix and the two
  main-thread checks.
- `src/app/services/session.rs`: `session_documents`, split out of
  `save_session`, the saved index (`saved_active_index`) and its unit test.
- `tests/fltk_main_thread.rs`: runs the checks.
- `docs/pr/scenarios/session-active-tab.sh` and the scenario table in
  `docs/pr/scenarios/README.md`.

## Notes

- Found by ferrispad-3b while working on T0127's tab-bar scenario.
- The save-side skew was seen while fixing the restore, confirmed by
  ferrispad-90, and added to this ticket by the orchestrator (see The save
  side).
- Also seen, in the montages (ferrispad-90, not investigated): before and
  after alike, the restored tab opens with the cursor at the end of the
  file, although the session says `cursor_position` 0. Cursor positions
  are out of scope here; the orchestrator will open its own ticket.
