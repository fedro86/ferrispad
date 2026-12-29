---
id: T0248
title: Redo after an undo and new typing does not damage the text
status: review
created: 2026-12-29
severity: severe
area: editor
release: 1.0.0
depends-on: []
issue: 515
---

## Goal

Undo, type, Redo can leave a damaged text. When what is typed after an Undo goes on
at the place of the current undo step, FLTK joins it to that step and does not clear
the list of the redo steps. Redo then applies a step made for another text, at a
position that no longer fits.

Example, with the text `hello world`: type `a`, Shift+End, Delete, Ctrl+Z, Home, Right,
type `bc`, Redo. The text is then `ald`.

## In scope

- After an Undo, any change of the text clears the redo list, also one that joins the
  current undo step (typing on, Backspace or Delete on, a deletion with an insertion
  at the same place).
- Undo and Redo of several steps, one after another, still give back each text in
  between.
- The fix is in FerrisPad's fork of FLTK, or in FerrisPad if that is simpler.

## Out of scope

- How much text one undo step holds.
- Undo after Replace All or a reload (T0249).

## How to test

### Regression test (red first)

1. The example above, on a buffer.
2. A random test of the buffer: insertions, removals, replacements, undo and redo
   against a simple model that keeps every text; a failure prints its seed.

- Before: the example ends as `ald`, and the random test finds other cases. After: Redo
  does nothing in the example, and the random test finds none.

### By hand

1. The example above in a new document. Expect Redo to change nothing.

## Acceptance criteria

- [ ] The example and the random test pass; Redo never gives a text that was not there
      before.
- [ ] The random actions test (T0235) no longer leaves this case out.
- [ ] The regression test failed before the fix, for the bug's reason.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork's `src/Fl_Text_Buffer.cxx` (`insert_`, `remove_`, `redo`); `Cargo.toml`

## Notes

- Found by the random actions test (T0235, PR #509) and by a random test of the buffer
  in the review of T0234 (PR #487).
- In 1.0.0 by the user's decision of 2026-12-29.
