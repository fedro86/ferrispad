---
id: T0226
title: Lay out mixed right-to-left lines correctly: cursor, clicks, selection, one baseline
status: done
created: 2026-12-27
severity: ~
area: ui
release: 1.0.0
depends-on: [T0225]
issue: 471
---

## Goal

On a line with Arabic, Hebrew or Persian text, FerrisPad today draws the
cursor in the wrong place, a click lands on the wrong letter, and a
selection repeats or hides text (T0222 §1). The text itself is safe: only
its drawing is wrong. After this ticket, the cursor, clicks and selections
match the letters on screen, with each line in its own direction (from its
first strong letter), which is the user's choice for the default mode.

## In scope

- The spike's hook, made ready for production:
  `src/app/services/bidi.rs` with `unicode-bidi`, installed at startup. The
  bidi levels are resolved on the whole logical line, then each wrapped
  visual line is reordered (the spike resolved each visual line alone).
- One baseline for all the pieces of a line, and the spacing between them
  as one layout gives it (in the spike they sit at different heights).
- Each piece drawn inside an explicit override (RLO or LRO … PDF) instead
  of behind a mark, so text that holds override characters shows in the
  Unicode algorithm's order, and the cursor and selection match it.
- The C++ side treats the hook's runs as untrusted: they must be
  increasing, disjoint and inside the line, or the line falls back to
  FLTK's own drawing.
- A temporary byte limit above which a line keeps FLTK's own drawing, so
  that `master` never freezes on a huge line before T0227 removes the need.

## Out of scope

- Speed on long lines: T0227, which is merged right after this one. Right-aligned paragraphs and their shortcut:
  T0231. Left/Right by screen order: T0229.
- Checking how it looks on Windows (T0232) and macOS (T0233).
- Arabic letters cut at the bottom on Linux: T0234.

## How to test

### Regression test (red first)

A UI test from the spike's `tests/rtl_layout_ui.rs`, on the real main
window. In "مرحبا بالعالم" the cursor after the 3rd letter must be left of
the cursor at the line's start, and a click between two letters must land
between them:

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test rtl_layout_ui' scripts/gates.sh
```

- Before: it fails, the cursor moves right from the left margin. After: it
  passes.
- Unit tests of the runs in `bidi.rs`: Arabic, Hebrew, mixed, digits, a
  tab, brackets, RLO and LRO, a wrapped line whose neutral characters fall
  at the wrap point.
- Tests of the C++ layout through the C API, with bad runs (overlapping,
  out of range, unordered): the line falls back and nothing crashes.

### Shots

`compare.sh` against `master`, light and dark: `rtl-today.sh`,
`rtl-today-sans-arabic.sh`, and a new fixture line "left <RLO>WXYZ<PDF>
right". Look at the baseline of every mixed line, edge by edge. The changed
look needs the user's OK.

### By hand (a person at the keyboard)

1. `XDG_CONFIG_HOME=$(mktemp -d) nix develop -c cargo run -- docs/pr/scenarios/fixtures/rtl-mixed.txt`
2. Click between two letters of the Arabic word on line 2, type `x`:
   expect it exactly there.
3. Select across `FerrisPad` on line 3: expect no repeated word.
4. Once in a Wayland session, once in X11.

## Acceptance criteria

- [x] Cursor, clicks and selection match the letters on every line of
      `rtl-mixed.txt`.
- [x] All pieces of a line share one baseline.
- [x] Overrides show as the algorithm says ("left ZYXW right"), and the
      selection highlights the letters it holds.
- [x] Bad runs from the hook never crash or write out of bounds.
- [x] A left-to-right file draws pixel-identically to `master`
      (`ltr-unchanged.sh`, `AE 0`), and no slower beyond noise
      (`tests/draw_timing.rs`, numbers below).
- [x] The red test failed before the fix.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.
- [ ] By hand, by the user: X11 and Wayland; the changed look.

## Affected files

- The fork: `Fl_Text_Display.cxx`, `Fl_Text_Display.H`, the cfltk bindings
- `src/app/services/bidi.rs` (new), `src/app/services/mod.rs`,
  `src/ui/editor_container.rs`
- `Cargo.toml` (`unicode-bidi`, the rev), `THIRD-PARTY-NOTICES.md`
- `tests/rtl_layout_ui.rs`, `tests/bidi_hook_ui.rs`, `tests/rtl_random_ui.rs`,
  `tests/draw_timing_rtl.rs`,
  `docs/pr/scenarios/`

## Notes

- Size: L (S up to a day, M 2–4 days, L 1–2 weeks).
- This is the first of three parts of T0224's ticket 2: T0226 (correct),
  T0227 (fast), T0228 (visible control characters).
- The override defect was only in the spike, never in a release; the user
  confirmed on 2026-12-27 that it is a normal bug.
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

**Where the code is.** The layout is one new file in the fork,
`src/Fl_Text_Display_bidi.cxx`; its head explains how it works. Everything
one layout knows is in one struct, `Bidi_Line`, which T0227 can keep.
FLTK's own files only call into it. FerrisPad pins the fork's tag
`1.5.24-ferrispad.4` (`44015905`), on its branch `T0226-bidi-layout`. The
tags `.2` and `.3` are earlier steps of this ticket.

**The levels.** `services/bidi.rs` gives C++ the level runs of the visual
line, in logical order. They are resolved on the whole logical line. The
hook is installed in `EditorContainer::new`, not in `main.rs`, so the UI
tests run with it too.

**The runs are checked in C++** before use: in order, no gap, no overlap,
inside the line, on character boundaries, a level that exists, no more
runs than bytes, the same count when asked twice. Otherwise FLTK draws the
line as before. A Rust panic is caught before it reaches C++.

**The override.** Each piece is drawn between LRO or RLO and PDF. The
invisible controls of the text itself are left out of the drawn copy: they
have already done their work in the levels.

**One baseline.** Pango puts the baseline of a fallback font higher or
lower than the main font's. `draw_on_baseline()`, new in FLTK's graphics
driver, moves the text by that difference, and by nothing for text in the
main font. Only Linux's Cairo driver needs it.

**The spacing.** A space takes the font of its neighbors (Pango), so alone
it had another width. Its width is now what the text around it gets wider
by when the space is there. The words of each fixture line stay where
`master` puts them.

**A place inside a piece** (from the review). The place of a letter was the
width of the text before it, measured by itself. With an Arabic font that
has the ASCII signs too, such as Vazirmatn, "// " alone has another width
than "// " before an Arabic word: the cursor was wrong by about 10
pixels, and two letters of a selected word stayed uncoloured. Pieces are cut
as before. `bidi_advance()` now measures a place in the fonts of the whole
piece:

- after the piece's first letter: the text from the piece's start, because
  a sign takes the font of the letters before it;
- before the first letter (only signs so far): the text up to and with that
  letter, less the same text without the first signs;
- at a space: what the text around it gets wider by when the space is
  there, because a space can take the font of either side;
- never between a letter and its marks, so that a joined letter keeps its
  shape. A bidi control inside a word does not cut it either.

This assumes that a sign takes the font of the letters before it, or, at
the start of a piece, of the first letter after it. Pango does so on Linux,
where it was run with six font set-ups. For Windows and macOS it was only
read in the code, not run: a platform that chooses the font of a sign in
another way can still put the cursor some pixels off there (T0232, T0233).

**The leftmost pixel** of a right-to-left run gave the byte after the run to
`xy_to_position()` for a character. It now gives the run's last letter.

**Which lines.** Only a line with a character of a right-to-left script, or
with RLM, RLE, RLO or RLI, gets to the hook. A first version let in every
byte of 0xD6 or more, and Chinese and Japanese lines cost about 3 % more
to draw: hence the tag `.3`.

**The temporary limit** is 4096 bytes (`BIDI_MAX_LINE`), for the whole
logical line, and it is per line. Arabic and Latin word by word takes 0.2 to
0.3 s to draw just under it. The worst line found, "a ب " repeated, takes
1.0 s, about 5 times more, and a page full of such lines 20 s. So this PR
does not go to `master` alone: **#474 and T0227's PR are merged one right
after the other.**

**The red test**, on T0225's code:

```
tests/rtl_layout_ui.rs:51:5:
the cursor after the 3rd letter (71) must be left of the line's start (45)
```

With the lines of `rtl-signs.txt` in the fixtures, before the fix above
(tag `.3`), in `scripts/gates.sh`:

```
tests/rtl_layout_ui.rs:123:21:
// تعليق بالعربية at [3, 5]: 121 then 128 in a right-to-left run
```

The baseline check fails too with the shift taken out: "the Hebrew letters
end at row 13, the Latin ones at 17".

**The random check** (`tests/rtl_random_ui.rs`) builds lines of Arabic,
Hebrew, Latin, Greek, Japanese, digits, signs, marks, tabs and bidi
controls, whole and wrapped. In each run the cursor's x only goes one way, a
click on a letter gives that letter, a click where the cursor stands leaves
it there, a run's letters add up to the width of the drawn text, and a
space's place holds no ink. The gates run 150 lines.
`FERRISPAD_RANDOM_LINES` and `FERRISPAD_RANDOM_SEED` ask for others.

- Before the fix, 400 lines gave about 770 problems. After it: none in 3000
  lines with this machine's fonts (two seeds), and none in 600 lines with each
  of Noto Naskh, Noto Sans Arabic, Droid Kufi, PakType Naskh and Vazirmatn
  as the main font.
- Cursor and click are still not inverse at the edges of a run: 685 positions
  in 1500 lines, all where two directions, or a tab, meet. There one place
  on screen belongs to two positions, or one position has two places, and
  the cursor shows one of them (T0229). In the reviewer's own count, which
  leaves most edges out, 628 became 5, all of them at such an edge.

**Other tests from the review.** The colour behind each pixel of a selection
against the letter there; a PDF character in the drawn copy; the CR of a
CRLF line. Each fails when its code is taken out.

**Two spaces in a row**, between two Arabic words and between "//" and a
word: each takes half of the empty place between the ink on its two sides,
on screen, for the cursor, a click and a selection of one of them. It
passes on the tag `.4`, with this machine's fonts and with the five Arabic
fonts above. It fails when all the spaces around the cursor are counted as
before it, which no test noticed until then.

**The right-to-left paragraph** (`bidi::set_paragraph_rtl`) works and is
tested, but nothing in the app sets it (T0231).

## Measurements

Release build (`tests/draw_timing.rs`), private Xvfb, 7 rounds of 200
pages. Times on this shared machine vary by more than any difference, so
`master` and the branch ran side by side, each on its own core, and `perf
stat` counted the program's own instructions too:

| File | | `master` | branch |
|------|---|------:|------:|
| code (`ltr-code`) | fastest round, per page | 9.93 ms | 10.00 ms |
| | instructions, whole run | 96.0 G | 96.5 G (+0.5 %) |
| Chinese, Japanese, Greek (`ltr-cjk`) | fastest round, per page | 14.35 ms | 14.45 ms |
| | instructions, whole run | 163.9 G | 165.2 G (+0.8 %) |

- **Right-to-left text is about 3.7 times slower than on `master`:** 31 ms
  against 8.4 ms for a page full of it
  (medians of two runs each, in turns). FLTK measures every visible line
  again at each redraw, and each measure lays the line out from nothing.
  T0227's cache is for this.
- **Long lines** (ms, no word wrap):

| Text | Bytes | Draw | Cursor | Click |
|------|------:|-----:|-------:|------:|
| Latin, one Arabic word | 4009 | 8.0 | 1.1 | 1.5 |
| Arabic | 4005 | 7.2 | 0.9 | 11.9 |
| Arabic and Latin, word by word | 3999 | 198 | 24 | 23 |
| the same, wrapped | 3999 | 271 | 0.8 | 0.8 |
| Arabic and Latin, letter by letter ("a ب ") | 4009 | 999 | 124 | 124 |
| the same, over the limit (FLTK's drawing) | 8003 | 40 | 1.8 | 4.6 |

- **A page full of "a ب " lines**, one draw: 0.9 s with lines of 204 bytes,
  5.1 s with 1004, 20 s with 3904.
- **After the review's fix**, a page of right-to-left text costs what it did
  (27 ms in this run). A click in a long Arabic line went from 7 to 12 ms.
- **Screenshots:** `compare.sh`, `master` `463c7bff` against this branch,
  font 18, light and dark. The 12 left-to-right pairs (`ltr-unchanged.sh`,
  `editor.sh`) give AE 0, again on the tag `.4`. `rtl-signs.sh` shows the
  lines with signs, with Vazirmatn.
- **Gates:** 1340 passed, 0 failed, no warning.

## What stays as it was

- A line over 4096 bytes, and a file whose only line ends are CR, keep
  FLTK's own drawing, with the old wrong cursor.
- A line with Persian digits and no right-to-left letter is on FLTK's path
  too. Its digits still sit low (line 4 of `rtl-code.rs`).
- A selection over a line's end colours the empty space on the right, in
  right-to-left lines too: FLTK's convention.
- Where two directions meet, one text position has two places on screen.
  The cursor shows one of them (T0229).

## Known limits

Found in the review, all in the place of the cursor inside a word; the text
itself is drawn right.

- **A zero-width joiner (U+200D) next to a space** is taken out together
  with the spaces when their width is measured, so the letter before it is
  measured in another form. "ه", U+200D, space, the usual sign for a Hijri
  year, is 4 to 5 pixels off. To be fixed in a later change of the fork
  (T0228 or T0234).
- **"الله"**: the place before its last letter is 2 to 7 pixels off, by font
  and size, and so is the edge of a selection there.
- **Lam-alef in the font PakType Naskh**: the place between the two letters
  is 9 pixels off at size 16. Only inside that pair.

## Not checked

- Wayland, Windows and macOS on screen (CI builds and tests them).

## Approved (2026-12-28)

The user approved the PR, with the changed look, and its merge. A check by
hand on Wayland was not reported: it stays open in the list above.
