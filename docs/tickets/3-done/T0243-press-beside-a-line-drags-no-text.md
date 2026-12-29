---
id: T0243
title: A press in the empty space beside a line starts no text drag
status: done
created: 2026-12-28
severity: moderate
area: ui
release: 1.0.0
depends-on: [T0226, T0231]
issue: 493
---

## Goal

Select the first Arabic word of a line, press in the empty space to the right of
the line and drag: FerrisPad takes the press for one inside the selection and
drags the word. Released on another line, the word is moved there; released
where it was, the file is marked as modified. In "Right to Left" the same
happens to the left of a Latin line. Undo brings the text back.

## In scope

- A press starts a text drag only when the pointer is over selected text as it
  is drawn. Beside the line, before its start and after its end, it starts a new
  selection, as in Latin text. (Where a selection goes on to the next line, the
  space after the line end is drawn as selected too: there a press drags, also
  in Latin text. One exception, as before the fix: where the selection begins
  inside the last right-to-left word of the line, a press there starts a new
  selection, because the nearest position, the start of that word, is not
  selected.)
- In both reading orders, wrapped and not, scrolled sideways, with a selection
  of several lines, with tabs, and on an empty line inside a selection.

## Out of scope

- Dragging text that is really under the pointer: it stays as it is.

## How to test

### Regression test (red first)

A UI test with real mouse events: a line that begins with an Arabic word, the
word selected, press beside the line, move to another line, release.

- Before: the word is moved. After: the text is the same, and a selection
  goes from the line's edge to the pointer.

### By hand

1. Open `docs/pr/scenarios/fixtures/rtl-mixed.txt`, double-click the first
   Arabic word of a line.
2. Press in the empty space right of that line, drag to the line below, release.
   Expect a new selection and no change of the text.
3. The same with `press-beside-a-line.txt` (same folder) after Ctrl + right
   Shift: the word `first`, a press left of line 1.

## Acceptance criteria

- [x] No press beside a line moves text or marks the file as modified.
- [x] Left-to-right text behaves as before.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork `fedro86/fltk-sys-ferrispad`: `Fl_Text_Display.cxx` (`handle`,
  `FL_PUSH`), `Fl_Text_Display_bidi.cxx`; its new tag in `Cargo.toml`
- `Cargo.toml`, `Cargo.lock`, the notices and the build guide: the new pin
- `tests/rtl_cursor_ui.rs`, `tests/support/x11.rs`
- `tests/rtl_scroll_ui.rs`, `tests/reading_order_ui.rs`,
  `tests/support/draw_timing.rs`: the test fix below
- `docs/pr/scenarios/press-beside-a-line.sh`

## Notes

- Found while trying the right-to-left tickets together (PR #479); it came with
  T0226 (PR #474).
- The fork is changed by the recipe in `docs/guides/BUILD_GUIDE.md`.

## What was done

**The cause.** On a press `Fl_Text_Display` asks for the position nearest to the
pointer, and drags when the selection holds it. Beside a Latin line that is the
line's end, which a selected first word does not hold. Beside an Arabic line, or
a Latin line in "Right to Left", it can be the line's first position.

**The fork**, tag `1.5.24-ferrispad.19` (`654337da`), from `.16`: a press on a
selected position now also asks `bidi_on_selection(X, Y)` whether the place
under the pointer is drawn as selected:

- over text: whether the character under the pointer is selected;
- beside it: whether the line's end is. That is what colours the empty space;
- a line that FLTK draws itself in a left-to-right document: no new question.

Functions changed: `Fl_Text_Display::handle()` (one condition, in `FL_PUSH`) and
the new `Fl_Text_Display::bidi_on_selection()` in `Fl_Text_Display_bidi.cxx`, with
its declaration. No other function.

**In the text too**, next to a selection: the unselected half letter beside it no
longer starts a drag in a line with right-to-left text. In Latin lines of a
left-to-right document it still does, as in FLTK.

**A test fix on the way:** `tests/rtl_scroll_ui.rs` failed on a loaded machine
("the word typed begins at 5, not in view"), because it could look at the view
before FLTK had scrolled it to the cursor, which happens only when it draws; the
helpers that send real keys now draw after the last event.

## Checks

The three tests, in `tests/rtl_cursor_ui.rs`, on `.16`:

```
a_press_beside_a_line, :369
  left to right: " الإصدار\nsecoهذاnd line\n", None
          not "هذا الإصدار\nsecond line\n", Some((0, 26))
  right to left: " word\nfirstsecond line\n", None
          not "first word\nsecond line\n", Some((0, 15))
a_press_beside_a_very_long_line, :392
  at 165, from 205: a text drag, 40 pixels left of the line
a_text_drag_starts_on_selected_text, :519
  14 presses that drag where nothing is drawn as selected
```

- The third one presses 3 and 30 pixels from every edge of the selection and
  beside the lines, and compares with the screen: both orders, wrapped rows,
  scrolled sideways, tabs, an empty line in a selection, eleven selections. A
  press drags only on a selected background, and always well inside one when the
  nearest position is selected too. It fails with each of six small errors put
  into the fork's rule on purpose. Once, by hand, with many more places: 50,988
  presses, of which 4,898 dragged, and none was wrong.
- **The cost:** in a right-to-left document, a press on a selection in a line over
  16 KB takes about 2.5 times as long: for 17 KB, 80 to 250 ms in a debug build.
  That is what a press with nothing selected already took. Elsewhere it is a few
  milliseconds at most.
- **Latin text against master's FLTK** (`fltk-sys` 1.5.24 from crates.io), in a
  small program outside the repository: 10,000 random clicks, double and triple
  clicks, Shift+clicks and drags, five series, with wrapped rows, tabs, empty
  lines and a view scrolled sideways. The text, the selection and the cursor are
  the same after each one. In 1,662 of them the press met the selection.
- Draft PR #498, on master.
- `scripts/gates.sh`: 1443 tests passed, 0 failed, zero warnings.
- `rtl_scroll_ui` with its Xvfb on one core: six runs out of six pass;
  before the fix five out of seven failed, at the same line.
- `docs/pr/scenarios/press-beside-a-line.sh`, light and dark, before and after.

## Not checked

- Windows, macOS and Wayland by hand. The rule is in the shared code; CI builds
  and tests it there, but the tests with real mouse events are X11 only.

## Approved (2026-12-29)

The user approved the PR and its merge.
