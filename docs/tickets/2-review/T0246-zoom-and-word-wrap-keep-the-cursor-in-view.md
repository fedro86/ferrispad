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

- Word wrap in the split view. Showing the cursor after a change of font, a
  window resize or the line numbers' switch: there only the text stays.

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

- `src/app/state.rs` (`zoom`, `apply_reading_order`, `apply_settings`),
  `src/app/controllers/view.rs` (`toggle_word_wrap`)
- the fork of FLTK: `Fl_Text_Display` (`recalc_display`, `wrap_mode`,
  `display_insert`), tag `1.5.24-ferrispad.28`; `Cargo.toml` and the notices

## Notes

- Found while trying T0231 (PR #479).
- In 1.0.0 by the user's decision of 2026-12-28.

## What was done

**The causes**, all in how FLTK lays the text out again at the next drawing:

1. Nothing asked it to show the cursor. Taller or longer rows push the
   cursor's row out of the window.
2. FLTK keeps the *number* of the top row, not its text. When the rows wrap
   differently, the same number is another place: a zoom step, a switch of word
   wrap, another width of the window or of the line numbers. In a big file that
   is hundreds of lines away.
3. In a wrapped text over 16 KB FLTK goes to the cursor by an estimated number
   of rows, which can miss it. With two bytes a letter it missed almost always.
4. With word wrap off and the view scrolled sideways, FLTK goes down to the
   cursor, then finds the rows there too short for the sideways offset, and
   goes back to the old top row to correct it. A plain Page Down has it too.
5. In the same place, when the rows in view limit the sideways offset, FLTK goes
   on with the offset from before: after lines were pasted, the cursor at the
   start of a long line was 600 pixels left of the view.

**The fix.** Causes 2 to 5 are cured where they are, in our fork of FLTK
(tag `1.5.24-ferrispad.28`, from `1.5.24-ferrispad.19` of T0243):

- when no scroll was asked for, a new layout keeps the text at the top of the
  view and works out the row's number from it. The position is remembered until
  the next scroll or edit, so steps there and back end at the same row;
- if the estimate misses the cursor, the view goes to the cursor's row;
- the sideways correction stays at the rows the view has come to, and starts
  from the offset the view has.

Cause 1 is FerrisPad's: `ViewController::keep_cursor_in_view`, called before a
change, asks for the cursor if its row is in view. It is the rule T0231 had in
`apply_reading_order`, which now calls it, as `zoom` and the word wrap switch
do. The Settings dialog's word wrap goes the same way as the menu's.

**A first version** did all of it in FerrisPad, by telling FLTK the top row's new
number. The review found that it still lost the place when the line numbers
changed width too, and that it gave up the sideways position.

### The regression test

`tests/cursor_in_view_ui.rs`, the real window and `AppState`: each step with word
wrap on and off, the cursor on the last row in view and far away; files of 20,000
and 100,000 lines with the view in the middle and line numbers that change width;
two bytes a letter; the line numbers' switch; jumps to near and far lines; an
edit above the view; a view scrolled sideways, with zoom, Page Down and a paste.

On the code before T0246 it has 125 failures, for example:

```
"Zoom(In), word wrap true, far false",
"WordWrap, word wrap true, far true: line 12 was at the top, now line 40",
"580 bytes, Zoom(In), far true: line 9996 was at the top, now line 9213",
"200 bytes, Zoom(Out), far true: line 49989 was at the top, now line 59701",
"580 bytes, LineNumbers, far true: line 9996 was at the top, now line 10594",
"two bytes a letter: a jump from row 1 to line 11 misses it",
"scrolled sideways, Page Down true",
```

`far false` alone is the cursor out of view after the step. On the first version
it failed too, on the big files, the two-byte text, the sideways position and
Page Down. The paste (cause 5) failed before its own line was added: "lines
pasted, scrolled sideways: the cursor at x -555".

Each other part of the fix was taken out in turn (14 changes): the test fails for
13. The last only matters when the estimate is of no rows at all.

To run it:
`FERRISPAD_GATES_CMD='nix develop -c cargo test --test cursor_in_view_ui' scripts/gates.sh`

### The time

`tests/draw_timing_zoom.rs` (ignored by default), release build, a 20 MB file
of 40,000 lines, the cursor in view. The step and its drawing in ms, before →
after: the fastest of 15, from three runs of each build in turn.

| Word wrap | Cursor | Zoom in | Zoom out | Wrap switch |
|---|---|---|---|---|
| on | start | 50 → 57 | 54 → 58 | 28 → 35 |
| on | middle | 155 → 58 | 162 → 54 | 34 → 43 |
| on | end | 286 → 52 | 51 → 51 | 36 → 35 |
| off | start | 19 → 18 | 21 → 19 | 66 → 63 |
| off | middle | 19 → 20 | 26 → 23 | 214 → 76 |
| off | end | 18 → 22 | 24 → 21 | 298 → 81 |

FLTK no longer walks to the wrong place and back.

To run it:
`FERRISPAD_GATES_CMD='nix develop -c cargo test --release --test draw_timing_zoom -- --ignored --nocapture' scripts/gates.sh`

### Not covered

- After the line numbers' switch, a resize or a change of font the text at the
  top stays, but a cursor on the last rows can still go out of the window.
- The cursor of an editable split view pane on zoom.
- One line of 200,000 characters, word wrap off, the cursor in its middle: zoom
  in still loses the cursor sideways, as before.
