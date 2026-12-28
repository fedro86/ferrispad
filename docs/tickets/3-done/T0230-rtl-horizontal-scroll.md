---
id: T0230
title: Scroll horizontally in right-to-left paragraphs
status: done
created: 2026-12-27
severity: ~
area: ui
release: 1.0.0
depends-on: [T0227]
issue: 481
---

## Goal

With word wrap off, a right-aligned line wider than the window runs off the
left edge and cannot be reached: FLTK's horizontal scrolling starts from
the left. After this ticket the whole line can be scrolled to, and the
view follows the cursor.

## In scope

- In a right-to-left paragraph the scroll offset counts from the right
  edge, and the scrollbar starts at its right end.
- The view follows the cursor when typing, with the arrows and with
  Home/End.
- Shift+wheel and a horizontal touchpad scroll move the text the way the
  fingers go.
- The scrollbar's range comes from the longest line, as today.

## Out of scope

- Switching the direction: T0231. The tests set it directly.
- Moving the vertical scrollbar or the line numbers to the other side: they
  stay where they are, as in Notepad.

## How to test

### Regression test (red first)

In `tests/rtl_layout_ui.rs`: word wrap off, a right-to-left paragraph with
the long line of `rtl-wrap.txt`, the cursor at its end. The other ways to
scroll are in `tests/rtl_scroll_ui.rs`, many random lines in
`tests/rtl_random_ui.rs`.

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test rtl_layout_ui --test rtl_scroll_ui --test rtl_random_ui' scripts/gates.sh
```

- Before: the first one fails, the cursor's x is left of the text area.
  After: all pass.
- Shots: `docs/pr/scenarios/rtl-nowrap.sh`, light and dark. It uses the
  shortcut of T0231 (PR #479), so it needs a build that has both tickets.
- By hand, on such a build: open `rtl-wrap.txt`, turn word wrap off, press
  Ctrl + Right Shift, hold the Left arrow to the end of the line.

## Acceptance criteria

- [x] Every part of a long right-to-left line can be reached with the
      keyboard, the scrollbar and the wheel.
- [x] Left-to-right documents scroll as before.
- [x] The red test failed before the fix.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork: `Fl_Text_Display.cxx`, `Fl_Text_Display.H`,
  `Fl_Text_Display_bidi.cxx`, `README.md`
- `Cargo.toml` (the rev), `Cargo.lock`, `THIRD-PARTY-NOTICES.md`,
  `scripts/notices/components.md`, `docs/guides/BUILD_GUIDE.md` (the tag)
- `tests/rtl_scroll_ui.rs` (new), `tests/rtl_layout_ui.rs`,
  `tests/rtl_random_ui.rs`, `tests/draw_timing_rtl.rs`, `tests/support/x11.rs`
- `docs/pr/scenarios/rtl-nowrap.sh`, `ltr-nowrap.sh` and its fixture (new)

## Notes

- Size: M (S up to a day, M 2–4 days, L 1–2 weeks).
- T0224's ticket 4.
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

**FLTK's offset keeps its meaning.** `mHorizOffset` says how far the view is
from the edge where the lines start. For left-to-right paragraphs that is the
left edge, as always. For right-to-left ones it is the right edge. Its range
is the same, 0 to the longest line in view less the text area. So the code
that limits the offset, and what reads or restores it, did not change. Only
three things differ in a right-to-left paragraph:

- where zero is on screen (`x_of_zero()`): the text moves right as it is
  scrolled;
- the scrollbar's value: it shows where the view is on screen, so it starts at
  its right end;
- the sign, when the view is scrolled by an amount on screen: to show the
  cursor, and while a selection is dragged out of the window.

The start of the lines therefore stays at the right edge when the window, the
line numbers or the longest line change.

**What follows from it, each checked by a test** (`tests/rtl_scroll_ui.rs`,
with real X keys, wheel notches and drags):

| Way or event | In a right-to-left paragraph |
|---|---|
| End, Home, an arrow held along the whole line | the cursor stays in view |
| typing at the line's end | the cursor and the word typed stay in view |
| the slider dragged to each end | the line's last and first letter |
| Shift + wheel, touchpad | up and left go to the left, down and right to the right, as in a left-to-right text |
| a selection dragged out of the window | scrolls on by itself, both ways |
| the window resized, line numbers on or off | the text stays at the right edge, at the same offset; both ends still in reach |
| zoom | both ends still in reach |
| word wrap on, then off | on: nothing to scroll. Off: the start of the lines |
| the longest line grows | what is in view stays; there is more to scroll to |
| it shrinks, or is deleted, while its end is in view | the view goes back, with no empty space |

**A Latin word typed at the end of the line.** The screenshots showed this
one. After a Latin word the cursor stands at its right end, and the word grows
to the left: the cursor was in view and the word was not. So the word before
the cursor is now scrolled into view with it, when both fit
(`bidi_typed_word()`). The test, before that change:

```
tests/rtl_scroll_ui.rs:191:9:
the word typed begins at 5, not in view
```

**Above the limits of T0227** FLTK still draws the line, from its left end,
with its own wrong cursor inside right-to-left words. In a right-to-left
paragraph such a line now ends at the right edge when it is wider than the
text area, and it scrolls with the others, so both its ends can be seen. For
this the line is measured once more at each draw, cursor move and click. One
that is narrower, and the rows of a wrapped one, still start at the left.

- *Left of such a line* there can be empty space, when the view is scrolled
  past its beginning. A click there, and Down to there, go to its first byte,
  its nearest end. (The review found this one: they went into the line, or to
  its far end.)
- *Down onto such a line with tabs* keeps the cursor's place on screen. FLTK
  counted the tabs from the wrong place there.
- *A click far from the line's first letter.* FLTK finds the letter by
  measuring the line from its first one, one letter at a time: in 32 KB about
  a minute. The place is now first narrowed down by halving
  (`bidi_find_near()`), in right-to-left paragraphs only. (The test, before
  that, in a debug build: `rtl_scroll_ui.rs:411:9: 19.005409472s`.) It halves at any
  character, also in a line of box-drawing signs, Arabic presentation forms or
  emoji, and never inside an emoji of several characters.

**A click in a line that is laid out** (T0227's lines, up to 16 KB) had the
same defect: `bidi_find()` halved a piece only where a letter could not belong
to an emoji, so in a line of box-drawing signs, emoji or presentation forms it
measured one letter after the other. Both now share one loop,
`bidi_halfway()`. So this ticket also speeds up T0227's lines, in both
directions of text. Two answers changed, both only at the last pixel or inside
a joined character:

- a click exactly on the edge between two letters of a right-to-left piece
  always gives the letter whose left edge it is. Before, it depended on where
  the piece had been halved;
- the cursor never lands inside letters tied by a zero-width joiner.

Letters tied by joiners are one character to FLTK, of any length. When one was
longer than half of what was being halved, the halving gave up and the rest
was measured letter by letter. (The second review found this.) It now goes on
from that character's end.

**The space before a flag** was measured with half of the flag, and after
another emoji it came out too wide. In an Arabic line with "word 😀 🇮🇹" the
cursor before the flag stood inside the flag, and a click there found the
space. `bidi_skip_letter()` now goes past the whole emoji. This came with
T0227's code (PR #480) and is fixed here, in one go: that branch does not
change. The function's other two calls ask for the first character that is not
a sign. An emoji is a sign, so there only letters tied by a joiner are now
taken together. Keycaps, skin tones and joined emoji after a space were in the
right place already; the test now has them too.

**The cache's key did not change.** A layout's places count from zero, before
scrolling, so scrolling changes no layout.

**The default mode** scrolls as before: the offset and the scrollbar count
from the left for every line. A long Arabic line starts at its right end,
which is out of view until the cursor goes there: opening the file does that,
since the cursor is at the start of the line. Then End, the scrollbar, the
wheel or the arrows go left to the line's end. A short line next to it is out
of view meanwhile, since it starts at the left. One thing changed there: an
Arabic word typed at the end of a long left-to-right line grows to the right
of the cursor, and it is now scrolled into view with the cursor, as a Latin
word is in a right-to-left paragraph.

**What FerrisPad stores.** It never stores the horizontal position. A
session, a tab switch, a changed line ending and a search store or set the
cursor, and the view follows it. The split view sets the horizontal offset to
0 when it scrolls: in a right-to-left paragraph that is the right edge.

**Functions of the fork that changed**, for the merge with T0229:

- `Fl_Text_Display.cxx`: `position_to_xy`, `display_insert`, `handle_vline`,
  `update_h_scrollbar`, `h_scrollbar_cb`, `scroll_timer_cb`, `find_x`;
- `Fl_Text_Display_bidi.cxx`: one line each in `bidi_draw`,
  `bidi_handle_vline` (two) and `bidi_x`, and the last lines of
  `cursor_x_from_zero`;
- and in it `bidi_find`: the halving, and `bidi_skip_letter`: a whole emoji.
  `bidi_starts_character` is gone;
- new there: `x_of_zero`, `fltk_line_zero`, `bidi_find_near`,
  `bidi_typed_word`, `bidi_halfway`.

FerrisPad pins the fork's tag `1.5.24-ferrispad.15` (`d7522b9f`), on its
branch `T0230-rtl-horizontal-scroll`.

**The red test**, on T0227's code:

```
tests/rtl_layout_ui.rs:366:5:
the cursor at the line's end (-493) must be in the text area (40..1095)
```

**The red tests after the review**, in `tests/rtl_scroll_ui.rs`, each on the
fork with the fixes before it and without its own:

```
an Arabic word at the end of a Latin line:
  ك: 1109, past 1095
a click left of a line that FLTK draws, which begins at x 145:
  assertion `left == right` failed: 45, left of 145   left: 11, right: 0
Down to the same place:
  assertion `left == right` failed: Down at 45, left of 145   left: 12, right: 0
the cursor's place, going to such a line with tabs from the one below:
  75 from 345
one click in a line of box-drawing signs, 20 KB, debug build:
  ─: 9.124008619s
```

**The red tests for the laid-out line**, on the tag `.11`, debug build:

```
one click at the far end of a line of box-drawing signs, 16000 bytes:
  tests/rtl_scroll_ui.rs:651:17: ─, 16000 bytes, scrolled by 52280: 9.712790916s
a click on each edge of 150 Hebrew letters:
  tests/rtl_scroll_ui.rs:678: א: the letter at 1005
```

The same test also checks that a click never lands inside letters tied by a
joiner. That part passed on the old code too: it guards, it was not red.

**The red tests after the second review**, on the tag `.12`, debug build:

```
one click past a character of 8 KB, tests/rtl_scroll_ui.rs:
  16002 bytes, 0..8002 is one, at 32564: 18.373395065s
the cursor before and after a flag, tests/rtl_layout_ui.rs:
  مرحبا word 😀 🇮🇹, rtl false: 135 to 145, 20 wide
```

**Each part was taken out once**, in a build of its own, and a test failed:
the background left of a line that FLTK draws, the signs of the two scrolls,
the scrollbar's value and its callback, a click's place, where FLTK's lines
begin, and Up and Down onto such a line. The review found three more that no
test saw; each has one now, seen failing: the tabs in a line that FLTK draws, a
Latin word wider than the window, and the width that `bidi_find_near()` hands
on. Not seen failing: two roundings (`floor` in `bidi_x`, `ceil` for the line's
width). With this machine's fonts all widths are whole pixels, so they change
nothing here.

**The random check** (`tests/rtl_random_ui.rs`) now also scrolls every second
line, in both modes, in a narrow window: each cursor place and a click move
by the offset, nothing is out of reach, and the cursor is scrolled into view.
It now has lines of box-drawing signs, emoji and presentation forms too, and
long runs of one direction. No problem in 1500 lines each of the seeds 1 to 5.
With seed 2 it once found ink in the space before a flag. The emoji was in its
place: the space was measured too wide (see above). With that fixed, lines with
emoji are in every check, and the five seeds have no problem.

**Old and new clicks compared**, `.11` and `.12`: 40 long mixed lines, in both
directions of paragraph, 304,000 answers (the cursor and the letter at each
place). 420 differ. The 43 cursor places among them were inside joined letters
before. Of the 377 letters, 344 were looked at one by one: all exactly on the
edge of two letters. The others are inside joined letters.

## With T0231 (PR #479)

A throwaway merge of `ticket/T0231`, T0227 and this branch, never pushed. The
conflict is the list of scenarios; since T0227's last change also
`bidi.rs`, where both add lines before `set_paragraph_rtl` and both stay. Its `tests/reading_order_ui.rs` passes as
it is. What has to change there:

- `bidi::set_paragraph_rtl` shows the cursor only in the default order. With
  this ticket it can for both: the `if !rtl` and the comparison of x go, and
  what is left is `show_insert_position()` when the cursor's row is in view.
  With that, a cursor at the end of a 2000-character line is in view after
  Ctrl + Right Shift too (tried, with a test, in that merge);
- its doc comment and T0231's "What stays as it is" say that the view cannot
  go there yet: both sentences go;
- `tests/rtl_scroll_ui.rs` sets the direction on the editor. There it has to
  set the document's `reading_order` (in `load()`), or the next bind of the
  buffer puts back the document's own.

## Measurements

`tests/draw_timing_rtl.rs`, release builds, T0227's code and this branch by
turns, on a desktop that other work was using: read the ranges, not the single
numbers. Fastest round, ms per page:

| Text | T0227 | This branch |
|---|---|---|
| left-to-right code | 6.5–10.1 | 6.4–7.2 |
| Chinese and Japanese | 11.7–14.2 | 11.0–13.7 |
| the Arabic fixture, default mode | 4.6–5.5 | 4.1–5.8 |
| the Arabic fixture, right-to-left paragraph | 2.9–4.2 | 2.4–3.3 |

No text is slower beyond the noise. One Arabic line in a right-to-left
paragraph, no word wrap, ms each:

| Line | | T0227 | This branch |
|---|---|---|---|
| 4 KB | draw | 2.1 | 1.5–3.6 |
| | cursor move | 0.6 | 0.4–1.05 |
| | click | 2.1 | 1.4–2.4 |
| 32 KB, over T0227's limit | draw | 69–109 | 71 |
| | cursor move | 3–4.6 | 9.8 |
| | click | 7–11 | 102 |
| | typing | 74–119 | 103 |

Over the limit a cursor move and a click cost more: the line is measured first.
The click is also not the same one: before, it could only land near the line's
first letters.

**One click** in the middle of the first view, one line of 20 KB in a
right-to-left paragraph, release build, ms:

| Line | First version | Now |
|---|---|---|
| box-drawing signs | 5839 | 33 |
| Arabic presentation forms, no spaces | 7755 | 35 |
| emoji | 3939 | 23 |
| Arabic | 47 | 61 |
| Latin | 51 | 57 |

**One click at the far end of a line that is laid out**, 16 KB, in a
right-to-left paragraph, release build, median, ms:

| Line | `.11` | `.12` |
|---|---|---|
| box-drawing signs | 10705 | 20 |
| emoji | 6317 | 17 |
| Arabic presentation forms | 4370 | 19 |
| Arabic words | 59 | 61 |
| Arabic without spaces | 29 | 29 |
| highlighted Rust code | 0.75 | 0.76 |
| prose with a Latin word | 0.71 | 0.69 |

The same click past one very long character, 8 KB of Arabic letters tied by
joiners, ms:

| The other 8 KB | `.12` | `.15` |
|---|---|---|
| plain Arabic letters | 7176 | 31 |
| box-drawing signs | 4039 | 29 |

**The space before a whole emoji costs nothing that can be measured.** Release
builds of `.12` and `.15` by turns. Pages of 100 long lines (200, 1000 and 4000
bytes a line; code, prose, words and single letters of both directions; with
and without word wrap), drawn for the first time, drawn again, scrolled and
typed in: over 184 figures, the fastest of four rounds, `.15` takes 1.00 times
`.12` in the median and at most 1.06 times. With the layout turned off, where
none of this code runs, the same comparison gives 1.00 and 1.08. Fastest
round, ms:

| | `.12` | `.15` |
|---|---|---|
| a page of left-to-right code | 4.6 | 4.6 |
| a page of Chinese and Japanese | 7.5 | 7.9 |
| a page of 4 KB lines, Arabic words, first draw | 30.5 | 29.8 |
| the same, a flag and an emoji by turns | 70.9 | 71.3 |
| a click in such a line of emoji | 51.5 | 54.0 |
| a click past 4 KB of Arabic words, a space and 8 KB of tied letters | 4.3 | 5.9 |
| the same, default mode | 4.1 | 7.6 |

The last text is the only one of these that got slower: it takes a character of
8 KB, which is now measured whole.

**Left-to-right text, against T0227's tag** (`1.5.24-ferrispad.8`), release
builds of the tag `.9` (before T0227's `.10` and the click in a laid-out
line), by the review's probe:
2400 random actions (keys, clicks, wheel, touchpad, scrollbar, edits, resize,
wrap, zoom; four seeds of 600), with the scrollbar, the cursor, the selection
and six clicks written down after each: no difference. `.12` and `.15` give the
same 2400 answers too. Drawing a page of code
took 4.8–9.8 ms here and 5.4–6.2 ms there; bringing the cursor into view, which
now also looks for a word before it, 0.54–1.0 ms and 0.68–0.94 ms in a line of
80 bytes, 71–118 ms and 100–102 ms in one of 15 KB. That is noise on this
machine.

**Pixels**, `compare.sh` against `master` (`463c7bff`), font 18, light and
dark, 24 pairs: `ltr-nowrap.sh` (long left-to-right lines with tabs, scrolled
with the wheel, End and Home, selected and typed in), `ltr-unchanged.sh` and
`editor.sh`. 22 pairs are identical. The other two differ in 9 pixels at the
round corners of the editor's frame. Those pixels also change between two runs
of one build, by up to 62 levels of 255 in the review's runs. The pairs are
from the first version, the left-to-right check above from the tag `.9`.

## What stays as it was

- FLTK's horizontal scrolling looks at the lines in view only: scrolling up or
  down to shorter lines brings the view back, in both directions of text.
- A line over T0227's limits keeps the wrong cursor inside right-to-left words.

## Not checked

- By hand, by the user.
- A real touchpad: the test sends X's buttons for it. Wayland, Windows and
  macOS on screen (CI builds and tests them).

## Gates and CI

- `scripts/gates.sh`: green, 1355 tests passed, 7 ignored (the timing tests).
- CI on `f23fc5cf` (PR #483): all jobs green: gates on Linux x64 and arm64,
  Windows x64 build, build dependencies, harness links. `macos-gates.yml`
  runs by itself only for pull requests to `master`, so it is started on the
  branch by hand.

## Approved (2026-12-28)

The user approved the PR and its merge.
