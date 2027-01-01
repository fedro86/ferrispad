---
id: T0274
title: Accept in a plugin's view acts on the document the view is about
status: done
created: 2027-01-01
severity: moderate
area: plugins
release: 1.0.0
depends-on: [T0270]
issue: 566
---

## Goal

A plugin's split view is about one document: Git Diff's Revert is for the file whose diff
it shows. But Accept tells the plugin the path of the document that is active at that
moment, and the text that the plugin returns replaces the text of that document. Open the
diff of A, go to the tab of B, go back to the diff's tab and press Revert: A is not
reverted. When the diff of B was open before, B is, and its unsaved changes are replaced
(Undo takes them back). Read in the code: the red test has to show it first.

## In scope

- At Accept and Reject the plugin gets the path of the document that the view was opened
  for, and a text it returns goes into that document, wherever it is among the tabs. That
  document comes to the front (T0266) when its text changes.
- When that document was closed in the meantime, nothing is changed and a notice says why.
- After Accept and its question the text that is shown has the keyboard: now nothing typed
  arrives until a click in the editor. The same after Cancel and then Reject.

## Out of scope

- Reviews of an MCP client: they know their file already.
- A view that a plugin opens for no document.

## How to test

### Regression test (red first)

In a UI test with the official Git Diff plugin of the fixtures, or a small plugin: the view
of A, then B active, then the view's tab, then Accept. Before: A keeps its text, and B
changes when the plugin knows it. After: A has the plugin's text, B is unchanged. Then the
same with A closed: nothing changes, and there is a notice.

### By hand

1. Change two files, a.txt and b.txt, of a git repository. Open the Git Diff of b.txt,
   then the one of a.txt.
2. Click the tab of b.txt, then the diff's tab, then Revert.
3. Expect a.txt as in the last commit, and b.txt with your change.

## Acceptance criteria

- [x] Accept never changes a document that the view is not about.
- [x] After Accept and its question, typing goes into the text that is shown.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings.
- [x] CI green on every platform.

## Affected files

- `src/app/plugins/widgets/mod.rs` (a split view's session has its document)
- `src/app/controllers/hook_dispatch.rs`, `src/app/state.rs` (who sets it; `accept_split_view`)
- `src/app/controllers/widget.rs` (`handle_split_view_accept`, `handle_split_view_reject`,
  `process_answer`)
- `src/app/plugins/hook_dispatch.rs`, `src/app/plugins/hooks.rs` (what the hook gets)
- `src/app/domain/document.rs`, `src/app/controllers/tabs.rs`, `src/app/controllers/file.rs`
  (`ViewedDocument`: a document whose file was replaced, with tabs off)
- `src/dispatch.rs` (`handle_split_view`), `src/ui/dialogs/mod.rs` (`run_dialog_with`)
- `tests/active_tab_ui.rs`, `tests/keyboard_focus_ui.rs`, and the calls in
  `tests/plugin_text_in_part_ui.rs` and `tests/split_read_only_pane.rs`
- `docs/pr/scenarios/git-diff-revert-other-tab.sh` and its line in the README

## Notes

- Found by reading `handle_split_view_accept` while looking at T0270 (PR #560).
- The keyboard was seen lost in the review of PR #560, in the real app on Xvfb without a
  window manager. Likely cause: no widget has the focus when the message is handled, and
  `Keyboard::after` (`src/dispatch.rs`) then returns early.

## What was done

**The document.** A split view's session now has the document that the view was opened
for. It is set when the plugin's answer is read, not when the view is shown: a menu item, a
save or a check is about the active document, an open is about the file that the hook was
called for, which may be behind another one by then. The panel's `document()` comes from it.

**One answer with a view and a file to open** (`split_view` and `open_file`): the view is about
that file. Until it is open the view is about no document, and when it does not open (it is
refused, it is missing, the question about unsaved changes is cancelled) it stays so: Accept then
changes nothing and gives the notice. When all plugins are told of an open, one can ask for a
view and another one for a file: that view is about the document they were told of
(`HookResult::view_file`). One place reads the two together, `WidgetController::process_answer`,
which the callers that had the same few lines now share, and the one that opens the file
(`DeferredOpenFile` in `src/dispatch.rs`) tells the view. A check at a save never opens a file:
its view is about the saved document, with an `open_file` in the answer too.

**Accept** gives the plugin the path that this document has now, so also the new one after a
Save As. The project's folder follows that path. The text it returns still goes through
`text_from_plugin` and `change_text`, with a part of a file, Undo and the mark of unsaved changes as before. When the document is
not the active one it becomes so first, because `change_text` moves the editor's cursor;
when the text is the one it has already, nothing changes, the tab in front included.

**What `get_text` gives** to `on_widget_action` for a split view. The disk is never read:

| When | `api:get_text()` |
|------|------------------|
| Accept, a whole file | its text in the editor, with unsaved edits |
| Accept, a part of a file | the part, as the tab has it, like the save hook's text (T0267) |
| Accept, a view that was opened for no document | nil |
| Accept, its document was closed or did not open | the plugin is not called |
| Reject, the x, Close | nil, and no `data.right_content` |

Before, it was the file on disk, read whole each time. A tree view's hook is as it was.

**The document was closed.** The plugin is not called, the view closes, and a notice says
"Not changed: no document for this view" (226 px of the 316 of the narrowest window). The same
notice is for a file that did not open, and for a view that was opened for no document and
whose plugin returns a text: it used to go into the active document.

**With tabs off** an open and New put the new text in the one document, which keeps its id.
The view of the file before would have been about the new one. `replace_active`, which all
of them go through, now counts, and the session remembers the count (`ViewedDocument`).

**Reject** did not tell the plugin anything. Now it does, as the ticket asks: Git Diff has
code for it, which forgets the text at HEAD. Nothing that a plugin returns at Reject is
used: nobody confirmed that change. Only the view that is shown is told. `hooks.rs` says that
a plugin has to look at the action.

**The keyboard.** FLTK leaves it nowhere when the window that has it hides, until the window
manager activates another one. `Keyboard::after` read that as "another program has it".
The two are told apart where the dialog closes, in `run_dialog_with`: a dialog that had the
keyboard until its last event gives it to the window below, and FLTK gives it there to the
widget that had it before. A dialog that had lost it to another program takes nothing. So
`Keyboard` did not change, and every dialog that uses `run_dialog` gets the same: Settings,
the Find dialogs, the messages. `Keyboard::after` is the only place with that early return.

### The regression tests

`the_document_in_front_has_the_active_tab` (`tests/active_tab_ui.rs`), with a small plugin
whose Accept returns the path and the text it reads. Before the fix:

```
Accept: mine.txt is "one\ntwo\n", not "mine.txt\none\ntwo\n"
Accept, the active one: other.txt is "other.txt\none\ntwo\n", not "unsaved\n"
Accept: other.txt is the active document
Accept: no unsaved changes
a hook's view, Accept: hook.txt is "one\ntwo\n", not "hook.txt\none\ntwo\n"
a hook's view, Accept, the active one: other.txt is "other.txt\none\ntwo\n", not "unsaved\n"
Reject: the plugin knows: the notices are ["About: nothing"], not ["About: mine.txt"]
Save As, Accept: new name.txt is "mine.txt\none\ntwo\n", not "new name.txt\nno text"
its document closed, Accept: other.txt is "other.txt\none\ntwo\n", not "unsaved\n"
its document closed, Accept: the notices are [], not ["Not changed: its document is not open"]
```

With the document's id alone, before `ViewedDocument`:

```
tabs off: another file opened, Accept: the document is "next.txt\none\ntwo\n", not "one\ntwo\n"
```

After the reviews of the PR, before their changes:

```
Reject: the plugin knows: the notices are ["About: reject mine.txt, one|two|"], not ["About: reject mine.txt, no text"]
an unsaved edit, Accept: mine.txt is "mine.txt\ndisk\n", not "mine.txt\nedited\n"
with a file, Accept: opened.txt is "one\ntwo\n", not "opened.txt\none\ntwo\n"
with a file, Accept, the active one: other.txt is "other.txt\none\ntwo\n", not "unsaved\n"
with a file: the panes read from the left
with a missing file, Accept: other.txt is "other.txt\none\ntwo\n", not "unsaved\n"
a check's view, Accept: the document is "one\ntwo\n", not "lint.txt\none\ntwo\n"
another plugin's file, Accept: both.txt is "one\ntwo\n", not "both.txt\none\ntwo\n"
a part: the notices are ["About: accept part.txt, one|two|"], not ["About: accept part.txt, two|"]
tabs off: the open was cancelled, Accept: the document is "next.txt\none\ntwo\n", not "unsaved\n"
```

`the_keyboard_follows_what_is_shown` (`tests/keyboard_focus_ui.rs`), with the real button
and its question, in a tab and in a panel. Before the fix:

```
Tab, Accept, active again false, q: "one two", not "oneq two"
Tab, Cancel, active again false: where it was: "false", not "true"
Tab, Cancel, active again false, q: "one two", not "oneq two"
Panel, Accept, active again false, q: "one two", not "oneq two"
Panel, Cancel, active again false: where it was: "false", not "true"
Panel, Cancel, active again false, q: "one two", not "oneq two"
```

The same four cases with the window made active again after the answer, as a window manager
does, are green before and after: there the letters were lost only until that moment. In
the real app on Xvfb, which has no window manager, they were lost until a click.

One more case, green before and after, gives the keyboard to another program while the
question is open: FerrisPad does not take it back.

## Approved (2027-01-01)

The user approved the PR and its merge, with the choices the page marks.
