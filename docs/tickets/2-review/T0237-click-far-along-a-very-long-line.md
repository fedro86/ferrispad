---
id: T0237
title: A click far along a very long line does not freeze the window
status: review
created: 2026-12-28
severity: moderate
area: ui
release: 1.0.0
depends-on: [T0229, T0230]
issue: 507
---

## Goal

With word wrap off, one click near the end of a 20 KB line freezes the
window: 37 s for Latin text, 21 s for Arabic, 5 s for Chinese. A minified
JSON or a log line is enough. FLTK looks for the letter under the pointer by
measuring the text again from the start of the piece for each letter.

## In scope

- FLTK's own search (`handle_vline` / `find_x`) finds the letter by halving,
  as `bidi_find_near()` does since T0230, for a click, a drag, a double
  click, and Up and Down onto such a line.
- The same letter as today at every pixel, tabs, emoji, marks and highlighted
  text included.
- A bound for a line of several megabytes: measured and recorded.

## Out of scope

- Drawing and wrapping very long lines.
- The read-only viewer's pages of one very long line, unless the same change
  cures them (then say so).

## How to test

### Regression test (red first)

`tests/long_line_click_ui.rs`, a real text editor on a private display, word
wrap off:

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test long_line_click_ui' scripts/gates.sh
```

- Seven lines of 20 KB: a click at nine places in each takes under 2 s in a
  debug build, and finds the place that was clicked. Before: 214 s for the
  first click.
- 30 random lines: the place found is the one of a plain walk, letter by
  letter, at about 400 pixels of each line. `FERRISPAD_RANDOM_PIXELS=100000`
  asks for every pixel, `FERRISPAD_RANDOM_LINES` and `FERRISPAD_RANDOM_SEED`
  for more and other lines.

Timings of a release build, about ten minutes up to 200 KB:

```bash
FERRISPAD_CLICK_MAX=200000 FERRISPAD_GATES_CMD='nix develop -c cargo test --release --test draw_timing_click -- --ignored --nocapture' scripts/gates.sh
```

### By hand

1. Open a minified JSON of one line of 20 KB, turn word wrap off,
   press End. (`docs/pr/scenarios/long-line-click.sh` writes one. Under 16 KB the
   JSON is highlighted, and its colours cut it into short pieces: it never
   froze.)
2. Click a letter in the middle of the window. Expect the cursor there at
   once (before: the window hangs for half a minute or more).

## Acceptance criteria

- [x] A click anywhere in a 20 KB line takes under 100 ms in a release build
      (18 to 45 ms to find the letter; drawing the line after it is out of scope).
- [x] The random test finds no place that differs from the walk.
- [x] A left-to-right file draws and clicks as before, and no slower.
- [x] The regression test failed before the fix, for the bug's reason.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork `fedro86/fltk-sys-ferrispad`: `Fl_Text_Display_bidi.cxx`,
  `Fl_Text_Display.cxx` (the notice and a comment), `README.md`
- `Cargo.toml` (the rev), `Cargo.lock`, `THIRD-PARTY-NOTICES.md`,
  `scripts/notices/components.md`, `docs/guides/BUILD_GUIDE.md` (the tag)
- `tests/long_line_click_ui.rs`, `tests/draw_timing_click.rs` (new)
- `docs/pr/scenarios/long-line-click.sh` (new) and its line in the README

## Notes

- Measured while reviewing T0230 (PR #483); `master` has it too.
- The fork is changed by the recipe in `docs/guides/BUILD_GUIDE.md`.
- In 1.0.0 by the user's decision of 2026-12-28.

## What was done

All the code is in the fork, tag `1.5.24-ferrispad.26` (`46000361`, branch
`T0237-click-on-long-lines`), on top of the tag `.16` that `master` pins.

**The cause is FLTK's own `find_x()`.** For each letter it passes it measures
the text from the start of its piece again. A piece is text of one style
without a tab, so a plain line is one piece, and the time grows with the
square of the distance. T0230 had already cured it for right-to-left
paragraphs, with `bidi_find_near()`; left-to-right ones kept FLTK's way.

**`find_x()` itself is unchanged.** It only starts later: `bidi_find_near()` now
gives it a place shortly before the pointer in both kinds of paragraph, and it
walks on from there. So it finds the same letter, if no letter before that
place ends past the pointer. Two things make sure of it:

- *It starts at least one row's height before the pointer.* Text can get
  narrower when a letter is added, because the letter before it changes its
  shape. The most seen on this machine was 7 pixels, in Tamil; a row is about
  20 there.
- *It looks on one side of the first letter only.* Signs and spaces take the
  font of the first letter after them. 400 spaces were 2400 pixels narrower
  once an Arabic letter followed.

**The place is guessed, not halved.** The ticket asked for halving. That is
about 14 measurements in 20 KB, each of them 3 to 6 ms, so close to the limit
of 100 ms. The width of the first 64 bytes gives a guess, and the guess is
measured and corrected: in even text the second one is right. Each fourth step
halves what is left, for text of which one part is much wider than another.

**Very wide lines.** Pango counts a width in 1/1024 pixel in 32 bits, so over
2,097,152 pixels (about 200 KB of Latin text at size 16) the width it gives is
wrong. FLTK's walk always found the first place that fits. To find the same
one, a step that could go past that width no more than doubles the text.

`bidi_halfway()` is now `bidi_cut()`, which cuts at any place;
`bidi_find()`, the search in lines that are laid out, uses it as before.

### The tests

`tests/long_line_click_ui.rs`, red on the tag `.16`, debug build:

```
{"key": 12345, "word": true}, : 214.567323744s
```

The random part compares with a walk written in the test. A longer run (seed 1,
150 lines, every pixel, both kinds of position) found no difference. Two parts
of the fix were taken out, one at a time, and it then fails with its default
size:

| Taken out | What fails |
|---|---|
| the distance before the pointer (1 pixel instead) | line 18, Tamil: 116, not 113 |
| the first letter's side | line 27, 16 spaces before the first letter: 50, not 32 |

An early version gave up when its guess was past the end of the line (Arabic,
20 KB: still 38 s). That is why the test now clicks at nine places of seven
lines.

### Measurements

Processor time, release build, one line in the editor, word wrap off, on a
machine busy with other builds: differences up to about twice are noise. "Find"
is one call that finds the letter (`xy_to_position`), after End, in the middle
of the window.

| Text | Bytes | Find before, ms | Find after, ms |
|---|---|---|---|
| Latin | 80 | 0.9 | 0.2 |
| Latin | 2,000 | 539 | 4.9 |
| Latin | 16,000 | 40,642 | 40 |
| Latin | 20,000 | 79,569 | 45 |
| Arabic (laid out by us, unchanged) | 2,000 | 10 | 16 |
| Arabic (laid out by us, unchanged) | 16,000 | 97 | 125 |
| Arabic (over 16,384 bytes: FLTK) | 20,000 | 44,698 | 36 |
| Chinese | 2,000 | 142 | 0.8 |
| Chinese | 20,000 | 10,961 | 18 |
| JSON, highlighted | 16,000 | 22 | 17 |
| JSON, over 16 KB: no colours | 20,000 | 108,003 | 29 |
| tabs | 20,000 | 19 | 14 |

| Text | 200 KB, ms | 1 MB, ms | 5 MB, ms |
|---|---|---|---|
| Latin | 687 | 474 | 1,401 |
| Arabic | 444 | 724 | 1,146 |
| Chinese | 133 | 250 | 971 |
| JSON | 952 | 557 | 1,501 |
| tabs | 184 | 760 | not run |

*Before* was not run above 20 KB: at 100 times the time of 20 KB, one click in
200 KB of Latin text would take hours. At 1 MB and more most of the time is one
measurement of the whole line, which FLTK also did before.

*A click at the line's start* costs what it did: 5 to 11 ms in 20 KB.

**The window still draws the line after the click**, as before: 90 to 230 ms
for the two lines of 20 KB in this test, 2 to 7 s for 200 KB to 1 MB, 14 to 49 s for
5 MB. That is out of scope here, and it is now what a person waits for.

### On screen

- `long-line-click.sh`, light and dark, at sizes 16 and 18: 8 seconds after the
  click `master` still shows the cursor at the line's end; now it is where the
  click was.
- `ltr-nowrap.sh`, `ltr-unchanged.sh` and `rtl-nowrap.sh` against `master`: no
  pixel of the text differs. Five of the 32 shots differ in 10 to 14 pixels at
  the rounded corners of the editor's frame, as between two runs of one build
  (T0227).

## What stays as it was

- Drawing, wrapping, and one measurement of the whole line for each click.
- A line wider than 2 million pixels: its width, scrollbar and cursor are wrong
  beyond that, as before.
- The read-only viewer's pages were not measured.
- A right-to-left line of up to 16,384 bytes has the search of T0230.
