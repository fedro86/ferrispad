---
id: T0258
title: An open tab follows its file when it is renamed or moved in FerrisPad
status: review
created: 2026-12-30
severity: severe
area: editor
release: 1.0.0
depends-on: [T0252]
issue: 536
---

## Goal

When a file that is open in a tab is renamed or moved with the file explorer, the tab
keeps the old path. The next Save then writes a file with the old name again: there are
two files, and the renamed one does not have the new edits.

## In scope

- After a rename or a move through the plugin API, a tab open on that file has the new
  path: its title, Save, the status bar, the recent files, the session.
- A folder renamed or moved: the same for each open file below it.
- Unsaved edits, the cursor, Undo and the highlighting stay; a new extension changes
  the language as Save As does.
- A tab that shows a part of the file, and the read-only viewer: followed too, or what
  happens is written here.

## Out of scope

- Renames made outside FerrisPad.
- What a rename does when the new name is taken (T0252).

## How to test

### Regression test (red first)

A document open on a file, with an unsaved edit; the plugin API renames the file; Save.

- Before: the old name exists again with the edit. After: only the new name exists, with
  the edit. The same with the parent folder renamed.

### By hand

1. Open a file from the file explorer, type a letter, rename the file in the explorer.
2. Expect the tab to have the new name, still with unsaved changes. Save: one file, the
   new name.

## Acceptance criteria

- [x] No Save after a rename or a move in FerrisPad brings the old name back.
- [x] The regression test failed before the fix, for the bug's reason.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/services/file_moves.rs` (new), `src/app/plugins/api/filesystem.rs`
  (`rename`), `src/app/plugins/{mod,runtime,hook_dispatch}.rs`,
  `src/app/domain/document.rs`, `src/app/controllers/{tabs,file}.rs`,
  `src/app/state.rs`, `src/main.rs`
- `tests/renamed_file_ui.rs` (new), `.github/workflows/ci.yml`,
  `docs/pr/scenarios/plugin-rename-open-tab.sh` (new)

## Notes

- Found while working on T0252 (PR #517).
- In 1.0.0 by the user's decision of 2026-12-30.

## What was done

**The way from the plugin to the tab.** `rename` adds each rename that the system did to
a list of the Lua runtime. A refused rename adds nothing. The main loop calls
`AppState::follow_moves` after each message, which empties the list. So it works for
every hook, also for one that renames and then stops with an error, and nothing is
borrowed while a plugin runs. Nothing runs when no message comes.

**`file_moves::follow`** answers where a path is after those renames: for the file, and
for each file below a folder.
- Paths are compared resolved, so a tab opened through a link follows too. The new path
  is written as the tab's was: through the same link, with the same separator.
- Several renames are followed in their order.
- A change of upper and lower case only is followed on systems where case does not
  count too.

**What follows:** the tabs (path, tab name, window title, menus of the file type), the
recent files in their order, and a diff review that waits for an answer. The status bar
and the session read the tab's path. The session is marked as changed, so the next
automatic save writes it.

**What stays:** the text, the unsaved edits, the cursor, Undo, and what is known of the
file on disk: a Save after a rename asks nothing (T0236).

**The language** is set again only when the extension changes, by the same action as
Save As. The colours are not computed again otherwise.

**One helper gives a document its path**, `Document::set_path`: Save As, the opens with
tabs off, a new tab and the rename use it.

**A rename in the save hook of a plugin:** the Save writes to the new name.

**A tab that shows a part of the file** follows: `app.log (tail)` becomes
`old.log (tail)`, and a Save writes into the renamed file. Before, that Save was refused
with an error, because the old file was gone.

**The read-only viewer** is not a tab but a dialog that holds the main window: no rename
can be done from FerrisPad while it is open, so there is nothing to follow.

**The preview in the browser** is as after Save As: the page of the old name is not
updated any more, "Preview in Browser" opens one for the new name.

## Checks

The regression test, `tests/renamed_file_ui.rs`, on the code before the fix. Nine of its
ten checks failed; the tenth is the refused rename, which was right already:

```
a file:
  left: [("a.txt", "xone\n"), ("b.txt", "one\n")]
 right: [("b.txt", "xone\n")]
the folder above: a popup
  left: Some("Error")
 right: None
a move to another folder:
  left: [("a.txt", "xone\n"), ("lib/a.txt", "one\n")]
 right: [("lib/a.txt", "xone\n")]
failed: ["a file", "the folder above", "a move to another folder", "a part",
 "a path through a link", "the language", "a rename and an error",
 "a rename in the save hook", "the lists"]
```

- With the fix the ten checks pass, and the four `file_moves` tests: a file and a
  folder, several renames in order, a change of case, links. CI runs those on Linux,
  Windows and macOS. A popup during a Save fails the test, so it also shows that a Save
  after a rename asks nothing.
- `scripts/gates.sh` green on `2aac538e`, zero warnings.
- `docs/pr/scenarios/plugin-rename-open-tab.sh`, light and dark, before and after. The
  files after the Save: before, `notes.txt` with the edit and `plan.txt` without; after,
  only `plan.txt`, with the edit.
- Draft PR #539.

## Not checked

- The tab in the app on Windows and macOS: CI runs only the tests of the paths there.
- The published File Explorer plugin itself: the tests and the shots use a small plugin
  that calls `rename` in the same way.
