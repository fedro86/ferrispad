---
id: T0248
title: Redo after an undo and new typing does not damage the text
status: done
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

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test fltk_main_thread -- undo_and_redo redo_after_undo typing_after' scripts/gates.sh
```

### By hand

1. The example above in a new document. Expect Redo to change nothing.

## Acceptance criteria

- [x] The example and the random test pass; Redo never gives a text that was not there
      before.
- [x] The random actions test (T0235) no longer leaves this case out.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork's `src/Fl_Text_Buffer.cxx` (`insert_`, `remove_`, `undo`, `redo`)
- `Cargo.toml`, `Cargo.lock`, the notices and the build guide: the new pin
- `tests/support/undo_redo.rs`, `tests/fltk_main_thread.rs`
- `tests/random_actions.rs`: its exception for this case is removed
- `docs/pr/scenarios/redo-after-undo.sh`

## Notes

- Found by the random actions test (T0235, PR #509) and by a random test of the buffer
  in the review of T0234 (PR #487).
- In 1.0.0 by the user's decision of 2026-12-29.

## What was done

**The cause.** `insert_()` and `remove_()` clear the redo list only where they
begin a new undo step. After an Undo the current step is an older one. A change at
its place joined it, and the redo list stayed.

**The fix.** `undo()` and `redo()` close the step that is current after them, and no
change joins a closed step. So the next change always begins a step of its own, and
that already cleared the redo list. While Undo and Redo themselves change the text the
list is locked, as before.

**Why not only clear the list.** Typing after an Undo would still join the older step,
and the next Undo would skip the text from before that typing. After a Redo it is the
same. The one visible effect besides the fix: after an Undo or a Redo, new typing is
undone alone, not with what was typed before it.

**The fork**: tag `1.5.24-ferrispad.36` (`961146c1`) is the change on `.19`;
`1.5.24-ferrispad.42` (`2eda577d`), the one pinned, joins it with `.35` of master.
`.38` to `.40` are earlier joins and are not used.
`Fl_Text_Buffer.cxx`, +22 / -6 lines with the notice.

**`can_undo()`, `can_redo()`** are right after every random edit. FerrisPad does not
call them: Undo and Redo in the Edit menu are always enabled. The menu and the keys
take the same way through FLTK's editor.

## Checks

The three tests on master's FLTK:

```
redo_after_undo_and_typing_does_nothing
  left: "ald"
 right: "abchello world"
typing_after_undo_or_redo_is_a_step_of_its_own: after Undo
  left: "hello world"
 right: "ahello world"
undo_and_redo_give_back_every_text
346 of 3000 sequences fail; the shortest is
seed 2708: from "helo é\nworld"
   found ("lo é\nworld", true, true)
     not ("lo é\nworld", true, false) (the text, can undo, can redo)
   after [Remove(2, 3), Insert(9, "كلمة"), Undo, Remove(0, 2)]
```

- In 73 of the 3000 sequences, Undo or Redo gave a text that was never there.
- After the fix all pass; also 300,000 other sequences, once, by hand.
- The tests fail with each of three errors put into the fix on purpose: Undo does not
  close the step (183 sequences fail), Redo does not (176), a removal joins a closed
  step (57).
- The random actions test of T0235 (PR #509): its exception for this case is removed.
  Its long variant, from the seeds 1, 5001 and 900001: 450 sequences, 22,500 actions,
  no failure. It was not run on the old FLTK without the exception.
- `scripts/gates.sh`: 1518 tests passed, 0 failed, zero warnings.
- `docs/pr/scenarios/redo-after-undo.sh`, light and dark, before and after, with the
  key and from the menu.
- Draft PR #518.

## Not checked

- Windows, macOS and Wayland by hand. CI runs the three tests on Linux and macOS; on
  Windows it only builds FerrisPad with the changed fork.

## Approved (2026-12-30)

The user approved the PR and its merge.
