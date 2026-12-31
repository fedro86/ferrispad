---
id: T0259
title: A split or diff tab that opens takes the keyboard
status: review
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
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/dispatch.rs` (`Keyboard`, `focus_shown_text`), `src/main.rs`,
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
- The text that is shown gets the keyboard in three cases: the user picks a tab; nothing
  in the window has it; it was in a text and another view took its place.
- In every other case it stays where it is.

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
| The start page, then a new tab | nobody, then the editor |
| A session restored at the start | the same step from the start page to the editor |

At the launch a split tab can open before the window is active. Then too FLTK picks the
pane: in the screenshots the right one shows no cursor until the tab is chosen. If it is
the left one, which is read-only, letters go nowhere until a click.

**The other views that can hide the editor:** the Markdown preview opens in the browser
and the read-only viewer is a modal window of its own. Neither covers the editor, and
nothing changed there.

### The regression test

`the_keyboard_follows_what_is_shown`, in `tests/keyboard_focus_ui.rs`: real X key events
and the main loop's own code, for the rows above except the session's. Before the fix
24 checks failed. Among them:

```
split tab, q: the document: "oneq two", not "one two"
split tab, Cut: the document: "", not "one two"
split tab, Paste: the document: "oneq two", not "one two"
read-only split tab, q: the document: "oneq two", not "one two"
MCP diff, q: the document: "qone two\nmore\n", not "one two\nmore\n"
the window is active, q: the document: "qqwqone two...", not "qwqone two..."
```

To run it: `FERRISPAD_GATES_CMD='nix develop -c cargo test --test keyboard_focus_ui' scripts/gates.sh`

## Not checked

- A letter composed by an input method: the private display has none (`XOpenIM() failed`).
  FLTK sends it to the widget that has the keyboard, as any key.
- Windows, macOS and native Wayland by hand.
- A session restored at the start, by a test of its own.
