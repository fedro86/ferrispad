---
id: T0241
title: Open the whole file when only a part of it is open
status: done
created: 2026-12-28
severity: moderate
area: ui
release: 1.0.0
depends-on: [T0216]
issue: 500
---

## Goal

With the tail of a file, or a range of its lines, open in a tab, File > Open
of the same file only goes to that tab: the whole file cannot be opened, and
nothing says why. The user can take the part for the whole file.

## In scope

- Opening a whole file looks for a tab that holds the whole file, by the
  identity T0216 gave a part; a part's tab is not that.
- The same for the other ways of opening: the tree, a drop, the command line,
  a plugin, MCP.
- Opening a part that is already open goes to its tab instead of adding a
  second one with the same lines.

## Out of scope

- Joining the edits of a part and of the whole file.

## How to test

### Regression test (red first)

In the main-thread tests of `src/app/controllers/file.rs`: open the tail of a
file, then the file.

- Before: one tab, the tail. After: two, and the whole file is active.
- Opening the same tail twice gives one tab.

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test fltk_main_thread part' scripts/gates.sh
```

### By hand

The File Too Large dialog offers only parts, so the limit is raised between
the two opens (Settings, "Max editable size (MB)").

1. Set the limit to 1, open a file of about 2 MB with at least one line, and
   choose Open Tail.
2. Set the limit to 150 and open the same file with File > Open. Expect a
   second tab with the whole file (before: the tail's tab again).
3. Set the limit to 1, open the file again and choose Open Tail. Expect the
   tail's tab, and still two tabs (before: one more tail).

## Acceptance criteria

- [x] Whole file and part open side by side, by every way of opening.
- [x] Saving one is noticed by the other as today (T0216's rules).
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/controllers/file.rs` (`open_file_content`,
  `open_large_file_buffer`, `open_part_content`)
- `src/app/controllers/tabs.rs` (`find_by_path`, the new `find_file`)
- `src/app/controllers/session.rs` (`find_same_file`)
- `src/app/mcp/tools.rs` (`tool_open_file`)

## Notes

- Found while reviewing T0216 (PR #475), and seen in the app; `master` has it
  too.
- In 1.0.0 by the user's decision of 2026-12-28.

## The cause

`TabManager::find_by_path` compared the path only, so the tab of a part stood
for its file. `open_part_content` looked for no tab at all.

## The red tests (before the fix)

```
whole_file_opens_next_to_its_part
  assertion `left == right` failed: open, the first time
  left: (["app.log (tail)"], "app.log (tail)")
  right: (["app.log (tail)", "app.log"], "app.log")
a_part_opened_twice_is_one_tab
  assertion `left == right` failed: Lines(3, 6): the tabs
  left: 3   right: 2
```

166 passed and these 2 failed; after the fix 168 pass.

## What was done

- `TabManager::find_file(path, part)`: the tab with T0216's `file_identity`.
  It is the lookup the session restore had for itself (`find_same_file`),
  which now calls it.
- The two ways a whole file opens (read at once, streamed) and MCP's
  `open_file` ask for the whole file; a part asks for the same part. The
  tree, a drop, the command line, Open Recent and a plugin all go through
  `FileController::open_file`, so they needed nothing of their own.
- `find_by_path` stays for a reload or a diff that names a path (MCP, the
  review tab). It gives the whole file's tab first, wherever it is in the tab
  bar, and a part only when the whole file is not open, as before.
- MCP's `open_file` answers `"opened": true` only when the whole file is
  what is shown. Without this, cancelling the size dialog with a part active
  would have been reported as opened. It also means that a user who answers
  that dialog with a part gives `false` (it was `true`), with the reason
  "only a part of the file is open" (added after the review), which a
  cancelled dialog does not have unless a part is what is shown. Executor's
  choice.
- Going to a part's tab does not read the file again, as for a whole file: a
  change on disk is noticed when the window gets the focus. So opening the
  same tail again shows the tab that is open; if it has unsaved edits, lines
  added to the file since are not shown.
- With tabs off nothing changes: an open replaces the one document.

## Not covered by a test

MCP's `open_file` needs the whole application state, which no test builds:
its lines were read, not run.

## Approved (2026-12-29)

The user approved the PR and its merge.

At the merge with T0236 (#497), which landed first, one test was added:
`whole_file_save_asks_after_its_part_was_saved`. The tail's save changes the file under
the tab that holds all of it, and that tab's Save asks before it replaces the edit.
