---
id: T0253
title: Every save of the session keeps the cursor of the tab that is shown
status: done
created: 2026-12-29
severity: moderate
area: session
release: 1.0.0
depends-on: [T0239]
issue: 523
---

## Goal

The session keeps each tab's cursor. For the tab that is shown, the place is stored only
when the user goes to another tab or quits. The save every 30 seconds, Session > Save As
and the save after an unclean quit do not store it first, so the tab comes back at an
older line.

## In scope

- Every way of saving the session stores the shown document's cursor first, in one place.
- The 30 second save still happens only after a change, as today.

## Out of scope

- The scroll position.
- Which tabs a session holds.

## How to test

### Regression test (red first)

A test: a document with the cursor stored at line 1, the cursor moved to line 500, the
session saved in each of the three ways and read back.

- Before: line 1. After: line 500.

The tests: `a_tab_keeps_its_cursor` (`tests/tab_cursor.rs`) and
`a_restored_cursor_fits_the_text` (`tests/fltk_main_thread.rs`).

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test tab_cursor --test fltk_main_thread' scripts/gates.sh
```

### By hand

FerrisPad has no command for Save As of a session (see *What was done*), so the
recipe uses the 30 second save. With a throwaway config:

1. Settings: Session Restore "Full (including unsaved)". Open a long file, go to line 500, type a
   letter.
2. Wait 31 seconds, then press the Right key once: the session is saved.
3. Kill FerrisPad (`kill -9 <pid>`) and start it again. Expect line 500, with
   the letter. Before: line 1, with the letter in line 500.

## Acceptance criteria

- [x] The three ways, and a quit, keep the cursor.
- [x] No work when nothing changed: 0 % CPU when idle.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/controllers/session.rs` (`save_now`, the restored cursor),
  `src/app/controllers/tabs.rs` (`store_cursor`, moved from `state.rs`),
  `src/app/state.rs`, `src/dispatch.rs`, `src/main.rs` (the callers),
  `src/app/services/session.rs` (`save_session` is private to the crate)
- `tests/tab_cursor.rs`, `tests/fltk_main_thread.rs`,
  `docs/pr/scenarios/session-cursor-crash.sh`

## What was done

- **One place.** `SessionController::save_now`, which every save already goes
  through, now stores the cursor before it writes. It takes the editor as an
  argument, so a new caller does not compile without it. The function behind
  it, `save_session`, can no longer be called from the binary (`main.rs`,
  `dispatch.rs`). The function T0239 made, `store_cursor`, moved unchanged from
  `AppState` to `TabManager`; a tab switch still calls it.
- **Every caller of the save:** the 30 second save, Save As, the unclean quit,
  Quit, a session switch and the save right after a restore. Quit and the
  session switch had their own call, now removed.
- **The split view** changes nothing: the cursor is the main editor's, stored
  in the document whose text that editor shows.
- **Save As is not reachable today.** `Message::SessionSaveAs` has a handler, but
  no menu item, key or dialog sends it. The Sessions dialog switches to a new
  name, which saves the old session and starts an empty one. The handler is
  fixed with the others; adding a command is not in this ticket.

### What makes the 30 second save write

A flag set by an edit, by opening, saving or closing a file, by moving or
grouping tabs, and by the reading order. A cursor move, a scroll or a tab
switch does not set it, and that is unchanged: the test moves the cursor, runs
the save with 31 seconds passed, and finds no file written. There is no timer
either: the check runs when the window handles an event, so the write comes
with the first event after the 30 seconds.

So with only a cursor move and then a crash, the tab comes back at the line the
cursor was at when the session was last written: at the last change that was
saved, or where the tab was restored at the start. Writing on every cursor
move would cost disk writes while the user only reads.

### The unclean quit

The save after the main loop runs when the windows closed without Quit, for
example when an installed update restarts FerrisPad. The windows are hidden but
not destroyed, so the editor, its text and its cursor are still there; the test
reads them after the same `fltk::app::quit()`. The cursor is only read. If the
editor shows no open document, nothing is stored. After a crash or a `kill`,
this code does not run: the last 30 second save counts.

### The position read back was not checked

The ticket expected a check when a position is read back. There was none in
FerrisPad: FLTK limits a position to the text's length, but takes one inside a
character. A session of "Saved Files Only" can hold such a position: it is one in
the edited text, and the file that is restored is the one on disk. Storing the
cursor at every save makes that more likely, so a restore now limits the
position to the text and moves it to the start of its character.

### The red tests

Before the fix, with the cursor at byte 1293 of a 200-line file and 0 stored:

```
the 30 second save: 0, not 1293
Save As: 0, not 1293
the unclean quit: 0, not 1293
```

and, for `aéé` and a newline (6 bytes), positions 0 to 7, the largest, -1 and
the smallest number:

```
  left: [0, 1, 2, 3, 4, 5, 6, 7, 2147483647, -1, -2147483648]
 right: [0, 1, 1, 3, 3, 5, 6, 6, 6, 0, 0]
```

Both pass after it. The full gates: 1504 passed, 0 failed. The test sets the time of the last save 31 seconds back
instead of waiting; the field is public for that.

### In the real app

`docs/pr/scenarios/session-cursor-crash.sh`: line 120 of a 200-line file, one
letter typed, 31 seconds, one key, `kill -9`, a new start. The session on disk
after the kill has `cursor_position` 0 on master and 1073 on the branch; the
tab comes back at `Ln 1, Col 1` on master and at `Ln 120, Col 3` on the branch.
The scenario shares its restart with the `session-part-*.sh` ones, whose
`restart_app` is now split in two.

## Notes

- Read in the code in the review of T0239 (PR #495), whose function stores the cursor.
- In 1.0.0 by the user's decision of 2026-12-29.

## Approved (2026-12-30)

The user approved the PR and its merge.
