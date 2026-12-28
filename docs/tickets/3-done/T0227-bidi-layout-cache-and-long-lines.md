---
id: T0227
title: Cache the right-to-left layout per line and stay responsive on huge lines
status: done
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
FERRISPAD_GATES_CMD='nix develop -c cargo test --test bidi_cache_ui --test bidi_cache_random_ui --test bidi_hook_ui --test rtl_layout_ui' scripts/gates.sh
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

- `src/app/services/bidi.rs`, `src/app/state.rs` (a closed tab)
- The fork: `Fl_Text_Display_bidi.cxx`, `Fl_Text_Display.H`, `README.md`
- `Cargo.toml` (the rev), `Cargo.lock`, `THIRD-PARTY-NOTICES.md`,
  `scripts/notices/components.md`, `docs/guides/BUILD_GUIDE.md` (the tag)
- `tests/bidi_cache_ui.rs`, `tests/bidi_cache_random_ui.rs`,
  `tests/draw_timing_huge.rs` (new), `tests/bidi_hook_ui.rs`,
  `tests/rtl_layout_ui.rs`, `tests/draw_timing_rtl.rs`,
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
explains the cache. FerrisPad pins the tag `1.5.24-ferrispad.10`, on the
fork's branch `T0227-bidi-layout-cache`. In FerrisPad itself, closing a tab
gives the cache back (below). `.10` changes no layout and no limit of `.8`, on
which the measurements below were made.

**The key is the content.** Nothing tells the cache that something changed.
Each time FLTK asks for a line, the kept layout is compared with what a new
one would be made from, and is used only if all of it is the same. That is as
good as the list of what is compared:

| Part of the key | Events it covers |
|---|---|
| the text of the whole logical line | typing, undo, another first letter that turns the line's direction, also for the parts of a wrapped line whose own text is the same |
| start and length of the visual line in it | a resize with word wrap, word wrap on or off |
| the style of each piece | colours from the highlighter |
| the font of each piece, by its number | another font, another style table |
| the size of each piece | zoom, font size |
| the distance between tab stops | the tab size, and zoom and font again |
| the paragraph's direction, with the text area's width when it is right to left | the direction, a resize |
| what measures the text, and its scale | the screen's scale |

A line that only moves, because something changed above it, keeps its layout.

*What the key does not see.* The bidi hook: setting a hook empties the cache,
and the hook may use nothing but its arguments. Another font given to a number
that is in use (`Fl::set_font()`): nothing in FerrisPad's
source does that. Another graphics driver at the same address: it would need the same
scale too.

*The direction is a field of its own* since tag `.10`. Before, the key held
only the width, with -1 for "not right to left", and a display 9 or 10 pixels
wide has a text area of width -1. Its layout was then used for a
left-to-right display with the same text (x -13 instead of 41). Nothing in the
app sets right-to-left paragraphs yet, so it could not be seen.

*A line that could not be laid out for lack of memory* is not kept, also since
`.10`: FLTK draws it this once, and it is asked for again.

**The answer "FLTK draws this line" is kept too, and is compared with less:**
the text, and the key without the pieces. That is enough only because the
styles have no part in the answer. In the first version (tag
`1.5.24-ferrispad.5`) they had one: the limit counted pieces, which are also cut at
styles. So a highlighted line of 1.1 to 1.5 KB, over the limit without word
wrap, stayed on FLTK's drawing when the highlighting was turned off: 48 to 60
of its first 60 cursor places were wrong. The review of PR #480 found it. Now
the limit counts the changes of direction, which come from the text alone, and
the source of that error is gone.

**The cache is bounded:** 256 lines and 16 MB, for all text displays together,
the least recently used line out first. Without the answer "FLTK draws this
line", each part of a wrapped Latin line with one Arabic word asked the hook
again at every draw. Only a draw, a click or a cursor move fills the cache.
Nothing is scheduled.

It was 4 MB at first. A page that does not fit is laid out several times for
each draw, and a page of highlighted source in lines of 16 KB no longer fits:
each redraw took 5.6 s, against 1.4 s for FLTK's own drawing. With 16 MB it
takes 0.08 s. A line of 100 letters takes less than 1 KB, so 256 of them stay
far below either number; only long lines on screen use more.

**Closing a tab gives it all back**, the last tab too: `close_tab()` calls
`bidi::free_layouts()`, which sets the hook again, before the heap is trimmed.
Until then a closed file's layouts, with a copy of its text, stayed until other
lines pushed them out. The price is one new layout of the lines still on
screen.

**The memory of a layout** is the line's text and 32 bytes per piece.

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

- *Changes of direction in a row:* 128, plus one for each 4 bytes of the row
  (`BIDI_MAX_RUNS`). A row is the line itself without word wrap, or one of
  its parts with word wrap. The stretches of one direction (runs) are counted,
  not the cuts at colours: FLTK's own drawing makes those too.
- *Bytes in the whole line:* 16384 (`BIDI_MAX_LINE`), instead of T0226's 4096.
  The hook works out the directions of the whole line, for each row that is
  laid out, so the first limit does not bound that part.

*What is over the first limit, without word wrap.* Text that changes direction
at nearly every letter: "a ب " repeated, from about 850 bytes on. A list of
one-letter words, `("ب", 1), `, from about 2500 bytes on. Not over it, at any
length up to 16384 bytes:

- Arabic and Latin word by word, "كلمة word ": two changes in 14 bytes;
- prose with a Latin word in each sentence of five short words: two in 43
  bytes;
- highlighted JSON, Python and Rust with short Arabic strings, such as
  `"مدينة": 12, `, two in 18 bytes, or `("محمد", 42), `, three in 18.

Tests hold lines of the last two kinds, and "a ب ".

*With word wrap on* (the default), a row would need more than 128 changes of
direction. A row of a 1100 pixel window has about 100 letters, so only the
16384 bytes count there: about 8000 Arabic letters in one paragraph. Only a row
of more than about 200 letters that changes direction at each one is over it.

The first version's limit, 128 pieces plus one for each 8 bytes, left
highlighted source of 1.1 to 1.5 KB on FLTK's drawing without word wrap.

*What a reader sees above a limit.* The words still read in the right order,
because the system's text library orders each stretch FLTK draws. But the
cursor, a click and the selection are in the wrong place inside right-to-left
words, the bottom of letters from another font can be cut off, and in a
right-to-left paragraph the line starts at the left. All of that is as before
T0226.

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
is from a run after that, on the tag `1.5.24-ferrispad.5`. The key has not changed
since.

**After the review**, red first, on the tag `1.5.24-ferrispad.5`:

| Test | On `.5` |
|---|---|
| highlighted JSON, Python and Rust lines of 1.5 KB are laid out (`bidi_cache_ui`) | red: `a.json, highlighted`, the cursor goes the wrong way |
| the same lines, highlighting off: as a new layout (the assert above taken out) | red: JSON 699 of 700 places old, Python 693 of 700; Rust is over the limit in both styles |
| the same lines, highlighting on again | green: a kept layout is compared with the styles |
| a random session, cache kept and emptied (`bidi_cache_random_ui`) | red: 35 of 4900 answers old |
| more lines than fit in the cache's bytes (`bidi_hook_ui`) | red: that line is over `.5`'s limit |

All green on `.8`. Then parts of `.8` were taken out, one at a time:

| Taken out | What fails |
|---|---|
| the limit in bytes | `bidi_hook_ui`: "the first ones are not" |
| least recently used (first in, first out instead) | `bidi_hook_ui`: "the one used last is kept" |
| the limit on changes of direction | `rtl_layout_ui`: "FLTK's own path" |
| counting changes (pieces again) | `bidi_cache_ui`; 140 of 4900 random answers |
| text, row, direction and width, tab stops, style, font, size | the random session, each one (1 to 644 answers) |

**The random session** (`tests/bidi_cache_random_ui.rs`, in the gates): two
editors take turns. Between the questions come edits, undo, styles that change
down to every letter, four style tables, widths, word wrap, tab stops, the
paragraph's direction and scrolling. The answers are cursor places, clicks and the drawn pixels, once
with the cache kept and once emptied before every question. The gates run 100
steps. Three longer runs (seeds 1, 2 and 3, 1200 steps, 176,400 answers): no
difference. The review's own check of the main window also finds none now. On
`.10`, seed 4 with 1200 steps: 58,800 answers, no difference.

**After the second review**, red first, on the tag `1.5.24-ferrispad.8`:

| Test | On `.8` |
|---|---|
| closing one of two tabs, then the last one, frees the layouts of a page of 20 lines of 15,000 tabs, 0.5 MB each (`bidi_cache_ui`) | red: 0.6 MB freed, the text alone |
| a right-to-left display 0 to 39 pixels wide and a left-to-right one, same text (`bidi_hook_ui`) | red: at 9 pixels, x -13 instead of 41 |
| no memory for the pieces once, then asked again (`bidi_hook_ui`) | red: the hook is not asked again |
| the last sentence of a 15 KB line, letter by letter, as when it stands alone (`rtl_layout_ui`) | green; red with piece starts wrapped at 4096 |
| a list with three changes of direction in 18 bytes, 4500 bytes long (`rtl_layout_ui`) | green; red with a limit of one for each 8 bytes |

All green on `.10`. The first one is also red when only the last tab keeps its
layouts. Not tested: no memory for the runs, the other place that sets the same
flag.

**An earlier random check changed only the text.** It did not find the error
above, because it changed no styles.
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

**A page full of long lines**, ms, layout off → on, on the tag
`1.5.24-ferrispad.8`. "First" is the first draw with an empty cache, "scroll"
goes on by a page, "typing" is one letter in one of the lines. Off is FLTK's
own drawing, the same as before T0226.

| Text, bytes per line | Wrap | First | Again | Scroll | Typing |
|---|---|---|---|---|---|
| "a ب " repeated, 200 | no | 42 → 172 | 43 → 17 | 47 → 70 | 43 → 23 |
| "a ب " repeated, 200 | yes | 25 → 101 | 25 → 13 | 33 → 100 | 27 → 19 |
| "a ب " repeated, 1000 | no | 219 → 257 (limit) | 251 → 268 | 279 → 292 | 258 → 267 |
| "a ب " repeated, 4000 | no | 951 → 1842 (limit) | 1016 → 1838 | 1169 → 1276 | 1704 → 1013 |
| "a ب " repeated, 4000 | yes | 29 → 127 | 29 → 18 | 37 → 128 | 32 → 148 |
| just under the limit, a style per letter, 1000 | no | 88 → 119 | 91 → 23 | 94 → 51 | 168 → 65 |
| just under the limit, a style per letter, 4000 | no | 364 → 413 | 415 → 44 | 405 → 155 | 625 → 240 |
| just under the limit, a style per letter, 16000 | no | 1687 → 1876 | 1698 → 135 | 1858 → 1843 | 2694 → 1771 |
| word by word, 1000 | no | 106 → 211 | 105 → 16 | 123 → 85 | 124 → 24 |
| word by word, 4000 | no | 517 → 922 | 560 → 33 | 628 → 906 | 554 → 65 |
| word by word, 4000 | yes | 20 → 45 | 21 → 13 | 27 → 46 | 23 → 44 |
| word by word, 16000 | no | 2120 → 3449 | 2229 → 91 | 2454 → 3389 | 2142 → 237 |
| highlighted JSON, 1500 | no | 199 → 81 | 240 → 19 | 287 → 35 | 306 → 19 |
| highlighted Python, 1500 | no | 203 → 86 | 240 → 20 | 256 → 43 | 241 → 23 |
| highlighted Rust, 1500 | no | 199 → 70 | 226 → 15 | 258 → 30 | 236 → 16 |
| highlighted JSON, 4000 | no | 555 → 153 | 805 → 25 | 1088 → 67 | 624 → 32 |
| highlighted Python, 4000 | no | 736 → 333 | 774 → 56 | 878 → 123 | 784 → 47 |
| highlighted Python, 4000 | yes | 32 → 26 | 32 → 14 | 42 → 26 | 33 → 26 |
| highlighted Python, 16000 | no | 1267 → 1199 | 1582 → 79 | 1579 → 1192 | 1601 → 122 |
| prose, a Latin word per sentence, 4000 | no | 205 → 138 | 218 → 19 | 268 → 70 | 240 → 23 |
| prose, 4000 | yes | 12 → 14 | 12 → 6 | 16 → 16 | 13 → 13 |
| prose, 16000 | no | 870 → 528 | 1209 → 59 | 1346 → 648 | 925 → 100 |
| prose, 16000 | yes | 28 → 44 | 26 → 20 | 31 → 46 | 28 → 45 |

"(limit)": over the limit on changes of direction, both columns are FLTK's own
drawing, so their difference is the noise of a busy machine.

- *Highlighted source* costs less than FLTK's own drawing already at the first
  draw, and 10 to 30 times less after that, without word wrap.
- *Just under the limit, with another style at each letter:* the first draw
  costs 1.1 to 1.4 times FLTK's own, each later one a quarter to a tenth.
- *The dearest first draw below the limit* is Arabic and Latin word by word:
  about twice FLTK's own at 4000 bytes, once per page of lines (2.6 times in
  another run). With "a ب " in short lines or wrapped it is about four times,
  0.1 to 0.2 s. Without the limit, "a ب " with a style per letter took 2.1 s
  against 0.4 s at 1500 bytes.

**One line alone**, T0226 → T0227, ms, on the tag `1.5.24-ferrispad.5`:

| Line of 4 KB | Draw | Cursor move | Typing |
|---|---|---|---|
| Arabic | 8.2 → 1.2 | not compared | 9.6 → 2.2 |
| Arabic, wrapped | 39.8 → 5.9 | not compared | not compared |
| word by word | 191 → 23 (limit) | 22 → 1.1 | 239 → 28 |
| word by word, wrapped | 349 → 8.1 | not compared | 377 → 32 |
| Latin with one Arabic word, wrapped | 83 → 6.6 | not compared | not compared |

On `.8` the word by word line is laid out: 2.7 ms per draw, 19 ms per typed
letter. (An Arabic line on `.8`: 2.3 and 2.4 ms.)

A click in the middle of an Arabic line without word wrap measures it letter
by letter: 12 ms at 4 KB, 59 ms at 16 KB.

**A 10 MB line** (`tests/draw_timing_huge.rs`, before the last two tags; it is
over the limit in bytes, which they do not change), layout off / on in the same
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

**Pixels.** On `.8`, and again on `.10`, `ltr-unchanged.sh` against `master` and `rtl-code.sh` against
T0226: `AE 0` for every shot. The other scenarios were compared on `.5`. `ltr-unchanged.sh` and `editor.sh` against `master`: `AE 0` for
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

## Approved (2026-12-28)

The user approved the PR, with the look of long lines, and its merge.
