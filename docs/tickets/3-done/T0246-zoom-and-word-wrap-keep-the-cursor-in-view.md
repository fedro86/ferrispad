---
id: T0246
title: Zoom and the word wrap switch keep the cursor in view
status: done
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
- A Save in the Settings dialog does the same, and leaves the cursor and the
  selection where they are in the text, whatever setting changed.
- The same rule as the reading order's switch (`apply_reading_order`, T0231), in
  one shared helper.

## Out of scope

- Word wrap in the split view. Showing the cursor after a font size from the
  Format menu, a window resize or the line numbers' switch in the View menu: there
  only the text stays.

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
3. File > Settings, Save, with nothing changed; then again with another tab width.
   Expect the same Ln and Col in the status bar, and the cursor in view.

## Acceptance criteria

- [x] Zoom in, zoom out, reset and both word wrap switches follow the rule.
- [x] A Save in Settings keeps the cursor, the selection and the place in the text.
- [x] No extra layout pass on a big file: the time of a zoom step is measured
      before and after.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/state.rs` (`zoom`, `apply_reading_order`, `apply_settings`),
  `src/app/controllers/view.rs` (`toggle_word_wrap`),
  `src/app/controllers/tabs.rs` (`set_all_tab_distance`)
- the fork of FLTK: `Fl_Text_Display` (`recalc_display`, `wrap_mode`,
  `display_insert`) and `Fl_Text_Buffer` (`tab_distance`), tag
  `1.5.24-ferrispad.30`, joined in `1.5.24-ferrispad.35`; `Cargo.toml` and the notices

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
6. Every Save in Settings sets the tab width again, and FLTK then reports the
   whole text as deleted and put back, also when the width is the same. The cursor
   went to Ln 1, Col 1, and a wrapped text to another place.

**The fix.** Causes 2 to 6 are cured where they are, in our fork of FLTK
(tag `1.5.24-ferrispad.30`, from `1.5.24-ferrispad.19` of T0243). For the merge it was
joined with T0228, T0234 and T0237, which landed first: FerrisPad pins the tag
`1.5.24-ferrispad.35`. The regression test also runs with Arabic letters in every file
since then, whose rows are higher (T0234). The cures:

- when no scroll was asked for, a new layout keeps the text at the top of the
  view and works out the row's number from it. The position is remembered until
  the next scroll or edit, so steps there and back end at the same row;
- if the estimate misses the cursor, the view goes to the cursor's row, and it goes
  there at once if that is more than a window away;
- the sideways correction stays at the rows the view has come to, and starts
  from the offset the view has;
- a new tab width is reported as a new look of the text, not as an edit, and the
  same width not at all. So a file is not marked as modified by it, and Undo and
  Redo go on: FerrisPad no longer has to put the modified mark back.

Cause 1 is FerrisPad's: `ViewController::keep_cursor_in_view`, called before a
change, asks for the cursor if its row is in view. It is the rule T0231 had in
`apply_reading_order`, which now calls it, as `zoom` and the word wrap switch
do. A Save in Settings calls it when the font, its size, the tab width, the
line numbers or word wrap changes.

**A first version** did all of it in FerrisPad, by telling FLTK the top row's new
number. The review found that it still lost the place when the line numbers
changed width too, and that it gave up the sideways position. The second review
found cause 6: the test for Settings passed because the cursor, at Ln 1, was in
view.

### The regression test

`tests/cursor_in_view_ui.rs`, the real window and `AppState`: each step with word
wrap on and off, the cursor on the last row in view and far away; files of 2,000
and 10,000 lines with the view in the middle and line numbers that change width;
two bytes a letter; the line numbers' switch; jumps to near and far lines; an
edit above the view; a view scrolled sideways, with zoom, Page Down and a paste. A
Save in Settings with nothing changed, with word wrap, with the font, its size, the
line numbers and the tab width: the cursor and the selection stay in the text, for
most of them in a big file too; lines that just fill the window, where the line
numbers or a font with wider letters make each row two; a tab is as wide as the
new tab width; a tab behind keeps its cursor; the file is not modified, and Undo and
Redo work. It takes about 12 s in the debug gates on a quiet machine (43 s before the
files were made smaller), more when other builds run.

On the code before T0246 its first form, with files of 20,000 and 100,000 lines,
had 125 failures, for example:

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
pasted, scrolled sideways: the cursor at x -555". The steps in Settings failed
before cause 6 was cured:

```
"Settings(Nothing), word wrap true, far false: the cursor went from 4995 to 0",
"Settings(FontSize), word wrap false, far false",
"580 bytes, Settings(TabWidth), far true: line 9997 was at the top, now line 8479",
```

The third review found the line numbers switched on in Settings: "full rows,
Settings(LineNumbers(true))" failed before they were in the condition.

Each part of the fix was taken out or changed in turn (25 changes): the test fails
for 21. That it passes for the other four does not prove that they change nothing,
only that this test does not see it:

- two are about how a jump goes to the cursor's row (always by the estimate first,
  or never). The first is the slow jump under *The time*;
- the new tab width stored but not reported: a Save in Settings lays the text out
  again anyway, so the rows are right there. Another caller would need the report;
- the same tab width reported as a new look: only a layout more.

A tab width that is never stored passed until the test measured a tab; now it fails.
Nine of the 25 were run on the last version, the others on the one before it.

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

FLTK no longer walks to the wrong place and back. The table was measured before
cause 6 was cured, which does not touch these steps.

A jump to a far line of a wrapped 20 MB file, processor time: 233 ms before T0246,
443 ms with the first cure of cause 3, which walked to the estimated row and then
counted again. Now it goes to the cursor's row at once: about 85 ms, against about
355 ms for that first cure in the same session.

To run it:
`FERRISPAD_GATES_CMD='nix develop -c cargo test --release --test draw_timing_zoom -- --ignored --nocapture' scripts/gates.sh`

### Not covered

- After the line numbers' switch in the View menu, a resize or a font size from the
  Format menu the text at the top stays, but a cursor on the last rows can still go
  out of the window. In Settings the line numbers and the font size follow the rule.
- An edit above the view that adds or removes rows, by a plugin for example, moves
  the text in a wrapped file, as before.
- The cursor of an editable split view pane on zoom.
- One line of 200,000 characters, word wrap off, the cursor in its middle: zoom
  in still loses the cursor sideways, as before.

## Approved (2026-12-29)

The user approved the PR and its merge.
