---
id: T0234
title: Show Arabic and Persian letters whole on Linux
status: review
created: 2026-12-27
severity: ~
area: ui
release: 1.0.0
depends-on: [T0226]
issue: 485
---

## Goal

On Linux, Arabic and Persian letters are drawn too low in the editor and
cut by the next line. With Fedora's Noto Sans Arabic the dots under the
letters disappear, which changes which letter it is (ب). Where the system
falls back to Noto Nastaliq Urdu, almost nothing of the line shows. Hebrew,
Windows and macOS are not affected (T0222 §1).

## In scope

- Find which it is, and record it: the letters placed by the taller
  fallback font's own ascent, a line height that only knows the main font,
  or both.
- Letters of a fallback font sit on the line's baseline and show whole,
  with the default editor font and size.
- What to do with a very tall font such as Noto Nastaliq Urdu: prefer
  another installed Arabic font, or make the line taller.
- Line heights stay the same in files with no such letters.

## Out of scope

- Shipping an Arabic font with FerrisPad.
- A different height for each line.

## How to test

### Regression test (red first)

A UI test that draws one Arabic line and the empty line under it, and looks
at the pixels: a letter with a dot below (ب) must have it, and nothing may
be cut at the line's edge.

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test arabic_rows_ui -- --nocapture' scripts/gates.sh
```

- Before: it fails, two or three rows of the letters are missing. After: it
  passes, and prints the row heights for each font. It is a test file of its
  own, so it does not meet T0229's changes in `rtl_layout_ui.rs`.
- The test starts itself again for each font, and says which ones the machine
  does not have ("T0234: no Vazirmatn on this machine, not checked with it").
- Shots, light and dark, with `compare.sh --before origin/ticket/T0230`:
  `arabic-rows.sh` and `rtl-today.sh` at sizes 12, 18 and 32,
  `rtl-today-sans-arabic.sh`, `arabic-marks.sh`, `arabic-nastaliq.sh`,
  `arabic-diff.sh` and `fallback-fonts.sh` at 18.
- By hand: open `docs/pr/scenarios/fixtures/arabic-dots.txt`. Its first two
  lines name the dots: one under the letter after "one dot below:", two after
  "two:", three after "three:". Then `rtl-mixed.txt`, lines 2 and 3.

## Acceptance criteria

- [x] Arabic and Persian lines show whole at the default size, with both
      font setups.
- [x] Files without these letters have the same line height and the same
      pixels as before.
- [x] The red test failed before the fix.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork: `Fl_Text_Display_arabic.cxx` (new), `Fl_Text_Display.cxx` and
  `.H`, `Fl_Graphics_Driver.cxx` and `.H`, `Fl_Cairo_Graphics_Driver.cxx` and
  `.H`, `cfl_text.cpp` and `.h`, `src/text.rs`, `build/source.rs`
- `src/app/services/bidi.rs`, `src/ui/split_panel.rs`
- `tests/arabic_rows_ui.rs` (new), scenarios and fixtures in
  `docs/pr/scenarios/`

## Notes

- Size: S–M (S up to a day, M 2–4 days, L 1–2 weeks).
- T0222's follow-up, in 1.0.0 by the user's decision of 2026-12-20. It
  comes after T0226, which changes how the pieces of a line are placed and
  may fix part of it.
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

### The cause: both

1. **Where the letters stand.** FLTK put a text's top where the main font's
   top is. A fallback font with a taller ascent came out lower. T0226's
   `draw_on_baseline()` already fixed this on lines that are laid out.
2. **The height of the rows.** A row is as high as the main font needs. The
   letters' dots reach lower than that also when they stand on the baseline.
   This is what still cut them after T0226.

How far too low the letters stood on `master`, in pixels:

| Main font | Arabic from | 12 | 16 | 18 | 32 |
|---|---|---|---|---|---|
| Noto Sans Mono | Noto Sans Arabic | 4 | 4 | 5 | 9 |
| Noto Sans Mono | Vazirmatn | 0 | −1 | −1 | −2 |
| Liberation Mono | Vazirmatn | 3 | 3 | 4 | 6 |
| JetBrainsMono Nerd Font | Vazirmatn | – | 0 | – | 0 |

What FLTK takes for a row (ascent / descent / height):

| Main font | 12 | 16 | 18 | 32 |
|---|---|---|---|---|
| Noto Sans Mono (the default here) | 13/4/17 | 18/5/22 | 20/6/25 | 35/10/44 |
| Liberation Mono | 10/4/14 | 14/5/19 | 15/6/21 | 27/10/37 |
| JetBrainsMono Nerd Font | – | 17/5/22 | – | 33/10/43 |

At size 16 the fallback fonts ask for (ascent/descent): Noto Sans Arabic
22/12, Vazirmatn 17/9, Noto Naskh Arabic 18/11, Droid Arabic Kufi 21/10, Noto
Nastaliq Urdu 31/10. The ink of ي reaches 7 to 9 px below the baseline, and
the row has 5. So on the right baseline 2 px are still cut at size 12, 2–3 at
16, 1–3 at 18 and 3–5 at 32. Vowel marks are cut at the top too.

**Which driver.** FerrisPad's Linux build draws text with Pango and Cairo,
both on X11 (`Fl_X11_Cairo_Graphics_Driver`) and on Wayland
(`Fl_Wayland_Graphics_Driver`). They share the code changed here. FLTK's
older Xft drawing is not used. X11 was seen. Wayland was only read: there
FLTK does not clip a row, and the next row's background covers what reaches
into it. The builds on this host have no Wayland.

### The cure

- A text display whose buffer holds an Arabic letter gets higher rows, all of
  them alike. The room is what the ink of some words needs, above and below:
  low letters, high ones and long words. It is measured once per font and
  size. A buffer with vowel marks gets more.
- In such a display all text stands on one baseline, also where FLTK draws the
  line by itself. The line numbers stay next to the text.
- A buffer without Arabic letters keeps its rows and its pixels, whatever other
  tab is open. Deleting the last letter brings the rows back.
- The two sides of a diff scroll together by lines, so they have the same rows
  when one of them has Arabic letters (`same_rows_as()`).
- Windows and macOS: the search for letters is compiled only with Pango, and
  the other drivers ask for no room.

Row heights in pixels, without letters / with letters / with vowel marks:

| Arabic from | 12 | 16 | 18 | 32 |
|---|---|---|---|---|
| Vazirmatn (this host's own choice) | 17/20/28 | 22/27/35 | 25/30/40 | 44/51/66 |
| Noto Sans Arabic | 17/20/30 | 22/26/38 | 25/29/42 | 44/50/71 |
| Noto Naskh Arabic | 17/21/27 | 22/27/34 | 25/30/38 | 44/51/64 |
| Droid Arabic Kufi | 17/20/31 | 22/26/39 | 25/29/43 | 44/50/74 |
| Noto Nastaliq Urdu | – | 22/49/55 | – | 44/96/107 |

**Noto Nastaliq Urdu** draws a word like stairs, so its rows are about twice
as high. It is the most careful choice: the text is whole, in the font the
system chose. What else could be done, for the user to choose from:

- take another installed Arabic font: the rows stay lower, but it needs
  FerrisPad's own font rules, which also overrule a reader of Urdu who wants
  Nastaliq;
- give rows the height the font asks for: 34 px with Noto Sans Arabic at 16
  instead of 26, and long words in Nastaliq are still cut;
- let letters reach into the rows next to them: rows stay as they are, but
  every page has to be drawn in two passes;
- no extra room for vowel marks: lower rows, and the marks are cut.

**Other scripts.** Chinese, Japanese and Korean stand 1 px low (3 at size 32)
and are not cut with the default font; Hindi 2–6 px high, emoji 1–5 px high,
Thai right. In a file without Arabic letters that stays as it was, pixel by
pixel. In a file with some they now stand on the line's baseline.

**Known limit.** Some rare letters of other languages reach further than the
words that are measured, by 1–5 px (7 in Nastaliq): U+0672, U+068B, U+0695,
U+069D, U+06AD, U+06B1, U+06B4 to U+06B9, U+06D0, U+06D1. All letters of
Arabic, Persian and common Urdu fit: checked one by one, in their four forms,
with 6 fonts and 4 sizes.

### Functions of the fork that changed

- New file `Fl_Text_Display_arabic.cxx`: `arabic_letters`, `arabic_modified`,
  `arabic_rows`, `same_rows_as` and helpers.
- `Fl_Text_Display.cxx`, one to three lines each: the constructor and the
  destructor, `buffer()`, `recalc_display`, `buffer_modified_cb`,
  `draw_string`, `draw_line_numbers`.
- `arabic_ink()` in `Fl_Graphics_Driver` and `Fl_Cairo_Graphics_Driver`.
- Nothing in `Fl_Text_Display_bidi.cxx` or `Fl_Text_Editor.cxx`.

FerrisPad pins the fork's tag `1.5.24-ferrispad.17` (`15d51728`), on its branch
`T0234-fallback-font-baseline`.

### The red test

On T0230's code, before the change:

```
assertion `left == right` failed: the system's own choice, size 12: rows of ink of "ي إلي" in the editor, and drawn free
  left: 11
 right: 14
```

**Each part was taken out once**, in a build of its own, and the test failed:
the room below, the extra pixel, the room for vowel marks, the search after a
deleted letter, the text on both sides of the buffer's gap, the same rows in
both panes of the split view. Without the baseline on lines that FLTK draws by
itself it still passed. It now has such a line, over T0227's limit, and fails:
`left: 15, right: 18`. The place of the line numbers has no test, only shots.

**Where it runs.** This Fedora host has Noto Sans Arabic, Vazirmatn, Noto
Naskh Arabic and Droid Arabic Kufi, so its gates check the cure. Noto Nastaliq
Urdu was checked in a run of its own, with the fonts of `shoot.sh`. CI's main
font, DejaVu Sans Mono, holds the letters itself.

### Time

Release builds, before and after by turns, three times each, private Xvfb, on
a machine with other builds running. Median, in ms:

| | before | after |
|---|---|---|
| a page of code | 2.17–2.28 | 2.18–2.26 |
| a page of Chinese and Japanese | 3.20–3.34 | 3.27–3.81 |
| a page of Arabic | 1.68–1.73 | 1.47–1.56 |
| 200 MB of Latin text: show it and leave it | 261–280 | 312–327 |
| 200 MB of Chinese text: the same | 276–304 | 374–437 |
| type a letter there | 2.0–2.3 | 2.0–2.4 |
| type and delete the file's only Arabic letter there | 2.0–2.3 | 50–119 |

A page of Arabic has fewer rows now. Showing a file reads it once more, about
0.25 to 0.6 ms for each MB. Nothing runs while FerrisPad is idle.
