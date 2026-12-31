---
id: T0256
title: Undo and Redo from the Edit menu leave a right selection
status: done
created: 2026-12-29
severity: moderate
area: editor
release: 1.0.0
depends-on: [T0242, T0248]
issue: 533
---

## Goal

Undo or Redo from the Edit menu while text is selected leaves a selection that does not
fit the changed text: other letters are selected than before, and the next letter typed
replaces them.

## In scope

- After Undo and Redo from the Edit menu the selection is what Ctrl+Z and Ctrl+Shift+Z
  leave in the same case.
- The six Edit commands and their shortcuts use the same code where they can.

## Out of scope

- Selecting the text that Undo brought back.

## How to test

### Regression test (red first)

A UI test: type, select a word, Undo as the menu does; then the same with the key.

- Before: the two selections differ. After: they are the same.

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test edit_menu_ui' scripts/gates.sh
```

### By hand

1. File > New, type `one three`, press Home, then Ctrl+Right, and type `two `.
2. Shift+End, to select `three`, then Edit > Undo.
3. Expect `one three` with nothing selected, as with Ctrl+Z.
4. Type `q`. Expect `one qthree`. Before T0242: `one q`.

(The first recipe, `one two three` typed at once, does not show the defect: Undo takes
the whole text away.)

## Acceptance criteria

- [x] Undo and Redo, a selection before, after and across the change.
- [x] The random actions test (T0235) no longer leaves this case out.
- [x] The regression test failed before the fix, for the bug's reason (the fix is T0242's:
      see *What was done*).
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `tests/edit_menu_ui.rs`, `tests/random_actions.rs`
- `docs/pr/scenarios/undo-with-text-selected.sh` and its line in the README
- `src/dispatch.rs` needed no change

## Notes

- Found by the random actions test (T0235, PR #509).
- In 1.0.0 by the user's decision of 2026-12-29.

## What was done

**The defect was already gone.** T0242 (PR #505) cured it on 2026-12-29. Before, the
menu called the undo of the text buffer, which keeps the selection and moves its ends.
Since then the menu calls the editor's own undo, the function behind Ctrl+Z, which drops
the selection first. The random actions test (T0235) kept its exception for this case
when it was merged with T0242.

So the app does not change. T0250's test already caught a part of the defect: Undo with
the selection before the change, and Redo with the selection after it, from the menu.
This ticket adds the other positions, the same cases with the key, and the letter typed
next, and takes the exception of the random actions test away.

**The regression test**, `menu_undo_and_redo_drop_the_selection` in
`tests/edit_menu_ui.rs`: Undo and Redo, with the selection before, after and across the
change, picked in the real menu and with the key. Each of the 12 cases compares the text
and the selection, then types a letter, which must replace nothing. The 12 cases drive
the editor only, not the panes of the split view: for the editable pane T0250's test has
the two cases named above.

To see it fail, the two lines of T0242 in `handle_edit` were put back, by hand, to the
buffer's undo and redo. T0242's own check was left out of that run, because it fails
first. All six menu cases fail, no key case does. Among them:

```
Undo, 8..13 selected, menu: true: ("one three", Some((4, 9)))
Undo, 8..13 selected, menu: true, then q: "one q"
Undo, 2..10 selected, menu: true, then q: "onqree"
Redo, 2..6 selected, menu: true: ("one two three", Some((2, 10)))
```

**The random actions test** no longer drops the selection before the menu's Undo and
Redo, and has a new rule: they leave nothing selected. With the buffer's undo and redo
put back, and the view moved to the cursor so that T0242's rule holds, it fails:

```
EDIT, seed 8: after action 2: MenuUndo leaves (0, 2) selected
  1. Key("Shift+Left")
  2. MenuUndo
```

Its long variant, 150 sequences and 7500 actions each time, no failure: from seed 1
without the exception, before the new rule was added; from seed 5001 with the rule, on
the merge with T0249 (PR #528) and the others of master.

**The same code for the six commands.** Undo, Redo, Cut, Copy and Paste of the menu call
the editor's functions, which the keys call too. Select All selects the same text as
Ctrl+A, in one line that also serves the read-only pane. One difference stays: FLTK's
Ctrl+A also copies the whole text for a paste with the middle button. The menu does not,
and that was left so: it would hold a second copy of a large file in memory.

`scripts/gates.sh` on that merge: 1578 tests passed, 0 failed, zero warnings. Draft PR
#537.

`undo-with-text-selected.sh`, light and dark, against the commit before #505: there
`three` stays selected and the `q` replaces it; here neither happens.

## Not checked

- Windows, macOS and native Wayland by hand.

## Approved (2026-12-31)

The user approved the PR and its merge.
