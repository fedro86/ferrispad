---
id: T0229
title: Move the cursor by screen order in right-to-left text
status: done
created: 2026-12-27
severity: ~
area: ui
release: 1.0.0
depends-on: [T0227, T0230]
issue: 482
---

## Goal

In right-to-left text, the Left arrow should always move the cursor left on
screen, also through an English word inside an Arabic line. This is the
user's decision (T0224, decision 3). Today Left always goes back in the
file's order, so in Arabic it moves right on screen.

## In scope

- Left/Right move to the next place on screen, across the borders between
  Arabic and Latin, one visible character at a time (combining marks and
  joined letters such as لا are not split). It replaces the spike's plain
  swap of the two keys.
- At such a border one position in the text has two places on screen: the
  cursor remembers which one it is at.
- Shift+Left/Right extend the selection to the new cursor. The selection is
  one range of the text, so it can look split on screen.
- Ctrl+Left/Right by words, also in screen order. Home/End go to the
  line's logical start and end.
- Double-click selects a whole Arabic or Hebrew word; Page Up/Down keep the
  cursor's x.

## Out of scope

- Which character Backspace and Delete take: they keep the file's order.
- The macOS Option/Command variants beyond what FerrisPad maps today.

## How to test

### Regression test (red first)

In `tests/rtl_layout_ui.rs`, real key presses on each line of
`rtl-mixed.txt`: from the right end, press Left until the line ends. The
cursor's x must decrease at every step and every place must be visited.

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test rtl_layout_ui --test rtl_cursor_ui --test rtl_random_ui --test composed_characters' scripts/gates.sh
```

- Before: it fails, on line 2 the x increases. After: it passes.
- The same with Right, with Shift (check the selected bytes) and with
  Ctrl.
- Latin-only lines: the positions visited are the same as on `master`.

### By hand

1. `XDG_CONFIG_HOME=$(mktemp -d) nix develop -c cargo run -- docs/pr/scenarios/fixtures/rtl-mixed.txt`
2. Click at the right of line 3 and hold Left: the cursor crosses the line
   from right to left, through `FerrisPad`, without jumping back.
3. Double-click an Arabic word: only that word is selected.

## Acceptance criteria

- [x] Left always goes left on screen and Right always right, on every
      line of the fixture, in both paragraph directions.
- [x] No place is skipped, and none is a trap.
- [x] Latin-only text behaves exactly as before
      (the rare exceptions are under *Known limit* and on the page).
- [x] The red test failed before the fix.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork: `Fl_Text_Editor.cxx`, `Fl_Text_Display.cxx`, `fl_utf8.cxx`
- `Cargo.toml` (the rev), `Cargo.lock`, `THIRD-PARTY-NOTICES.md`,
  `scripts/notices/components.md`, `docs/guides/BUILD_GUIDE.md` (the tag)
- `tests/rtl_cursor_ui.rs`, `tests/draw_timing_keys.rs`,
  `tests/support/caret.rs` (new), `tests/rtl_layout_ui.rs`,
  `tests/rtl_random_ui.rs`, `tests/composed_characters.rs` (new),
  `tests/support/`
- `src/ui/editor_container.rs` (Tab)
- `docs/pr/scenarios/rtl-keys.sh` (new)

## Notes

- Size: L (S up to a day, M 2–4 days, L 1–2 weeks).
- T0224's ticket 3. It needs T0227's kept layout to step from one place to
  the next.
- FLTK is changed in the public fork `fedro86/fltk-sys-ferrispad`, by the
  recipe T0225 wrote in `docs/guides/BUILD_GUIDE.md`: a branch there, then a
  new tagged rev pinned in `Cargo.toml`.
- Background: `docs/tickets/3-done/T0224-rtl-option-c-spike.md` (the
  spike: how it works, measurements, what does not work, the user's
  decisions) and `docs/tickets/3-done/T0222-rtl-reading-order-study.md`.
  The spike's code is branch `spike/T0224-rtl-code` (`82eb485b`, no PR).
- Issue #446: this ticket's own issue says "Part of #446" and never closes
  or comments on #446.

## What was done

Nearly all the code is in the fork, on the branch
`T0229-cursor-by-screen-order`: the tag `1.5.24-ferrispad.6`, on top of T0227's
tag `1.5.24-ferrispad.5`, one commit with what the review asked for, and the
merge of T0230's tag `1.5.24-ferrispad.12` (the tag `1.5.24-ferrispad.13`), and
the kept column (`1.5.24-ferrispad.14`), and what the second review asked for
with the merge of T0230's tag `1.5.24-ferrispad.15`. FerrisPad pins the tag
`1.5.24-ferrispad.16`. In FerrisPad only the Tab key changed
(`editor_container.rs`).

**One thing is remembered:** whether the cursor stands at the end of the
character before it (`mCursorAfter`). At a border between Arabic and Latin
one position in the text has two places on screen, the end of one character
and the start of the next; that is the difference between them. Everything
that reads the cursor (status bar, line highlight, brackets, sessions, MCP)
still gets the position in the file, as before.

- *Cleared* by any edit, and by a program that moves the cursor to another
  position.
- *Set* by an arrow key, a click, a drag and Up/Down/Page (the place nearest
  to the pointer or to the kept x), and by typing, Tab, Backspace, Ctrl+Z and
  Ctrl+Shift+Z: the cursor stays next to the character before it.
- *Delete and Cut* keep the cursor's place on screen: next to the character it
  was next to or, when that one is deleted, to the one that comes in its place.
- *Kept* by a scroll, a redraw, a focus change and a new font.

**An arrow key** crosses one visible character and leaves the cursor at that
character's far edge. A letter with its marks is one character, and so is لا.
Invisible characters are crossed together with their neighbour. If a step does
not leave its row, FLTK's own move takes over, so no row can hold the cursor
up. FLTK's old
swap of the two keys in right-to-left paragraphs is gone.

**At the end of a line** the line's own first letter decides: in a line that
reads right to left, Left at its left end goes on to the next line, and Right
at its right end goes back to the line before. In a line that reads left to
right it is as always. A line with no letter follows the lines around it.

**Words** (Ctrl) stop where a word begins, in screen order, with FLTK's own
idea of a word.

**Shift+Left/Right** on a selection made elsewhere (a search, Ctrl+A) move
the edge that is on that side of the screen.

**Double click** in a line with right-to-left text selects the word of the
letter under the pointer. Before, the outer half of a word's last letter
belonged to the next character.

**Up/Down/Page** take the nearest place of the cursor in the new line. In
right-to-left text they were one letter off.

**A line end next to U+200D** (review): FLTK took the two as one character, put
both lines in one row, and the arrows were held up there in right-to-left text.
"ه" with that joiner at a line's end is ordinary Persian. In the fork a line end
is never part of a composed character (`src/fl_utf8.cxx`). This also puts the
cursor on the right row in Latin text, on an empty last line after a joiner.
The same goes for a space and a tab: where a line was wrapped at a space with a
joiner after it, the next letter was drawn at the end of the row, but the
arrows passed over it.
Emoji sequences inside a line are one step, as before.

**After a flag** (second review): what follows a whole flag has nothing before it
to belong to, as after a space. With a loose U+200D there, Backspace took the
joiner and half of the flag, and Left stopped inside it; with U+FE0F FLTK does
that too. The same rule covers a flag made of tags (Wales): one function,
`flag_start()`, finds both kinds. The steps back also read one byte before the
text when it begins with half a flag, as in FLTK. They do not any more.

**What counts as right-to-left text** (second review): a line with U+FE0F, which
many emoji have (a warning sign, a heart, a plane, a keycap), was taken for one
that may need the layout, so Ctrl+Left, Ctrl+Right and a double click in it were
not FLTK's own. U+FE00..U+FE3F is out of that check now. The Latin ligatures
U+FB00..U+FB06 (ﬁ as one character) are still in it, so a line with one of them
has these small differences; they are rare in a text file.

**Not changed:** which character Backspace and Delete take, Home, End, and the positions FLTK's own
functions give (`move_left`, `next_word` and so on): they keep the file's
order.

### Above T0227's limits

A line over 16384 bytes is drawn by FLTK, and its places on screen cannot be
trusted. There the arrows keep the file's order, as on `master`: Left goes
back. The same holds inside a row with too many pieces. `rtl_cursor_ui.rs`
tests both, and that no line is a trap.

### Undo and Redo from the Edit menu

They undo in the text buffer, not in the editor, so where two directions meet
the cursor can still show at the other place of its position. The keys go
through the editor and keep the side.

### Known limit: loose parts of emoji

With whole emoji, letters and marks, Left and Right stop at the same places, and
at FLTK's. With loose parts they can still differ, as in FLTK but less often:
three halves of flags in a row, two joiners in a row, a joiner between an emoji
or a letter and a flag, the end of a tag flag without its black flag.

### The merge of T0230

A right-to-left paragraph now scrolls from its right edge. Git did not flag
four places:

- the three calls of `place_cursor_near` (`FL_PUSH`, `FL_DRAG`, `FL_RELEASE`)
  count the pointer's x from `x_of_zero()`;
- `bidi_place_x()` rounds with `floor`, as the drawing does left of zero. No
  test can show it here: with this machine's fonts every width is a whole
  pixel.

T0230's random lines are longer and have emoji and flags. They showed:

- a space that ends the text at the end of a wrapped row: Left did not stop
  before it. `row_is_cut()` now asks which row shows the position;
- a space with U+200D after it, above;
- three checks of the test that were too strict: an emoji with a skin tone and a
  flag are one step, a row can be cut between a letter and its marks, and a walk
  does not start inside an emoji.

### The column of Up and Down in a scrolled paragraph

In a right-to-left paragraph scrolled sideways, Down through a short line, an
empty one or a left-to-right one lost the column: the cursor went on near the
start of the lines. FLTK keeps an x for Up and Down and takes -1 for "none". An
x left of the text area is negative there, so it was never kept. "None" is
`INT_MIN` now (`NO_PREFERRED_X`), in all five places that set it: the
constructor, `insert_position()`, any edit (so also another buffer),
`paragraph_rtl()`, and `place_cursor()` when only the side changes. `move_up()`
and `move_down()` are the only two that read it, also for Page Up, Page Down and
Shift.

It came with T0230, which made such paragraphs scroll: its tag
`1.5.24-ferrispad.12` shows it too. The default mode never did, since an x is
never negative there.

**Scrolled between two presses** (the wheel, the scrollbar, Ctrl+Up): the column
is kept as a place in the line and not on screen, so the next press goes to the
same letter and scrolls the view to it, as in FLTK.

Not changed, from reading the code: in a right-to-left paragraph the x is
counted from the left of the text area, so when the window is resized between
two presses, the column moves by the difference.

### The cache's key

Nothing was added: a step reads the layout and changes nothing in it.

### Functions of the fork that changed (for T0230)

- `Fl_Text_Display.cxx`: the constructor, `insert_position`, `insert`,
  `overstrike`, `position_to_xy`, `move_up`, `move_down`,
  `buffer_modified_cb`, `fl_text_drag_prepare`, `handle` (`FL_PUSH`,
  `FL_DRAG`, `FL_RELEASE`).
- `fl_utf8.cxx`: `fl_utf8_next_composed_char`, `fl_utf8_previous_composed_char`.
- `Fl_Text_Editor.cxx`: `kf_undo`, `kf_redo`, `kf_backspace`, `kf_delete`, `kf_cut`, `kf_move`, `kf_ctrl_move`, `kf_meta_move`,
  `handle_key` (the swap removed).
- `Fl_Text_Display_bidi.cxx`: `bidi_x`, `bidi_handle_vline`
  (`FIND_INDEX_FROM_ZERO`), the new `bidi_piece_at`, `bidi_place_x` and
  `cursor_x_from_zero`, and one new section at the end of the file.

### The red test

`the_arrows_go_by_screen` in `tests/rtl_layout_ui.rs`, with real key presses, on the
fork as T0227 pins it:

```
مرحبا بالعالم: Right goes from Caret { pos: 0, x: 125, row: 0 } to Caret { pos: 2, x: 116, row: 0 }
```

The review's points, each red on the tag `1.5.24-ferrispad.6`:

- `a_joiner_at_a_line_end`: in the Persian text, Left stops at 22, the start of
  line 2, for ever: `[0, 2, 4, 6, 7, 13, 11, 9, 7, 16, 21, 22, 22, 22, …]`;
- `composed_characters.rs`: `"a\u{200d}\nb"` stops at `[0, 5, 6]`, not
  `[0, 4, 5, 6]`;
- `correcting_a_word`: after `x` and Backspace at the end of `FerrisPad` the
  cursor is at x 99, not 189; `deleting_keeps_the_place`: 89, not 189;
- `replacing_a_selection`: Backspace on a selection, "after the last letter";
- `a_click_inside_a_selection`: x 125, not 85;
- `the_kept_x_follows_the_side`: Up goes to x 85, not 125.

For the merge, each of the three calls put back as it was, one at a time, in a
paragraph scrolled by 1500 pixels (`a_border_scrolled_sideways`):

```
a click at 891, of 893..983: the cursor is at 983
a drag at 891, of 893..983: the cursor is at 983
a click in a selection at 891, of 893..983: the cursor is at 983
```

And `undo_and_redo` without its rule: after Ctrl+Z at the end of `FerrisPad` the
cursor is at x 99, not 189; after Redo at 99, not 199.

The second review's points, on the tag `.14`:

- `what_follows_a_flag_is_not_tied_to_it`: Belgium's flag and U+200D, on
  `[0, 8, 11]`, back `[0, 4, 11]`;
- `a_joiner_after_a_flag` (real keys): Left stops at `[4, 0]`, not `[8, 0]`;
- `the_steps_back_read_nothing_before_the_text`: ends with SIGSEGV, as the memory
  before the text is closed there;
- `rtl_random_ui`, with U+FE0F in its Latin list: 102 problems; the 25 it
  prints are all of Ctrl+Left and Ctrl+Right, such as "WordRight from 0 goes to 3, not 9";
- `a_double_click_in_latin_text`, on the right half of a tab in a line with a
  warning sign: the tab is selected, `(3, 4)`, not the word after it, `(4, 8)`.

And `the_column_over_other_lines`, on the tags `.12` and `.13`: in the
right-to-left paragraph the cursor came back from the short line at byte 4 of the
long one on `.12` and 6 on `.13`, and not where it was, in the middle of the
view. All 12 cases of that paragraph failed (Up and Down or by pages, with and
without Shift, not scrolled in between, or to 0, or to 700), and none of the 12
of the default mode.

### Tests

- `tests/support/caret.rs`: `arrow_problem`, the rule "Left always goes left
  on screen" as one function, for T0235.
- `tests/rtl_layout_ui.rs`: each line of the fixture, in both paragraph
  directions, with the arrows, Shift and Ctrl.
- `tests/rtl_cursor_ui.rs` (new): what sets and clears the side, clicks,
  typing, Backspace, Delete, Tab and Cut, selections, joined letters, words, double click, from line to line,
  CRLF, joiners at line ends, wrapped rows, lines FLTK draws, Cmd+Left and
  Cmd+Right (the function: only macOS binds the keys), a split view with its
  real size.
- `tests/composed_characters.rs` (new, no window): the steps of FLTK's composed
  characters, on and back.
- `tests/rtl_random_ui.rs`: random walks on random lines, and in Latin lines
  the same positions as FLTK's own functions.

There are no unit tests without a window: the stepping is C++ in the fork,
where only a widget can call it. The random test stands in for them.

**Each rule was taken out once**, in a build of its own, to see a test fail. In
the first round 19 of 20 did. The one that cannot: the redraw when only the side
changes, because `show_insert_position()`, which follows every key and click,
draws the whole text again anyway. The line stays, as `insert_position()` has it
too. The review found three more with no test: the side after a selection that a
program made, Cmd+Left/Right, and the end of a row that is cut in a word and
drawn by FLTK. The first two have a test now; the third was not needed any more
(FLTK's own move does it) and is gone, with a test of the row. Of the rules this
round added, all fail a test when they are taken out, but one: the side after an
input method takes back its unfinished text, which needs an input method.

**Random texts:** the test no longer keeps U+200D away from line ends. 15 seeds of
900 lines, about 1.6 million steps, without a wrong step. Six of them (8, 9, 11,
12, 14, 21) failed T0226's check of clicks, on two U+200D in a row after a
space. Since a space is never tied to a joiner they pass, with that check as
strict as it was. After the merge, on T0230's lines: 21 seeds of 900 lines,
about 2.3 million steps, and no problem of any kind. With the tag `.16`: seeds 1 to
9, no problem. Seed 102, which the review found, has 6 on one line, an Arabic
comma and a space inside U+202E, 2 pixels apart in the wrong order. T0230's build
has them too.

**Latin text:** 4 seeds of random keys, clicks and edits (36,240 lines of state),
on the tag `1.5.24-ferrispad.6` and now: the same but for two cases. After a
joiner and a newline at the text's end the cursor is now on its own row. And from
inside an emoji sequence, where only a program or a selection can put the cursor,
Left goes to the sequence's start and not to its middle.

Again with the tag `.14`, against `master` itself (plain FLTK 1.4.5) and T0230's
tag `.12`: 6 seeds, 54,360 lines of state. The two are the same as each other.
This build differs from them in 11 lines, all from the two cases above; the
column of Up, Down and the pages is the same everywhere.

Those texts had no U+FE0F. With the tag `.16`, on the review's own texts, which
have it: 6 seeds, 56,988 lines of state, against `master`. They part at 11 places,
all from the two cases above or the same rule (from inside an emoji, a joiner
before a line end, a skin tone after a tab or a line end). With the tag `.14` it
was 22: the other 11 were the double clicks and Ctrl+Left near U+FE0F.

**Composed characters**, 300,000 random texts of each kind, against FLTK's two
functions: with whole emoji the same stops in every text, on and back. With loose
parts thrown in, the stops on and back differ in 13,789 (83,470 in FLTK, 35,161
with the tag `.14`), and no step reads before the text (AddressSanitizer).

### Measurements

Release build, private Xvfb, on a machine shared with other builds.
`tests/draw_timing.rs`, median ms per page, T0227 and then this ticket:

| Page | T0227 | T0229 |
|---|---|---|
| code | 9.6 | 8.4 |
| Chinese | 14.4 | 12.1 |
| right-to-left text | 8.6 | 4.9 |

Nothing in the drawing changed, so these differences are noise.
`tests/draw_timing_keys.rs` (new) measures an arrow key from the press to the
drawn window. Median ms of the runs, both builds in turn (2 each; 8 each, of 60
presses, for the Latin 16 KB lines, where the first runs looked slower):

| Text, key Left | T0227 | T0229 |
|---|---|---|
| code | 4.9 | 4.2 |
| right-to-left lines | 3.4 | 4.1 |
| Latin, 16 KB lines | 49 (fastest 38) | 42 (fastest 32) |
| Arabic, 16 KB lines | 23 | 25 |
| Arabic and Latin, 16 KB lines | 44 | 41 |
| Arabic and Latin, 32 KB lines | 73 | 90 |
| Arabic and Latin, one 1 MB line | 279 | 263 |

Nearly all of it is the drawing. The differences go both ways and are within
the noise of this machine; for the 32 KB lines the fastest runs are 64 and
71 ms.

Ctrl+Left or Ctrl+Right, one press, over lines with no letter between two
right-to-left lines (the review's point 5; it looked at the whole block again for
each line):

| Lines | before | now |
|---|---|---|
| 1,000 blank | 23 ms | 1 ms |
| 5,000 blank | 0.6 s | 1.8 ms |
| 10,000 blank | 2.5 s | 2.3 ms |
| 100,000 blank, from the first one on | 43 s | 13 ms |
| 1,000 of ten dashes | 0.21 s | 3.7 ms |
| 100,000 of ten dashes, from the first one on | 30 s | 0.13 s |

The other keys were measured again and are not slower.

After the merge and the kept column, T0230's tag `.12` and `.14` in turn, 3 runs
each; the fastest median of the three, in ms, as other builds were running:

| Text | Left, .12 | Left, .14 | Down, .12 | Down, .14 |
|---|---|---|---|---|
| code | 3.1 | 3.0 | 3.6 | 3.4 |
| right-to-left lines | 2.6 | 2.6 | 2.7 | 2.5 |
| Latin, 16 KB lines | 21 | 23 | 31 | 31 |
| Arabic, 16 KB lines | 17 | 16 | 19 | 19 |
| Arabic and Latin, 16 KB lines | 25 | 25 | 28 | 28 |
| Arabic and Latin, 32 KB lines | 49 | 49 | 55 | 52 |
| Latin, one 1 MB line | 282 | 202 | 218 | 232 |
| Arabic and Latin, one 1 MB line | 199 | 202 | 198 | 201 |

### Not checked

Wayland, Windows and macOS on screen. On macOS, Cmd+Left and Cmd+Right are Home
and End: in a line that reads right to left Cmd+Left goes to its right end, as
before this change.

## Approved (2026-12-28)

The user approved the PR and its merge, with the choices the page marks:
from an Arabic line Left goes on to the next line, the cursor stays next to
the letter typed, Ctrl stops where a word begins, and a double click in a line
with right-to-left text takes the word under the letter.
