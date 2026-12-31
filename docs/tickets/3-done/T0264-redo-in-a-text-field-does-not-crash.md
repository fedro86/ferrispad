---
id: T0264
title: Redo in a text field does not crash after an undo and new typing
status: done
created: 2026-12-30
severity: severe
area: ui
release: 1.0.0
depends-on: []
issue: 538
---

## Goal

In a one-line text field, Redo can crash FerrisPad when text was typed or deleted after an
Undo. FLTK does not clear the list of the redo steps there, so Redo applies a step made for
another text, at a position outside this one. It is the same mistake as the editor's
(T0248), in another class of FLTK.

Example, in an empty field: type `hello`, Left, Left, `X`, Ctrl+Z, End, Backspace four times,
Ctrl+Shift+Z.

## In scope

- After an Undo, any change of a field's text clears its redo list.
- Undo and Redo of several steps, one after another, still give back each text in between.
- One-line and multi-line fields, and fields that hide their text.
- The fix is in FerrisPad's fork of FLTK.

## Out of scope

- The editor's own Undo (T0248, T0249).
- What one undo step of a field holds.

## How to test

### Regression test (red first)

1. The example above in a field, on the private display.
2. A random test of a field: typing, deleting, moving, Undo and Redo, against a model that
   keeps every text; a failure prints its seed.

- Before: the example crashes. After: Redo does nothing there, and the random test finds no
  text that was not there before.

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test field_undo_redo_ui' scripts/gates.sh
```

### By hand

1. The example above in the Find field. Expect Redo to change nothing.

## Acceptance criteria

- [x] The example and the random test pass; Redo never gives a text that was not there
      before.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork's `src/Fl_Input_.cxx` (`replace`, `undo`, `redo`)
- `Cargo.toml`, `Cargo.lock`, the notices and the build guide: the new pin
- `tests/field_undo_redo_ui.rs`
- `docs/pr/scenarios/redo-in-a-field.sh`

## Notes

- Shown with a small program that uses FLTK alone.
- In 1.0.0 by the user's decision of 2026-12-30.

## What was done

**The cause.** `Fl_Input_::replace()` clears the redo list only where a change begins a
new undo step. After an Undo the current step is an older one: a change at its place
joined it, and the redo list stayed.

**The fix**, as in T0248. `undo()` and `redo()` close the step that is current after them.
The first change after that clears the redo list and begins a step of its own. It is one
block before the code that joins changes, which stays as it was.

The one visible effect besides the fix, as in the editor since T0248: what is typed after
an Undo or a Redo is undone alone, not with what was typed before it. A Redo that finds
nothing to redo changes nothing and closes no step: what is typed next can still join the
step before it.

All the fields share this class: one line, several lines, hidden text, numbers.

**The fork:** tag `1.5.24-ferrispad.46` (`e2f97638`), one commit on `.44`, the tag master
pinned. `Fl_Input_.cxx` +22 / -1 lines with the notice, and one line in `build/source.rs`.

**The test.** fltk-rs has no call for a field's Redo, so the test sends the real
Ctrl+Shift+Z on the private X display, and runs on Linux only. The example is typed with
real keys, with one Backspace and with four. The random edits are 300 sequences for each
kind of field, about 3 seconds together.

## Checks

On master's FLTK:

```
Redo after 1 Backspace
  left: "helXl"
 right: "hell"
Redo after 4 Backspace
  left: ""
 right: "h"
one line: 4 of 60 sequences fail; the shortest is
seed 1: found "hello é world", not "hello é wd"
```

- The ticket's example (four Backspaces) did not end the test program on this machine at
  once: it emptied the field and damaged memory. The random test with 1000 sequences did
  end it: `double free or corruption (out)`, signal 6.
- The ticket's example in the Find field of the real app, on the private display: master's
  build can end: here with `double free or corruption (!prev)`, in the review's run it went
  on with damaged text. With the fix the field keeps `h`.
- After the fix all pass; also 20,000 other sequences for each kind of field, once, by hand.
- The test fails with each of three errors put into the fix on purpose: Undo does not close
  the step (the example fails), Redo does not (22 of 300 sequences fail), the redo list is
  only cleared and the change still joins the older step (39 of 300).
- `docs/pr/scenarios/redo-in-a-field.sh`, light and dark, before and after.
- Every step of the page's recipe, key by key in the real app on the private display.
- `scripts/gates.sh`: 1586 tests passed, 0 failed, zero warnings.
- Draft PR #540.

## Approved (2026-12-31)

The user approved the PR and its merge.
