---
id: T0246
title: Zoom and the word wrap switch keep the cursor in view
status: review
created: 2026-12-28
severity: moderate
area: ui
release: 1.0.0
depends-on: [T0231]
issue: 506
---

## Goal

With the cursor on a row that is in view, View > Zoom In or a switch of word wrap
lays the text out again and can leave the cursor's row outside the window. The
next key then makes the text jump. With word wrap off, zoom can also leave the
cursor out of view to the side.

## In scope

- After a zoom step, a zoom reset and a word wrap switch, the cursor is in view if
  its row was in view before.
- A cursor that was already out of view stays so: the text in front of the reader
  does not jump to it.
- The same rule as the reading order's switch (`apply_reading_order`, T0231), in
  one shared helper.

## Out of scope

- Word wrap in the split view, and a change of font or font size.

## How to test

### Regression test (red first)

A UI test: a document of long lines, the cursor on the last row in view; zoom
in, and switch word wrap on and off.

- Before: the cursor's row is outside the window. After: it is inside. A second
  case has the cursor far away: the first row in view does not change to show it.

### By hand

1. Open a file of long lines, click a word in the last row of the window.
2. Press Ctrl+= three times, then switch View > Word Wrap. Expect the cursor in
   view after each step.

## Acceptance criteria

- [x] Zoom in, zoom out, reset and both word wrap switches follow the rule.
- [x] No extra layout pass on a big file: the time of a zoom step is measured
      before and after.
- [x] The regression test failed before the fix, for the bug's reason.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/state.rs` (`zoom`, `apply_reading_order`), `src/dispatch.rs`
  (`handle_view`), `src/app/controllers/view.rs` (`toggle_word_wrap`)

## Notes

- Found while trying T0231 (PR #479).
- In 1.0.0 by the user's decision of 2026-12-28.

## What was done

**The causes**, all in how FLTK lays the text out again at the next drawing:

1. Nothing asked it to show the cursor. Taller or longer rows push the
   cursor's row out of the window.
2. FLTK keeps the *number* of the top row, not its text. When the rows wrap
   differently, the same number is another place: on a switch of word wrap the
   test's line 40 took the place of line 12. In a big file this is far away.
3. With word wrap off and the view scrolled sideways, FLTK goes down to the
   cursor, then finds the rows there too short for the sideways offset, and
   goes back to the old top row to correct it. The cursor is lost again.

**The fix.**

- `ViewController::keep_cursor_in_view`, called before a change: if the
  cursor's row is in view, the next layout shows the cursor, from the lines'
  start (cause 3). It is the rule T0231 had in `apply_reading_order`, which
  now calls it. `zoom` and `set_word_wrap` call it too.
- `ViewController::set_word_wrap` replaces two copies of the same `if`, in
  `toggle_word_wrap` and `apply_settings`, so a switch in the Settings dialog
  follows the rule as well. It tells FLTK the new number of the top row
  (cause 2). `zoom` calls it when word wrap is on and the view is not at the
  top of the file.

**What a user may notice.** With word wrap off and the view scrolled
sideways, a zoom step moves the view sideways to the first place from the
lines' start that shows the cursor, as the reading order's switch does. When
the cursor's row is out of view, the view does not move sideways.

### The regression test

`tests/cursor_in_view_ui.rs`: the real window and `AppState`; each step with
word wrap on and off; the cursor on the last row in view, and far away; three
steps before any drawing; and a view scrolled sideways. When the cursor is far
away, the line at the top must stay. Before the fix it had 26 failures:

```
"Zoom(In), word wrap true, far false",
"Zoom(In), word wrap true: line 10 was at the top, now line 8",
"WordWrap, word wrap true, far false",
"WordWrap, word wrap true: line 12 was at the top, now line 40",
"SettingsWordWrap, word wrap true, far false",
"three steps at once, word wrap true",
"Zoom(In), word wrap false, far false",
"WordWrap, word wrap false, far false",
"WordWrap, word wrap false: line 40 was at the top, now line 12",
"zoom in, scrolled sideways",
```

`far false` is the cursor out of view after the step. Zoom out and reset never
failed: the rows get shorter.

To run it:
`FERRISPAD_GATES_CMD='nix develop -c cargo test --test cursor_in_view_ui' scripts/gates.sh`

### The time

`tests/draw_timing_zoom.rs` (ignored by default), release build, a 20 MB file
of 40,000 lines, the cursor in view. The step and its drawing, the fastest of
five, in ms. Other builds ran on the machine: differences of a few
milliseconds mean nothing.

| Word wrap | Cursor | Zoom in | Zoom out | Wrap switch |
|---|---|---|---|---|
| on | start | 84 → 89 | 84 → 88 | 51 → 55 |
| on | middle | 248 → 149 | 256 → 144 | 63 → 76 |
| on | end | 405 → 184 | 76 → 180 | 53 → 81 |
| off | start | 26 → 41 | 34 → 40 | 103 → 121 |
| off | middle | 36 → 41 | 45 → 44 | 353 → 130 |
| off | end | 39 → 35 | 45 → 36 | 604 → 141 |

With word wrap on, a zoom step away from the top counts the rows once more.
That count is an estimate over the bytes, not a layout, and it saves FLTK's
walk to the wrong place and back. The one slower case is zoom out at the end
of the file, where FLTK had no walk to make. Showing the cursor without cause
2's cure was tried first: the wrap switch in the middle took 1900 ms.

To run it:
`FERRISPAD_GATES_CMD='nix develop -c cargo test --release --test draw_timing_zoom -- --ignored --nocapture' scripts/gates.sh`

### Not covered

- The same can happen on other changes of layout: the line numbers' switch,
  a window resize, a change of font. The last is out of scope here.
- The cursor of an editable split view pane on zoom.
