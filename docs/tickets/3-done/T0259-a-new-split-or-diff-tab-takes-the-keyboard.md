---
id: T0259
title: A split or diff tab that opens takes the keyboard
status: done
created: 2026-12-30
severity: severe
area: ui
release: 1.0.0
depends-on: [T0250]
issue: 543
---

## Goal

When a split view or a diff opens in a tab of its own, the keyboard stays in the
document that the tab hides, until a pane is clicked. Typed letters go into that hidden
document, and Select All with Cut empties it, without anything to see.

## In scope

- A split or diff tab that opens or is chosen has the keyboard in one of its panes.
- Coming back to a document's tab gives the keyboard to its editor, with the cursor
  where it was.
- A split panel shown beside the editor, not in a tab, does not take the keyboard.
- The same for each other view that can hide the editor (the Markdown preview, the
  viewer): checked, and what was found is written here.

## Out of scope

- Which pane the Edit menu acts on (T0250).
- A new look for the pane that has the keyboard.

## How to test

### Regression test (red first)

In a UI test: a document with text, a plugin's split view in a tab, a typed letter.

- Before: the hidden document has the letter. After: it is unchanged, also after Select
  All and Cut; back on its tab, a typed letter goes there.

### By hand

1. Open a file of a git repository, change it, open its Git Diff.
2. Type a letter without a click, then go back to the file's tab. Expect no new letter.

## Acceptance criteria

- [x] No key changes a document that is not visible.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/dispatch.rs` (`Keyboard`, `focus_shown_text`, `handle_edit`), `src/main.rs`,
  `src/ui/split_panel.rs`, `src/ui/main_window.rs` (`editor_slot`, the same check by
  its new name)
- `tests/keyboard_focus_ui.rs`, `docs/pr/scenarios/diff-tab-typing.sh`

## Notes

- Found while working on T0250 (PR #520).
- In 1.0.0 by the user's decision of 2026-12-30.

## What was done

**The cause.** A split tab does not hide the editor, it leaves it no height. For FLTK
the editor is still there, so it kept the keyboard, and nothing gave it to a pane.

**The fix.** One decision, taken after each message of the main loop, not where each
view opens (`Keyboard` in `src/dispatch.rs`):

- While a split tab covers the editor, the editor refuses the keyboard, whoever offers
  it: FLTK when the window becomes active, a dialog that closes, a click on a tree node.
- The text that is shown gets the keyboard in three cases: the user picks a tab; the user
  opens a document with New or a recent file, when the editor is in view after it; it was
  in a text and another view took its place. A pane that has it already keeps it.
- In every other case it stays where it is.

**The Edit menu's six commands** (found in the review). With the keyboard in neither a
pane nor the editor, `handle_edit` took the document. So with a split tab in front,
Ctrl+X in the file tree's empty filter, which the field declines, cut in the hidden
document, and so did Edit > Paste with the keyboard in the terminal. Now a document
behind a split tab is never the text of these commands: they act on a pane, or do
nothing. All six go through this one place. The Edit menu has no Delete.

Format > Line Endings also changes the document's text. It does not go through there: it
is a command on the whole file, as Save and Reload are, and is unchanged.

In a split tab it goes to the right pane, the new text and the only one that can be
editable. Its cursor starts at the first change, where the view is, so the first key
does not scroll to the top.

**What can change what is shown, and who has the keyboard then:**

| What happens | The keyboard |
|---|---|
| A plugin, or a diff review, opens a split tab | the right pane |
| An MCP client opens a diff while the user types in the document | the right pane, read-only: the letters stop, none goes into the document |
| The same while the user types in the terminal | the terminal keeps it |
| The same with another program in front | that program keeps it; back in FerrisPad, a pane has it, picked by FLTK |
| A dialog that is open (tested with Go to Line) | the dialog keeps it, then a pane |
| A click on the split tab, or on a document's tab | a pane, or the editor, from the terminal too |
| The split tab closes | the editor; the terminal if it was there |
| A split panel opens beside the editor | does not move |
| Tab Mode and Panel Mode | a pane; in Panel Mode the pane that had it keeps it |
| Ctrl+Tab, a tab that closes | the editor, as before |
| New, or a recent file, from the start page | the editor, also from the tree's filter, where FLTK puts the keyboard when the last tab closes |
| New, or a recent file, with documents open | the editor, from the terminal and the tree too |
| New, or a recent file, with a split tab in front | does not move: the new document is behind the split tab |
| A recent file that no longer exists | does not move: only a message opens |
| A click on the split tab already in front, from its left pane | stays in the left pane, with its selection |
| Another file that opens from the start page (File > Open, another launch, a session restored) | the editor; a tree or a terminal that has it keeps it |
| The Edit menu or its keys, from the tree or the terminal, a split tab in front | does not move; the command does nothing |

At the launch a split tab can open before the window is active. Then too FLTK picks the
pane: in the screenshots the right one shows no cursor until the tab is chosen. If it is
the left one, which is read-only, letters go nowhere until a click.

**The other views that can hide the editor:** the Markdown preview opens in the browser
and the read-only viewer is a modal window of its own. Neither covers the editor, and
nothing changed there.

### The regression test

`the_keyboard_follows_what_is_shown`, in `tests/keyboard_focus_ui.rs`: real X key events
and the main loop's own code, for the rows above except File > Open, the session, and New or a recent file with documents open (checked in the review). Before the fix
24 checks failed. Among them:

```
split tab, q: the document: "oneq two", not "one two"
split tab, Cut: the document: "", not "one two"
split tab, Paste: the document: "oneq two", not "one two"
read-only split tab, q: the document: "oneq two", not "one two"
MCP diff, q: the document: "qone two\nmore\n", not "one two\nmore\n"
the window is active, q: the document: "qqwqone two...", not "qwqone two..."
```

Two expectations were changed after that run, both about the pane, not the document:

- Paste and Undo: the clipboard now holds "clip", not the text just cut, and Undo is
  expected to bring back the text from before the Cut. FLTK undoes a paste over a cut as
  one step; the first version expected an empty pane.
- "the split tab chosen, w": the letter may be anywhere in the pane. The first version
  expected it at the start, and the cursor is where the user left it.

The case of a diff far down was added with the fix and has no red run.

The review's cases, run on the first version of the fix, failed 19 checks: 17 on the six
commands from the tree's filter and from the terminal, 2 on the start page:

```
in the tree's filter, Cut by key: the document: " two | ", not "one two | one"
in the terminal, Paste by menu: the document: "clip two | ", not "one two | one"
New beside a tree, w: typed: "false", not "true"
```

The second look's cases, run on the version before it, failed 8 checks: the split tab
chosen again from its left pane, New and a recent file each from the left pane, the tree's
filter and the terminal, and a recent file that is gone:

```
left pane, its tab chosen again, q: the right pane: "qa pane\n", not "a pane\n"
split tab, New from the terminal, q: the pane: "qa pane\n", not "a pane\n"
a recent file that is gone: in the terminal: "false", not "true"
```

Each condition of the rule was then taken out in turn, and each time a check failed. Two
that no check needed are gone: "nothing in the window has the keyboard" (FLTK gives it to
the editor by itself when the editor shows again) and "the keyboard is in the main window"
(the main loop waits while a dialog is open).

To run it: `FERRISPAD_GATES_CMD='nix develop -c cargo test --test keyboard_focus_ui' scripts/gates.sh`

## Known limits

- A recent file that exists but does not open, because the user cancels a question about it
  or it cannot be read, still moves the keyboard to the editor when the editor is in view.

## Not checked

- A letter composed by an input method: the private display has none (`XOpenIM() failed`).
  FLTK sends it to the widget that has the keyboard, as any key.
- Windows, macOS and native Wayland by hand.
- File > Open and a session restored at the start, by a test of their own.

## Approved (2026-12-31)

The user approved the PR and its merge, with the choices the page marks.
