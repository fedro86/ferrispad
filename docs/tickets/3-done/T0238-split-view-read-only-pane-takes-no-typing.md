---
id: T0238
title: The split view's read-only pane takes no typed text
status: done
created: 2026-12-28
severity: moderate
area: ui
release: 1.0.0
depends-on: []
issue: 490
---

## Goal

In the split view a plugin or an agent can show a right pane that is meant to
be read only. It is not: letters typed there appear in it. The reader can
change by mistake a proposal they are only looking at, and it is not known
yet whether the changed text is what an accepted proposal writes.

## In scope

- In a read-only pane no key changes the text: letters, Enter, Tab,
  Backspace, Delete, cut, undo and redo, an input method.
- Moving, selecting, copying, scrolling and Find still work there.
- What the pane hands on when the user accepts is checked and recorded: for a
  read-only pane, the text that was proposed.
- An editable pane stays as it is.

## Out of scope

- The left pane, which is a plain display.
- A new look for read-only panes.

## How to test

### Regression test (red first)

A UI test opens the split view with a read-only right pane, focuses it and
types: the text must be what was proposed.

- Before: the typed letter is in the text. After: it is not.
- The same for each key in the list above, and for the text handed on by
  accepting.

### By hand

1. Install the diff-demo plugin and open its review.
2. Click in the right pane and type. Expect no change.

## Acceptance criteria

- [x] No key changes a read-only pane.
- [x] Accepting a read-only proposal writes exactly what was proposed.
- [x] An editable pane works as before.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings (1327 tests, 0 failed); CI green on every
      platform: see the checks of PR #492.

## Affected files

- `src/ui/split_panel.rs`, `src/app/plugins/widgets/split_view.rs`
- `tests/split_read_only_pane.rs`, `tests/support/x11.rs`
- `docs/pr/scenarios/split-read-only.sh` and its line in the README

## Notes

- Found while reviewing T0231 (PR #479); `master` has it too. `fltk` runs the
  widget's own handler before the closure set with `handle()`.
- In 1.0.0 by the user's decision of 2026-12-28.

## What was done

**Two causes.**

1. *The order of the handlers.* The right pane is a `TextEditor`. `fltk-rs`
   runs FLTK's own handler first and the closure after it, so the closure that
   refused `KeyDown` and `Paste` came after the edit. It also said "taken" for
   every key, so Ctrl+F and the menu's other shortcuts did nothing there.
2. *The default.* `read_only` is documented as true when a plugin leaves it
   out, but `mlua` reads a missing field as `false` for a `bool`, so
   `unwrap_or(true)` never applied. The diff-demo and Git Diff plugins leave
   it out: their right pane was an editable one.

**The fix.**

- `set_right_editable` also sets `super_handle_first`: in a read-only pane our
  handler goes first and FLTK's gets only what it lets through. An editable
  pane keeps the order it had.
- `key_edits_text` names what is refused: text (`Fl::compose`, the question
  FLTK's editor itself asks, so an input method and dead keys too), Enter,
  Tab, Backspace, Delete, Insert, and Ctrl or Cmd with X, V, Z, Y, `/`, `?`;
  with Shift too, only Z and `?`, as FLTK binds them.
  A refused key ends there: Ctrl+Z does not undo in the document behind.
- Everything else goes on: moving, selecting, Ctrl+C, Ctrl+A, and the
  menu's shortcuts. Ctrl+F opens Find, which searches the document, as from
  anywhere else in the window.
- A paste is refused however it comes: the middle button and a drop too.
- FLTK's right-click menu has Cut and Paste, and removes the selection
  itself. The text is put back. The menu looks as before.
- `SplitPane::from_lua_table` reads `read_only` as an `Option`.

**What accepting hands on.**

- A plugin's view: `right_content` is the pane's text, now the proposed one.
  Git Diff does not use it: it writes back its own copy of HEAD.
- A review opened over MCP (`show_diff_view`): both panes ask for read only,
  and only "Close" is offered. Accepting it sends the word "accept" or reloads
  the file, never the pane's text. So a letter typed there was on screen only.

**The red tests**, before the fix. `tests/split_read_only_pane.rs`, real X
events, 39 failures, among them:

```
a letter, selected: false: changed, first at Some(("propoqsed line 1", "proposed line 1"))
Enter, selected: false: changed, first at Some(("propo", "proposed line 1"))
Tab, selected: false: changed, first at Some(("propo\tsed line 1", "proposed line 1"))
Backspace, selected: false: changed, first at Some(("propsed line 1", "proposed line 1"))
Delete, selected: false: changed, first at Some(("propoed line 1", "proposed line 1"))
Ctrl+X, selected: true: changed, first at Some(("proline 1", "proposed line 1"))
Ctrl+V, selected: false: changed, first at Some(("propoPASTEDsed line 1", "proposed line 1"))
Ctrl+Z, selected: false: changed, first at Some(("roposed line 1", "proposed line 1"))
Ctrl+Shift+Z, selected: false: changed, first at Some(("xproposed line 1", "proposed line 1"))
menu Cut: changed, first at Some(("proposed line ", "proposed line 2"))
```

`a_pane_is_read_only_unless_it_says_otherwise`:

```
assertion `left == right` failed: { content = "x" }
  left: false
 right: true
```

The first test shows the pane from Rust, with `read_only` set, so it was green
while the real app still took the letters: the screenshots found cause 2.

The same test then checks the arrows, Shift+Right, Ctrl+C, Ctrl+A, the wheel
(the same step over either pane), Ctrl+F, the accepted text, an editable pane
(typing, Enter, paste, accept), and a read-only one after it.

## Review of ae6fa9bd

- **Ctrl+Shift+Y, V and X were refused too**, though FLTK binds Shift with Z
  alone: a plugin's menu shortcut on them did nothing in the pane. Red, with a
  menu item on Ctrl+Shift+Y:

  ```
  panicked at tests/split_read_only_pane.rs:323:5: Ctrl+Shift+Y
  ```
- The right button is read with `app::event_button()`, as in `tree_panel.rs`:
  the enum has no value for a button FLTK does not know.
- The test also checks Ctrl+Insert, Ctrl+Tab, and the wheel over an editable
  pane after a read-only one: without its handler order back it scrolls 3
  lines, not 6. It now waits for the events instead of a fixed time: 0.7 s,
  was 12.9 s.
- No guide lists the split view's fields, so the CHANGELOG line is where a
  plugin author reads about the default.

## Known limits

- Undo bound to another key (Ctrl+U, say) and pressed in the pane undoes in
  the document behind: only FLTK's own editing keys stop in the pane.
- `line_numbers` has the same wrong default as `read_only` had: documented
  true, false when left out. Left alone, as it changes a look.

## Not checked

- A real input method: the X server of the tests has none. Its text goes
  through `Fl::compose`, as a typed letter does.
- A drop, and two keyboard layouts that disagree.
- Windows, macOS and Wayland by hand.

## Approved (2026-12-28)

The user approved the PR and its merge.
