---
id: T0239
title: A new tab does not lose the last tab's cursor
status: done
created: 2026-12-28
severity: minor
area: ui
release: 1.0.0
depends-on: []
issue: 494
---

## Goal

Press Ctrl+T, or File > New File, then go back to the tab you were in: its
cursor is no longer where it was, and the view with it. Switching between
existing tabs keeps both.

## In scope

- Every way of opening a new tab stores the cursor of the tab that was
  active, as a switch does. Going back to it shows the same view a tab
  switch leaves: the scroll position itself is not stored, the view returns
  to the cursor.
- One place does it, so that a new way of opening a tab cannot forget it.

## Out of scope

- Keeping undo history or selections beyond what a tab switch keeps today.

## How to test

### Regression test (red first)

A main-thread test: two lines of text, cursor in the second, New File, back to
the first tab.

- Before: the cursor is elsewhere. After: it is where it was. The same for a
  file opened from the dialog, the tree, the command line, a plugin and MCP.

### By hand

1. Open a long file, click in the middle, press Ctrl+T, then click the first
   tab again. Expect the same place, with the cursor in it.

## Acceptance criteria

- [x] Each way of opening a tab keeps the cursor of the tab that was active,
      and going back to it shows the same view a tab switch leaves.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/controllers/tabs.rs` (`add_untitled`), `src/app/state.rs`
  (`switch_to_document`)
- `tests/tab_cursor.rs` (the regression test),
  `docs/pr/scenarios/tab-cursor.sh`

## What was done

- **The cause.** `switch_to_document`, `switch_session` and `file_quit` each
  stored the editor's cursor in the *active* document. But `TabManager`
  makes a tab active as soon as it adds it, before the editor shows it. So
  the old tab's cursor went into the new document, and the old tab kept the
  one stored the last time it was left (0 if it never was).
- **The fix.** One function, `AppState::store_cursor`, puts the cursor in the
  document whose buffer the editor shows (`TabManager::doc_by_buffer_mut`),
  whichever is active. The three places call it. Every way of opening a tab
  ends in `switch_to_document`, so no caller has anything to remember.
  `file.rs` and `session.rs` are not touched.
- **Two more symptoms of the same cause**, cured by the same line:
  - a file opened from the middle of another one opened at that place, not
    at its start;
  - closing the active tab stored the closed tab's cursor in its neighbour,
    which was then shown at the wrong place.
- **What a switch keeps** is unchanged: the cursor. The selection is in the
  document's own buffer. The view (row and column) is not stored: it scrolls
  until the cursor shows. Opening a tab now leaves the same view a switch
  leaves; in the test, row 129 and column 1762 px for both.

### The red test

`tests/tab_cursor.rs` opens tabs through the functions behind New File, the
dialog (one file, and two at once), the tree and plugins (`open_file`), Open
Recent, the command line and MCP's `open_file`, then closes a tab. The first
tab has its cursor at byte 1293, far along a 300-character line 150. Before the
fix, all six ways and the close failed:

```
New File, back in the first tab: 0, not 1293
New File, the view's row: 1, not 129
New File, the view's column: 0, not 1762
a file (dialog, tree, plugin), the new tab: 20, not 0
a file (dialog, tree, plugin), back in the first tab: 0, not 1293
...
closing the tab beside it: 0, not 1293
```

The same test covers the other two callers of `store_cursor`: the cursor is
kept after switching to another session and back, and Quit saves the cursor
where it is now, not where it was at the last tab switch. Without the call in
`switch_session` it fails with `another session and back: 0, not 1293`;
without the one in `file_quit`, with `Quit, the saved cursor: 0, not 1293`.

After the fix: `test result: ok`; the full gates, with master merged in: 1416 passed, 0
failed. The tail, line-range and streamed opens are not
driven by the test, since they start in modal dialogs; they return the same
`SwitchToDocument` action. Session restore sets each cursor itself, after the
last tab is added, and does not change.

## Notes

- Found while reviewing T0223 (PR #468); `master` has it too. `add_untitled`
  makes the new tab active before `switch_to_document` stores the old one's
  cursor.
- In 1.0.0 by the user's decision of 2026-12-28.

## Approved (2026-12-29)

The user approved the PR and its merge.
