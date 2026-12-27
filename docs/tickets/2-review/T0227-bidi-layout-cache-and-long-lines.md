---
id: T0227
title: Cache the right-to-left layout per line and stay responsive on huge lines
status: review
created: 2026-12-27
severity: ~
area: ui
release: 1.0.0
depends-on: [T0226]
issue: 477
---

## Goal

The right-to-left layout is computed again at every draw, every cursor
move and every click, for the whole line. With normal lines that is not
noticeable. On a 10 MB line (a minified JSON, a log) with one Arabic word,
the spike's bidi calls alone took about 1.4 s each, so every keystroke
would freeze the editor. FerrisPad opens files up to 1.9 GiB, so this has
to be bounded before 1.0.0.

## In scope

- The layout of a line is kept between draw and cursor calls, and dropped
  when the text, the style, the font, the zoom or the width changes.
- Memory for the pieces follows the number of runs, not the number of
  bytes (the spike used about 40 bytes per byte of the line).
- A bound for huge lines: above it, either only the visible part is laid
  out or the line keeps FLTK's own drawing. Record the choice and the
  limit. It replaces T0226's temporary one.
- Left-to-right lines no longer pay the extra copy of the line that the
  spike added to each cursor move.

## Out of scope

- FLTK's own cost on huge lines, with no right-to-left text: unchanged.
- Any background work: the cache is filled only by a draw or an input.

## How to test

- A timing test (release, ignored by default) with a 10 MB line holding one
  Arabic word: time per draw, per cursor move and per click, plus peak
  memory. Run it before the change and record both:

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --release --test draw_timing_huge -- --ignored --nocapture' scripts/gates.sh
```

  It takes about ten minutes. `--test draw_timing_rtl` measures the lines up
  to 32 KB and a page of right-to-left text, in about a minute.

- Tests that the cache is not stale: edit in the line, undo, change the
  zoom, resize with word wrap on, recolour by the highlighter. After each
  one the cursor's x is the same as in a freshly opened window:

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test bidi_cache_ui --test bidi_hook_ui --test rtl_layout_ui' scripts/gates.sh
```

- By hand: open a file with that 10 MB line, type in the Arabic word and
  move the cursor. Expect no pause beyond the same line without Arabic.

## Acceptance criteria

- [x] Typing and moving on the 10 MB line costs no more than about the same
      line in Latin only on `master` (numbers in the ticket).
- [x] Peak extra memory does not grow with the line's bytes.
- [x] The staleness tests pass, each seen failing with the invalidation
      it covers removed. All but one: the screen's scale cannot fail on Linux
      (see below).
- [x] 0 % CPU when idle: nothing is scheduled.
- [x] A left-to-right file draws pixel-identically to `master`
      (`ltr-unchanged.sh`, `AE 0`), and no slower beyond noise
      (`tests/draw_timing.rs`, numbers in the ticket).
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork: `Fl_Text_Display_bidi.cxx`, `Fl_Text_Display.H`, `README.md`
- `Cargo.toml` (the rev), `Cargo.lock`, `THIRD-PARTY-NOTICES.md`,
  `scripts/notices/components.md`, `docs/guides/BUILD_GUIDE.md` (the tag)
- `tests/bidi_cache_ui.rs`, `tests/draw_timing_huge.rs` (new),
  `tests/bidi_hook_ui.rs`, `tests/draw_timing_rtl.rs`,
  `tests/support/draw_timing.rs`
- `docs/pr/scenarios/rtl-long.sh` and its fixture (new)

## Notes

- Size: L (S up to a day, M 2–4 days, L 1–2 weeks).
- Must land before 1.0.0: T0226 alone is not enough to release.
- Second part of T0224's ticket 2.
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

All the code is in the fork, in `src/Fl_Text_Display_bidi.cxx`; its head
explains the cache. FerrisPad pins the tag `1.5.24-ferrispad.5`, on the
fork's branch `T0227-bidi-layout-cache`. `services/bidi.rs` did not change.

**The key is the content.** Nothing tells the cache that something changed.
Each time FLTK asks for a line, the kept layout is compared with everything a
new one would be made from, and is used only if all of it is the same. So
there is no invalidation that could be forgotten. What is compared:

| Part of the key | Events it covers |
|---|---|
| the text of the whole logical line | typing, undo, another first letter that turns the line's direction, also for the parts of a wrapped line whose own text is the same |
| start and length of the visual line in it | a resize with word wrap, word wrap on or off |
| the style of each piece | colours from the highlighter |
| the font of each piece | another font, another style table |
| the size of each piece | zoom, font size |
| the distance between tab stops | the tab size, and zoom and font again |
| the paragraph's direction, with the text area's width when it is right to left | the direction, a resize |
| what measures the text, and its scale | the screen's scale |

A line that only moves, because something changed above it, keeps its layout.
The bidi hook itself is not in the key: setting a hook empties the cache.

**The cache is bounded:** 256 lines and 4 MB, for all text displays together,
the least recently used line out first. It keeps the answer "FLTK draws this
line" too: without that, each part of a wrapped Latin line with one Arabic
word asked the hook again at every draw. Only a draw, a click or a cursor
move fills it. Nothing is scheduled.

**The memory of a layout** is the line's text and 48 bytes per piece.

**Pieces out of view are not drawn**, in a line wider than the window.

**What T0226's last fix needs in the key: nothing more.** Tag
`1.5.24-ferrispad.4` measures a place inside a piece with parts of that
piece's own text, in the piece's font. Text, font and size are in the key.
These places are measured when they are asked for, and are not kept. This
ticket's commit sits on top of that tag.

**Places inside a piece are not kept.** Since that tag a place takes one to
four measurements. Keeping them would help only a click, which looks for its
letter from the piece's start: 12 ms in a 4 KB Arabic line without word wrap,
59 ms at 16 KB, under 1 ms with word wrap. The first click in a line would
cost the same, since it is what measures the places, and each edit drops them.
The price is 8 bytes per letter: about 16 KB for that 4 KB line, four times
its text. The other uses, a cursor move and a selection's edges, ask for few
places: 4 ms or less.

**There are two limits.** Above either one FLTK draws the line itself, as
before T0226.

- *Pieces in a row:* 128, plus one for each 8 bytes of the row
  (`BIDI_MAX_PIECES`). A row is the line itself without word wrap, or one of
  its parts with word wrap. A piece is a stretch of text in one direction and
  one colour. Measuring pieces is nearly all the cost of a layout, about 40 µs
  each here, so this is what bounds the work.
- *Bytes in the whole line:* 16384 (`BIDI_MAX_LINE`), instead of T0226's 4096.
  The hook works out the directions of the whole line, for each row that is
  laid out, so the pieces alone do not bound that part.

Ordinary prose is never cut off by the first limit. A Latin word in each
sentence makes four pieces per sentence. Even with sentences of only five
short words (43 bytes), a line just under 16384 bytes stays below it; a test
holds that line. Slopes of one piece for 32 and for 16 bytes were tried first
and cut such prose.

*What a reader sees above a limit.* The words still read in the right order,
because the system's text library orders each stretch FLTK draws. But the
cursor, a click and the selection are in the wrong place inside right-to-left
words, the bottom of letters from another font can be cut off, and in a
right-to-left paragraph the line starts at the left. All of that is as before
T0226. With word wrap on, a row of a normal window is too
short to reach the first limit, so only the 16384 bytes count: about 8000
Arabic letters in one paragraph. Without word wrap, a line that changes
direction at nearly every word reaches the first limit somewhere between 200
and 1000 bytes, and "a ب " repeated does so before 200 bytes.

**The extra copy of left-to-right lines** at each cursor move was already gone
with T0226. What is left is a look at the line's bytes, 16 KB at most each
way.

**The staleness tests** (`tests/bidi_cache_ui.rs`): after each event, the
place of the cursor at every character is compared with the place after the
cache was emptied. Each part of the key was taken out in turn, in a build of
its own, and the test then failed at these events:

| Taken out | Events that failed |
|---|---|
| the text | typing (with the lengths out too), one letter for another, undo, another first letter |
| the text outside the visual line | another first letter |
| the visual line's start and length | no word wrap |
| direction and width | right-to-left paragraphs, a resize there, back to the default |
| tab stops | tab distance |
| style | another style |
| font | the same style in another font |
| size | the same style in another size |

Not seen failing: the screen's scale. FLTK measures at scale 1 on Linux, so
it changes no width there. The font size alone does not fail either: it also
changes the tab stops, which are compared too.

The first CI run failed in this test, not in the code: DejaVu Sans Mono, CI's
font, gives all Arabic letters one width, so two of its events moved nothing.
They now use a vowel sign, which has no width, and a style with another font.
The test passes with that font and with this machine's, and the table above
is from a run after that, on the final tag.

**A random check, cache on against cache emptied before every question.**
`tests/rtl_random_ui.rs`, with 1500 lines and the seeds 1, 2 and 3, was run
twice each in a changed copy that is not in the repository. It wrote down
every answer (the x of a position, the position of a click) and also made four
random edits in each line, asking everything again after each one. All
5,593,125 answers were the same in both runs, and the test's own checks found
no problem.

`tests/bidi_hook_ui.rs` counts the calls to the hook: one per line however
often it is drawn, none for a line that moved, and the oldest of more than 256
lines is asked for again.

## Measurements

Release build, private X display, 1100x740 window (about 31 rows), on a
machine shared with other builds: differences under about 20 % are noise.

**A page of short lines** (`tests/draw_timing.rs`, `draw_timing_rtl.rs`), ms
per page, fastest round:

| Page | `master` | T0226 | T0227 |
|---|---|---|---|
| code, left to right | 9.04 | 8.20 | 8.15 |
| Chinese, left to right | 13.49 | 13.40 | 13.20 |
| right-to-left text | 9.46 | 35.5 | 5.20 |

**A page full of long mixed lines**, ms, layout off → on. "First" is the first
draw with an empty cache, "scroll" goes on by a page, "typing" is one letter
in one of the lines. Off is FLTK's own drawing, the same as before T0226.

| Text, bytes per line | Wrap | First | Again | Scroll | Typing |
|---|---|---|---|---|---|
| "a ب " repeated, 200 | no | 69 → 78 (limit) | 76 → 77 | 86 → 83 | 77 → 77 |
| "a ب " repeated, 200 | yes | 39 → 155 | 39 → 18 | 52 → 132 | 41 → 23 |
| "a ب " repeated, 4000 | no | 940 → 1387 (limit) | 1179 → 1291 | 1670 → 1497 | 1332 → 1408 |
| "a ب " repeated, 4000 | yes | 54 → 256 | 59 → 35 | 74 → 218 | 64 → 223 |
| "a ب " repeated, 16000 | yes | 38 → 162 | 40 → 26 | 49 → 161 | 41 → 166 |
| Arabic and Latin word by word, 200 | no | 21 → 44 | 22 → 9 | 23 → 21 | 22 → 11 |
| word by word, 1000 | no | 108 → 123 (limit) | 111 → 121 | 124 → 131 | 119 → 121 |
| word by word, 4000 | yes | 21 → 40 | 21 → 11 | 26 → 39 | 21 → 38 |
| prose, a Latin word per sentence, 200 | no | 10 → 9 | 10 → 3 | 12 → 5 | 10 → 4 |
| prose, 4000 | no | 200 → 139 | 212 → 17 | 246 → 56 | 232 → 24 |
| prose, 4000 | yes | 14 → 16 | 15 → 7 | 19 → 17 | 15 → 15 |
| prose, 16000 | no | 794 → 530 | 961 → 60 | 1067 → 525 | 918 → 75 |
| prose, 16000 | yes | 16 → 30 | 17 → 14 | 20 → 32 | 19 → 32 |

"(limit)": the lines are over the limit of pieces, both columns are FLTK's own
drawing. The worst step left is about 0.25 s, for a page of "a ب " wrapped.

**One line alone**, T0226 → T0227, ms:

| Line of 4 KB | Draw | Cursor move | Typing |
|---|---|---|---|
| Arabic | 8.2 → 1.2 | not compared | 9.6 → 2.2 |
| Arabic, wrapped | 39.8 → 5.9 | not compared | not compared |
| word by word | 191 → 23 (limit) | 22 → 1.1 | 239 → 28 |
| word by word, wrapped | 349 → 8.1 | not compared | 377 → 32 |
| Latin with one Arabic word, wrapped | 83 → 6.6 | not compared | not compared |

A click in the middle of an Arabic line without word wrap measures it letter
by letter: 12 ms at 4 KB, 59 ms at 16 KB.

**A 10 MB line** (`tests/draw_timing_huge.rs`), layout off / on in the same
build, two rounds each:

| Line | Wrap | Draw, s | Cursor move, s | Click, s | Typing, s | Peak memory |
|---|---|---|---|---|---|---|
| Latin only | no | 33.8, 31.9 / 32.1, 32.1 | 1.2 / 1.2 | 2.4 / 2.4 | 33.4 / 33.3 | +375 MB / +375 MB |
| one Arabic word | no | 34.9, 30.4 / 26.7, 51.4 | 1.4, 1.5 / 1.2, 1.5 | 2.9, 2.3 / 2.4, 5.0 | 33.5, 40.4 / 33.4, 35.2 | +272 MB / +272 MB |
| Latin only | yes | 7.1, 6.8 / 7.8, 6.2 | 0 / 0 | 0 / 0 | 9.2, 7.9 / 8.5, 6.7 | +0 / +0 |
| one Arabic word | yes | 4.5, 6.9 / 6.3, 7.0 | 0 / 0 | 0 / 0 | 5.3, 8.3 / 4.8, 8.4 | +0 / +0 |

The first measurement of a run peaks higher (507 and 399 MB), with the layout
off. The machine was busy during the rows with one Arabic word: the 51 s is
one of them. On or off makes no steady difference: the line is over the
limit, and what is left is FLTK's own time and memory.

**Pixels.** `ltr-unchanged.sh` and `editor.sh` against `master`: `AE 0` for
every shot. `rtl-today.sh`, `rtl-today-sans-arabic.sh`, `rtl-code.sh`,
`rtl-override.sh` and `rtl-signs.sh` against T0226: no difference in the text.
A few shots differ in 10 to 14 pixels, all at the rounded corners of the
editor's frame, which get a little darker each time the frame is drawn. Two
runs of T0226's own build differ in the same pixels.

## What stays as it was

- A line over one of the two limits keeps FLTK's own drawing, with the old
  wrong cursor.
- FLTK's own cost on a 10 MB line, also in Latin only: tens of seconds per
  draw without word wrap, seconds with it. Out of scope here.
- An edit lays its line out again from nothing, all of it.

## Not checked

- By hand, by the user: the 10 MB file and a long paragraph.
- Wayland, Windows and macOS on screen (CI builds and tests them).
