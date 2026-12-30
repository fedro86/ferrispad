---
id: T0250
title: The Edit menu acts on the split view's pane that has the focus
status: done
created: 2026-12-29
severity: severe
area: ui
release: 1.0.0
depends-on: []
issue: 519
---

## Goal

With the keyboard in the editable pane of a split view, Undo, Redo, Cut, Copy, Paste and
Select All from the Edit menu act on the document hidden behind the split view. Select
All and then Cut empties that document, with nothing to see on screen.

## In scope

- The six commands go to the text that has the focus: a pane of the split view, or the
  editor. One rule for all six.
- In a read-only pane Copy and Select All work, and the four that change text do nothing,
  there and in the hidden document.
- The same commands by their shortcuts, wherever the shortcut reaches the menu.

## Out of scope

- Find, Replace and Go to Line in a pane.
- Graying out menu items.

## How to test

### Regression test (red first)

A UI test: a document, an editable split view on top with the focus in its pane, the six
commands sent as the menu sends them.

- Before: the hidden document changes. After: only the pane does.

### By hand

1. Open a file, open a split view with an editable pane (a plugin), click in it.
2. Edit > Select All, Edit > Cut, then close the split view with Reject. Expect the
   document as it was.

## Acceptance criteria

- [x] Six commands times editable pane, read-only pane and editor.
- [x] The hidden document's text, undo list and modified mark never change.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/dispatch.rs` (`handle_edit`, `handle_find`), `src/main.rs`,
  `src/ui/split_panel.rs` (`focused_text`)
- `tests/edit_menu_ui.rs`, `tests/support/x11.rs`, `tests/random_actions.rs` (the call)
- `docs/pr/scenarios/edit-menu-in-a-pane.sh`, its fixture plugin
  `plugins/edit-pane-demo` and its line in the README

## Notes

- Confirmed in the app in the review of T0242 (PR #505). T0238 (PR #492) made the
  read-only pane refuse typed text; the menu goes another way.
- In 1.0.0 by the user's decision of 2026-12-29.

## What was done

**The cause.** `handle_edit` always took the document's editor. A key press goes
to the pane that has the focus; the menu's message carries no place.

**The fix.** One question, asked once: which text has the focus?

- `SplitPanel::focused_text` answers for the two panes: the pane's text, and the
  widget that edits it, or none in a read-only pane.
- `handle_edit` takes that, or the document and its editor, then does the
  command on it. One `match` for all six: Undo, Redo, Cut and Paste need the
  widget, so in a read-only pane they do nothing. Select All needs only the text.
  Copy uses the widget, or puts the selection on the clipboard without one.
- Find, Replace and Go to Line, which were in the same function, are now
  `handle_find`, unchanged. The main loop skipped all nine with no document
  open; it still skips these three, and the six now work in a pane then.

The selection that the menu's Undo and Redo leave can end in the wrong place, a
separate defect with a ticket of its own. It has one place to change: the two
lines for Undo and Redo serve the editor and the pane.

**The shortcuts.** The left pane has no Undo, Redo, Cut or Paste key of its own,
so Ctrl+Z, Ctrl+Shift+Z, Ctrl+X and Ctrl+V reached the menu and changed the
document. They now do nothing there. An Undo bound to another key (a known limit
of T0238) comes the same way, so it now acts on the pane; not tested on its own.

**The focus when the message is handled.** The menu has closed by then. FLTK's
menu bar does not take the focus, and FLTK leaves the focus alone while a menu
is open (`fl_fix_focus` returns at once during a grab). The test opens the real
menu with a click and picks the item with the keyboard, on X11. On macOS the menu
is the system's: not checked there.

**The focus anywhere else** (the terminal, the file tree, a button): the six
commands act on the document's editor, as before.

### The regression test

`edit_menu_commands`, in `tests/edit_menu_ui.rs`: one test function, as FLTK stays on
one thread, that also runs T0242's check. It picks each command in the Edit menu
with the focus in the editor, the left pane, a read-only right pane and an
editable one: 24 cases. Each compares the text, the selection and the clipboard;
in a pane also the document's text, selection, undo list and modified mark. Then
Copy with nothing selected in a read-only pane, which leaves the clipboard as it
was, the four shortcuts in the left pane, the editor with the view still open, and a
pane with no document open.

Before the fix, 53 failures, none with the focus in the editor. Among them:

```
left pane, Copy: the clipboard: "two", not "one"
read-only pane, Cut: the document: "(\"one \", \"\")", not "(\"one two\", \"two\")"
editable pane, Undo: the text with the focus: "(\"one two\", \"one\")", not "(\"one\", \"\")"
editable pane, Cut: the document modified: "true", not "false"
editable pane, Select All: the document: "(\"one two\", \"one two\")", not "(\"one two\", \"two\")"
left pane, Ctrl+Z: the document: ("one", "")
```

CI failed at first. Its screen is 1280x1024, where the window is not in the
corner, and the tests' click carried a wrong place on the screen, so the open menu
closed. `tests/support/x11.rs` now sends the right one; the same failure was
reproduced here on a screen of that size, and is gone.

To run it: `FERRISPAD_GATES_CMD='nix develop -c cargo test --test edit_menu_ui' scripts/gates.sh`

After the merge with T0235, its random actions ran on this change: 150 sequences,
7500 actions, no rule broken.

## Not checked

- Windows, macOS and native Wayland by hand.

## Approved (2026-12-30)

The user approved the PR and its merge.
