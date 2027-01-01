---
id: T0266
title: With a split or diff tab in front, commands act on what is shown
status: done
created: 2026-12-31
severity: severe
area: ui
release: 1.0.0
depends-on: [T0259]
issue: 555
---

## Goal

When a split view or a diff covers the editor, commands go on acting on the document
behind it, which nobody sees. Replace All changes that hidden text, Close Tab closes the
hidden document and leaves the diff, and Ctrl+Tab, New and Open change the document
behind the diff, which stays in front.

## In scope

- New, Open, a recent file, Next Tab and Previous Tab bring the document they choose to
  the front.
- Close Tab closes the tab that is in front: the split or diff tab, as its own close
  button does.
- Find, Replace and Go to Line never change or move a document that is not visible:
  they act on a pane where that is simple, or they are not available with such a tab in
  front. The choice is written here.
- Every other command of the menus and shortcuts: a table here of what it does with such
  a tab in front. Save and Reload, which are for the whole file, may stay as they are.

## Out of scope

- Search inside the panes as a new function, if it needs more than a small change.
- The six commands of the Edit menu and the keyboard (T0259).

## How to test

### Regression test (red first)

In a UI test: a document "one two one", a plugin's split view in a tab over it.

- Before: Replace All changes the hidden document; Close Tab closes it and the split tab
  stays; New opens a document behind the split tab. After: the document is unchanged; the
  split tab closes; the new document is in front.

### By hand

1. Open a file of a git repository, change it, open its Git Diff.
2. Press Ctrl+T: expect the new, empty document in front (before: the diff stays).
3. Go back to the diff and press Ctrl+W: expect the diff to close and the file to stay.

## Acceptance criteria

- [x] No command changes, closes or moves a document that is not visible.
- [x] A document that a command opens or chooses is in front after it.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/dispatch.rs` (`show_chosen_document`, `handle_tab`, `handle_find`), `src/main.rs`,
  `src/app/state.rs`, `src/app/controllers/tabs.rs` (`bring_to_front`),
  `src/app/controllers/file.rs`, `src/app/controllers/hook_dispatch.rs`
- `tests/keyboard_focus_ui.rs`, `tests/active_tab_ui.rs`, `docs/pr/scenarios/diff-tab-commands.sh`,
  `docs/pr/scenarios/diff-tab-find.sh`, `docs/pr/scenarios/diff-tab-go-to-line-min.sh`

## Notes

- Found while working on T0259 (PR #544).
- In 1.0.0 by the user's decision of 2026-12-31.

## What was done

Two rules, each in one place:

- **A document that a command opens or chooses comes to the front.** What opens or
  chooses one says so (`TabManager::bring_to_front`). After each message the main loop
  puts the split tab behind it (`show_chosen_document`), as a click on a document's tab
  did already. The split tab stays in the tab bar. A dialog that is cancelled opens
  nothing, and the split tab stays in front.
- **Find, Replace, Go To Line and Line Endings need the document in front.** With a split
  tab over it they do nothing, and a notice says so: "Find: not with a split view in
  front". It is one line that does not wrap, so it is short enough for the narrowest window.
  To search in a pane would be a new function: the dialogs work on the document's buffer and
  editor, and a read-only pane has neither Replace nor a cursor.

Close Tab, with a split tab in front, does what that tab's own close button does. A client
that waits for the review gets the same "reject".

With tabs off there is no tab bar to lead back to the split view. There it becomes a panel
beside the document, as with its Panel Mode button.

**A dialog that is already open.** Find, Replace and Go To Line hold the main loop while
they are open. A split tab that is asked for meanwhile opens when the dialog closes, so it
is never in front of a document that a dialog works on. The test checks this with Replace All.

**Every command, with a split or diff tab in front:**

| Command | What it does |
|---|---|
| File > New, Open, Open Recent; the tab bar's + | the document comes to the front (before: behind the split tab) |
| File > Next Tab, Previous Tab | the document it chooses comes to the front, also when there is only one. It counts from the document behind the split tab, as before |
| File > Close Tab | closes the split tab (before: the hidden document) |
| File > Sessions, another session | its document comes to the front; the split tab stays in the bar |
| File > Save, Save As, Save with Encoding | unchanged: the whole file |
| File > Reload, Reload All, Reopen with Encoding | unchanged: the whole file, read again |
| File > Clear Recent, New Session Window, Settings | unchanged: not about a document |
| File > Quit, the window's close button | unchanged: asks about unsaved changes |
| Edit > Undo, Redo, Cut, Copy, Paste, Select All | unchanged: the pane with the keyboard, or nothing (T0259) |
| Edit > Find, Replace, Go To Line | not available, with a notice (before: the hidden document) |
| Edit > Key Shortcuts | unchanged |
| View > Line Numbers, Word Wrap, Current Line, Dark Mode, Highlighting, Diagnostics Panel | unchanged: settings of the view, no text or cursor changes |
| View > Zoom, Format > Font and Size | unchanged: the editor and the panes together |
| View > Preview in Browser | unchanged: reads the document, changes nothing |
| Format > Line Endings | not available, with a notice (before: it changed the hidden text) |
| Format > Reading Order, Ctrl + a Shift key | the document whose text the split view shows, wherever the keyboard is (before: from a tree or a terminal, the active document, which can be another one) |
| Plugins > Run All Checks | unchanged: reads the document, shows its marks and diagnostics |
| Plugins > a plugin's item, a click in its tree | runs as before. When it opens a file, goes to a line or changes the document's text, the document comes to the front. A line gets the keyboard too, as without a split tab |
| Plugins > Enable, Reload All, Manager, Settings; Help | unchanged: not about a document |
| A click on a diagnostic | goes to the line, and the document comes to the front with the keyboard |
| A click on a document's tab | the document comes to the front, as before |
| The close button of a document's tab, Close Group in its menu | unchanged: closes the tab that was clicked, the split tab stays in front |
| Moving a tab, the tab groups | unchanged: only the tab bar |
| A file from another launch | comes to the front, and its `--line` moves the cursor there. When the file does not open, `--line` moves nothing behind the split tab |
| What an MCP client opens, or a line it goes to | unchanged: behind the split tab. It is not the user's command, and would hide a review from the user. The same for the line that a plugin goes to when such a file opens. One exception: see *Known limits* |

Save, Reload and Line Endings were one group in T0259. Line Endings left it: it changes
the text, and the criterion here says that no command does so to a hidden document. Save
and Reload stay, as this ticket allows.

### The regression test

In `the_keyboard_follows_what_is_shown` (`tests/keyboard_focus_ui.rs`), the function
`commands_and_split_tab`, with real key events and the main loop's own code. On the code
before the fix 40 checks failed, among them:

```
split tab, Replace All: the document: "1 two 1\nend", not "one two one\nend"
split tab, Line Endings: the document: "1 two 1\r\nend", not "one two one\nend"
Close Tab: the document stays: "false", not "true"
Close Tab: the reply: "", not "reject\n"
New: the document in front: "false", not "true"
New, q: the pane: "qa pane\n", not "a pane\n"
Next Tab: the document in front: "false", not "true"
a recent file: the document in front: "false", not "true"
```

The cases of a diagnostic, the reading order, another session, tabs off and a file that an
MCP client opens were added after that run. For each, its part of the fix was taken out,
and its check failed.

T0259's test had expected New and a recent file to stay behind the split tab. Those checks
now expect the document in front, with the keyboard.

T0269's test (`tests/active_tab_ui.rs`) had a document opened behind a review, and Close Tab
closing the document there. It now expects the document in front and the review closed, and
runs the main loop's step that decides it.

To run it: `FERRISPAD_GATES_CMD='nix develop -c cargo test --test keyboard_focus_ui' scripts/gates.sh`

### After the review of #558

- **The notice was cut off in the narrowest window.** Its four texts were 334 to 381 px
  wide, and the menu bar lets the window be 316. They are shorter now, and the test
  measures all four against that width.
- **A plugin that goes to a line when a document opens** could bring an MCP client's file in
  front of the review, when the hook runs in a later message (a large file, a tree that is
  refreshed). Those two messages no longer bring anything to the front: a user's own open did
  so already.
- **`--line`** moved the cursor of the document behind the split tab when its file did not
  open.
- **A line that a plugin or a diagnostic goes to** left the keyboard in the tree when a split
  tab was in front.
- **Two lines went away** instead of getting a test: nothing changed without them. Every
  command that chooses a document rebuilds the tab bar itself, and FLTK scrolls to the cursor
  when it draws the editor again. The test checks a line far down.
- **New checks** for a plugin's text that is refused (the split tab stays in front) and for
  the check mark of Line Endings, which goes back. Each failed with its line taken out.

On the code before these changes the new checks failed, among them:

```
split tab, Find: the notice, 334 px of 316, fits: "false", not "true"
split tab, Line Endings: the notice, 381 px of 316, fits: "false", not "true"
a plugin's line at an open, refresh false: the split tab in front: "false", not "true"
a plugin's line at an open, refresh true: the split tab in front: "false", not "true"
--line behind a split tab: the cursor: "12", not "0"
from the tree, a plugin's line, split tab true: in the editor: "false", not "true"
```

## Known limits

- A plugin that answers the opening of a file by opening another one (`open_file`) brings
  that one to the front, also when an MCP client opened the first.

## Not checked

- File > Open by a test: its file dialog is the system's. It goes through the same action
  as a recent file.
- Windows, macOS and native Wayland by hand.

## Approved (2027-01-01)

The user approved the PR and its merge, with the choices the page marks.
