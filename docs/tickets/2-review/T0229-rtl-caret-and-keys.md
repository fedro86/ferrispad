---
id: T0229
title: Move the cursor by screen order in right-to-left text
status: review
created: 2026-12-27
severity: ~
area: ui
release: 1.0.0
depends-on: [T0227]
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

- Backspace and Delete: they keep the file's order.
- The macOS Option/Command variants beyond what FerrisPad maps today.

## How to test

### Regression test (red first)

In `tests/rtl_layout_ui.rs`, real key presses on each line of
`rtl-mixed.txt`: from the right end, press Left until the line ends. The
cursor's x must decrease at every step and every place must be visited.

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test rtl_layout_ui --test rtl_cursor_ui --test rtl_random_ui' scripts/gates.sh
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
- [x] Latin-only text behaves exactly as before.
- [x] The red test failed before the fix.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork: `Fl_Text_Editor.cxx`, `Fl_Text_Display.cxx`
- `Cargo.toml` (the rev), `Cargo.lock`, `THIRD-PARTY-NOTICES.md`,
  `scripts/notices/components.md`, `docs/guides/BUILD_GUIDE.md` (the tag)
- `tests/rtl_cursor_ui.rs`, `tests/draw_timing_keys.rs`,
  `tests/support/caret.rs` (new), `tests/rtl_layout_ui.rs`,
  `tests/rtl_random_ui.rs`, `tests/support/`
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

Nearly all the code is in the fork. FerrisPad pins its tag `1.5.24-ferrispad.6`
(branch `T0229-cursor-by-screen-order`, one commit on top of T0227's tag
`1.5.24-ferrispad.5`). `services/bidi.rs` and `editor_container.rs` did not
have to change.

**One thing is remembered:** whether the cursor stands at the end of the
character before it (`mCursorAfter`). At a border between Arabic and Latin
one position in the text has two places on screen, the end of one character
and the start of the next; that is the difference between them. Everything
that reads the cursor (status bar, line highlight, brackets, sessions, MCP)
still gets the position in the file, as before.

- *Cleared* by any edit, and by a program that moves the cursor to another
  position.
- *Set* by an arrow key, a click, a drag and Up/Down/Page (the place nearest
  to the pointer or to the kept x), and by typing: the cursor stays next to
  the letter that was typed.
- *Kept* by a scroll, a redraw, a focus change and a new font.

**An arrow key** crosses one visible character and leaves the cursor at that
character's far edge. A letter with its marks is one character, and so is لا.
Invisible characters are crossed together with their neighbour. FLTK's old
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

**Not changed:** Backspace, Delete, Home, End, and the positions FLTK's own
functions give (`move_left`, `next_word` and so on): they keep the file's
order.

### Above T0227's limits

A line over 16384 bytes is drawn by FLTK, and its places on screen cannot be
trusted. There the arrows keep the file's order, as on `master`: Left goes
back. The same holds inside a row with too many pieces. `rtl_cursor_ui.rs`
tests both, and that no line is a trap.

### The cache's key

Nothing was added: a step reads the layout and changes nothing in it.

### Functions of the fork that changed (for T0230)

- `Fl_Text_Display.cxx`: the constructor, `insert_position`, `insert`,
  `overstrike`, `position_to_xy`, `move_up`, `move_down`,
  `buffer_modified_cb`, `fl_text_drag_prepare`, `handle` (`FL_PUSH`,
  `FL_DRAG`).
- `Fl_Text_Editor.cxx`: `kf_move`, `kf_ctrl_move`, `kf_meta_move`,
  `handle_key` (the swap removed).
- `Fl_Text_Display_bidi.cxx`: `bidi_x`, `bidi_handle_vline`
  (`FIND_INDEX_FROM_ZERO`), the new `bidi_piece_at`, `bidi_place_x` and
  `cursor_x_from_zero`, and one new section at the end of the file.

### The red test

`the_arrows_go_by_screen` in `tests/rtl_layout_ui.rs`, with real key presses, on the
fork as T0227 pins it:

```
tests/rtl_layout_ui.rs:242: مرحبا بالعالم: Left ends the line at Caret { pos: 0, x: 125, row: 0 }, before position 2
```

### Tests

- `tests/support/caret.rs`: `arrow_problem`, the rule "Left always goes left
  on screen" as one function, for T0235.
- `tests/rtl_layout_ui.rs`: each line of the fixture, in both paragraph
  directions, with the arrows, Shift and Ctrl.
- `tests/rtl_cursor_ui.rs` (new): what sets and clears the side, clicks,
  typing, selections, joined letters, words, double click, from line to line,
  CRLF, wrapped rows, lines FLTK draws, a split view.
- `tests/rtl_random_ui.rs`: random walks on random lines, and in Latin lines
  the same positions as FLTK's own functions.

There are no unit tests without a window: the stepping is C++ in the fork,
where only a widget can call it. The random test stands in for them.

**Each rule was taken out once**, in a build of its own, to see a test fail:
19 of 20 did. The one that cannot: the redraw when only the side changes,
because `show_insert_position()`, which follows every key and click, draws the
whole text again anyway. The line stays, as `insert_position()` has it too.

**Random texts:** seeds 1, 3 and 4 (3500 lines, about 414,000 steps) without a
wrong step.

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

### Not checked

Wayland, Windows and macOS on screen, and Cmd+Left/Right on macOS.
