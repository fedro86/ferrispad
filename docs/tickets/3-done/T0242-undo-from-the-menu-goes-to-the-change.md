---
id: T0242
title: Undo and Redo from the Edit menu go to the change
status: done
created: 2026-12-28
severity: minor
area: ui
release: 1.0.0
depends-on: [T0229]
issue: 504
---

## Goal

Ctrl+Z takes the cursor to the text it changes and brings it into view. Undo
and Redo from the Edit menu change the text and leave the cursor and the view
where they were, so the user may not see what was undone.

## In scope

- Edit > Undo and Edit > Redo do what Ctrl+Z and Ctrl+Shift+Z do: the cursor
  goes to the change, on the side T0229 gives it, and the view follows.
- They act where the keys would: the editor, not a pane or a field that does
  not have the focus.

## Out of scope

- What one undo step holds.

## How to test

### Regression test (red first)

A UI test: type at the end of a long text, move to its start, send the menu's
message.

- Before: the cursor stays at the start. After: it is at the change, in view.

### By hand

1. In a long file type a word at the end, press Ctrl+Home, choose Edit > Undo.
   Expect the end of the file in view, the word gone.

## Acceptance criteria

- [x] Menu and keys leave the same text, cursor and view, for undo and redo.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/dispatch.rs` (`EditUndo`, `EditRedo`, and the regression test)
- `docs/pr/scenarios/undo-from-the-menu.sh` and its line in the README

## Notes

- Known limit of T0229 (PR #484). Cut, Copy and Paste of the menu already go
  through the editor.
- In 1.0.0 by the user's decision of 2026-12-28.

## What was done

**The cause.** The menu's two messages called `undo` and `redo` of the text
buffer. The buffer changes the text and knows nothing of a cursor. The keys
call the editor's own undo and redo, which also place the cursor and scroll
to it.

**The fix.** `EditUndo` and `EditRedo` call `state.editor.undo()` and
`state.editor.redo()`, the functions behind Ctrl+Z and Ctrl+Shift+Z, as Cut,
Copy and Paste in the same `match` already do. Two lines.

**What comes with it**, because the keys do it too: a selection is dropped
before the undo, and with nothing left to undo the view goes to the cursor.

**The neighbouring code.** Select All also works on the buffer, but Ctrl+A in
the editor does not move the cursor or the view either, so there is nothing to
cure. No other command of the menu undoes.

**The focus.** The menu acts on the document's editor, as Cut, Copy and Paste
of the menu do, also when an editable pane of the split view has the focus.
That was so before; the keys act on the pane.

### The regression test

`menu_undo_and_redo_go_to_the_change`, in `src/dispatch.rs` (since T0235 in
`tests/edit_menu_ui.rs`, which includes that file). It types a letter with a real key at the end of a 400-line
text, and at the end of the Latin word of an Arabic line (one position, two
places on screen: T0229). From the start of the text it undoes, redoes, and
redoes with nothing left. The text, the cursor's position and place and the
first line shown must be the same from the menu and from the keys.

Before the fix:

```
assertion `left == right` failed: undo: the cursor is at the change
  left: 0
 right: 3491
```

To run it: `FERRISPAD_GATES_CMD='nix develop -c cargo test --test edit_menu_ui' scripts/gates.sh`

## Approved (2026-12-29)

The user approved the PR and its merge.
