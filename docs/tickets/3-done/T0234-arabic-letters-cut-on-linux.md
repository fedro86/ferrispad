---
id: T0234
title: Show Arabic and Persian letters whole on Linux
status: done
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
- Shots, light and dark, with `compare.sh --before 28c70e02` (T0230):
  `arabic-rows.sh` and `rtl-today.sh` at sizes 12, 18 and 32,
  `rtl-today-sans-arabic.sh`, `arabic-marks.sh`, `arabic-nastaliq.sh`,
  `arabic-diff.sh` at 18; `fallback-fonts.sh` at 18 is `34d23641` (`master` then)
  against `41eaa175`.
- By hand: open `docs/pr/scenarios/fixtures/arabic-dots.txt`. Its first two
  lines name the dots: one under the letter after "one dot below:", two after
  "two:", three after "three:". Then `rtl-mixed.txt`, lines 2 and 3.

## Acceptance criteria

- [x] Arabic and Persian lines show whole at the default size, with both
      font setups.
- [x] Files without these letters have the same line height and the same
      pixels as before.
- [x] The red test failed before the fix.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork: `Fl_Text_Display_arabic.cxx` and `Fl_Small_Map.H` (new),
  `Fl_Text_Display.cxx` and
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

**The rule:** the rows are as high as the letters in the file need, each one
measured with its own vowel marks.

- All Arabic letters share a least height, that of some measured words (low
  letters, high ones, long words). A letter with marks, or a letter that reaches
  further, is measured by itself, in the form it has in its word (first, middle,
  last, alone), once per font and size. The highest one sets all rows of the
  file.
- A letter is also measured as it was when it was typed: without the next letter,
  and with its first marks only. So going on with a word never lowers the rows,
  and a file has the same rows however it was written.
- The display counts how often each letter occurs. An edit changes the counts of
  the word it is in, so typing and deleting never look through the file.
- In such a file all text stands on one baseline, also where FLTK draws the line
  by itself. The line numbers stay next to the text.
- An Arabic comma, question mark or digit counts as a letter: it comes from the
  same font. The invisible U+061C does not.
- A file without Arabic letters keeps its rows and its pixels, whatever other
  tab is open.
- When an edit changes the rows, the cursor's row stays where it is on screen.
  FLTK scrolls by whole rows, so it can be off by up to half a row, and that does
  not add up. With the cursor out of view, the top line stays. Near the start of
  a file there may be nothing to scroll.
- The two sides of a diff have the same rows (`same_rows_as()`), and show the
  same lines when an edit changes them.
- Windows and macOS: the counting is compiled only with Pango.

**Why not a rule by kind of mark.** The first version gave every file with a mark
the room for two marks on a high letter: one shadda took the rows from 29 to 42
px at size 18. The review showed that everyday words fit without it. The next
idea was "marks over a letter cost nothing, two of them or one below do". Measured
letter by letter (42 letters, 4 forms, 18 marks and pairs, 7 fonts, 4 sizes), it
does not hold: one mark fits over a low letter and not over ل, ك or أ, and which
ones fit changes with the font. كلّ and مثلًا would lose 1 or 2 px at size 18 with
Noto Sans Arabic. In the other direction, إنَّ has two marks on one letter and
fits.

Row heights in pixels: without Arabic letters / with them, and with everyday
words as شكرًا, محمّد, أيضًا, إنَّ / the highest of five vocalised samples:

| Arabic from | 12 | 16 | 18 | 32 |
|---|---|---|---|---|
| Vazirmatn (this host's own choice) | 17/20/26 | 22/27/32 | 25/30/36 | 44/51/59 |
| Noto Sans Arabic | 17/20/26 | 22/26/33 | 25/29/37 | 44/50/62 |
| Noto Naskh Arabic | 17/21/25 | 22/27/31 | 25/30/35 | 44/51/58 |
| Droid Arabic Kufi (everyday words at 12: 21) | 17/20/27 | 22/26/33 | 25/29/37 | 44/50/63 |
| Noto Nastaliq Urdu | 17/39/40 | 22/49/50 | 25/56/57 | 44/96/98 |
| DejaVu Sans Mono (on this host; on CI 23 and not 22 at size 16) | 14/18/24 | 19/22/29 | 21/25/33 | 38/43/56 |

The samples with Noto Sans Arabic at size 18. The first version gave 42 px to all
of them, and to the everyday words.

- 31 px: كلّ مثلًا
- 35 px: أُمّ كُلٌّ
- 37 px: بِسْمِ ٱللَّٰهِ
- 33 px (29 before the second review): وَلَدٌ صَغِيرٌ فِي بَيْتٍ
- 30 px: إِيَّاكَ نَعْبُدُ

**After the second review** a letter is measured without the next one too. In the
table above only Noto Nastaliq Urdu changed, by 1 or 2 px with marks. What gets higher is text that has a
mark below a letter with a deep bowl only inside words, as رَحِيمِ. The whole text at
once, before / after:

| Text | Arabic from | 12 | 16 | 18 | 32 |
|---|---|---|---|---|---|
| al-Fatiha, first six verses | Noto Sans Arabic | 24/25 | 30/32 | 34/37 | 56/60 |
| | Droid Arabic Kufi | 24/25 | 31/32 | 33/34 | 57/59 |
| | Vazirmatn (this host's own choice) | 23/23 | 29/29 | 32/33 | 53/54 |
| | Noto Naskh Arabic | 22/22 | 27/27 | 30/30 | 52/52 |
| | DejaVu Sans Mono | 23/23 | 29/30 | 33/33 | 54/56 |
| a vocalised text for children, 179 letters | all of these | same | same | same | same |
| 103 letters with some marks | all of these | same | same | same | same |

With Noto Nastaliq Urdu nothing changed at 12, 16 and 18 (39 to 40, 50 and 57
px); at 32 the long verse wraps and was not measured. A single sentence can take
more too: وَلَدٌ صَغِيرٌ فِي بَيْتٍ has 33 px and not 29 with Noto Sans Arabic at 18. The
two vocalised lines of `arabic-marks.txt` together take 41 and not 39 in the shot.

Measuring every letter in all four forms was tried first and dropped: إنَّ then
took 22 px and not 20 with Noto Sans Arabic at size 12.

**Everyday letters of other languages** follow from the same rule, and cost
nothing to the files that do not have them. At size 18 with Noto Sans Arabic: ې
(Pashto, Uyghur) 32 px, ڕ and ڵ (Kurdish) 31, Sindhi and Urdu letters 29 as
Arabic. In Noto Nastaliq Urdu, whose rows are 56 px there, ې takes 58 and the sign ﷺ
69.

**What is still cut:**

- a fourth mark on one letter, and what comes after 4096 different letters with
  their marks in one file;
- a mark on the joined pair لإ or لآ: 1 px with Droid Arabic Kufi at 32, up to 7
  px with DejaVu Sans Mono at 32;
- in Noto Nastaliq Urdu, a mark below ر, ز, ژ, ړ or ڕ after a letter with a deep
  bowl (as سرٍ): 2 to 8 px below. Its words go down like stairs, and a letter is
  measured alone;
- in Noto Nastaliq Urdu, 1 px at the top of some long vocalised words, as
  فَسَيَكْفِيكَهُمُ at 18 and 32 (found in the second review).

**Not cut, but it moves:** a letter inserted inside a word can still lower the rows
by 1 to 3 px, since it gives the letters next to it another form. Going on at the
end of a word never does.

Found by measuring all pairs of 57 letters with 10 marks or pairs of marks, in 6
fonts and 4 sizes: 100,719 pairs each.

**Noto Nastaliq Urdu** has rows about twice as high. It is the most careful
choice: the text is whole, in the font the system chose. What else could be done,
for the user to choose from:

- take another installed Arabic font: the rows stay lower, but it needs
  FerrisPad's own font rules, which also overrule a reader of Urdu who wants
  Nastaliq;
- let letters reach into the rows next to them: rows stay as they are, but
  every page has to be drawn in two passes.

**Hebrew with points and Syriac** are not counted. In the reviewer's measurement
both fit the plain row at sizes 12, 18 and 32; the Syriac phrase is 1 px over at
32.

**Other scripts.** Chinese, Japanese and Korean stand 1 px low (3 at size 32)
and are not cut with the default font; Hindi 2–6 px high, emoji 1–5 px high,
Thai right. In a file without Arabic letters that stays as it was, pixel by
pixel. In a file with some they now stand on the line's baseline.

### Functions of the fork that changed

- New file `Fl_Text_Display_arabic.cxx`: `arabic_letters`, `arabic_clear`,
  `arabic_modified`, `arabic_rows`, `arabic_cursor_row`, `arabic_keep_row`,
  `same_rows_as` and helpers.
- New file `Fl_Small_Map.H`: a map from number to number. fltk-sys does not link
  the C++ runtime, which the standard containers need.
- `Fl_Text_Display.cxx`, a few lines each: the constructor and the destructor,
  `buffer()`, `recalc_display`, `buffer_modified_cb`, `draw_string`,
  `draw_line_numbers`.
- `text_ink()` in `Fl_Graphics_Driver` and `Fl_Cairo_Graphics_Driver`.
- `bidi_draw_named` in `Fl_Text_Display_bidi.cxx`, with the join below; nothing
  in `Fl_Text_Editor.cxx`.

### Joined with the signs of the bidi controls (T0228)

FerrisPad pins the fork's tag `1.5.24-ferrispad.33` (`244fdbce`), on its branch
`T0234-with-T0228`. It joins `1.5.24-ferrispad.32` (T0228 and T0243, as on
`master`) and this ticket's `1.5.24-ferrispad.25` (`a1a6dca9`).

- **Conflicts:** `draw_string()`, the notice at the top of `Fl_Text_Display.cxx`
  and the README. In `draw_string()` the signs are drawn first; then all text is
  on one baseline, as before, when a line is laid out or the file has Arabic
  letters.
- **A line over 16 KB,** which FLTK draws itself, has the sign in its text, as
  «RLO». T0228 drew that text where the font's top is. In a row made higher for
  Arabic letters a text with an Arabic letter, or with the Arabic mark U+061C, then
  stood lower than the rest. `bidi_draw_named()` now puts it on the row's
  baseline. In a file without Arabic letters it draws as before.
- **The box and the flags** needed no change: they are placed from the baseline,
  by the height of the text's own font, not of the row. Their kept widths are for
  a font and a size, which the row's height does not change.
- **Test:** `a_sign_in_a_higher_row` in `tests/bidi_signs_ui.rs`: each of the 12
  signs, with the text next to it, has the same pixels in a file whose vowel marks
  make the rows higher. And the Arabic mark in a long line there, which was red with
  `bidi_draw_named()` as it was in `.32`: `panicked: the Arabic mark`.
- **Shots,** `.32` against `.33` at size 18: `bidi-controls.rs`, the long lines, the
  split view, `ltr-unchanged` and `fallback-fonts` without Arabic letters are the
  same (in one shot 10 pixels of the frame's corners differ by 8 of 255; they
  differ between two runs of `.32` too). `bidi-controls.txt` has a line of Arabic: its
  rows are now 29 px high and not 25, and the signs in them are whole.

### The red test

On T0230's code, before the change:

```
assertion `left == right` failed: the system's own choice, size 12: rows of ink of "ي إلي" in the editor, and drawn free
  left: 11
 right: 14
```

On this PR's first version, for what the review found:

```
the system's own choice 12: everyday words [28, 28, 28, 28], letters 20
a letter: the cursor moved by 55
assertion `left == right` failed: another buffer on the right
  left: 27
 right: 22
```

- Everyday words with one mark had the rows of the highest marks.
- The first letter typed in the 12th row moved that row by 55 px.
- When the right pane of a split view got another buffer, the left one kept the
  higher rows.

On the version of the second review, for what that one found:

```
the system's own choice 12: typed letter by letter [20, 20, 20, 21, 20, ..., 20], at once 20
row 7: right pane at 664, left at 691
```

- A letter with a mark below made the rows higher, and the next letter lowered
  them again. The test types ordinary vocalised words, with each font and size.
- The first letter typed in one of the lowest rows of the right pane left the
  panes one line apart: the left one was scrolled before the right one had
  scrolled to its cursor.

Three more parts were taken out, and the test failed: the measure with the first
marks only (it passed until يُصَحِّحُ was the first word typed), the search for the word
by code points (a letter typed and deleted after a joiner left 27 px and not 22),
and U+061C as no letter (27 and not 22).

**Each part was taken out once**, in a build of its own, and the test failed:
the baseline on lines that FLTK draws by itself, the presentation forms, the
letters after U+06CC, the news to the other pane after an edit and after a
change of buffer, the scrolling of the other pane, the memory for the cursor's
place, the word around an edit, the text on both sides of the buffer's gap, and
the change of buffer itself. The memory for the cursor's place passed at first:
the test now makes the rows higher and lower in turn. The place of the line
numbers has no test, only shots.

**Where it runs.** This Fedora host has Noto Sans Arabic, Vazirmatn, Noto
Naskh Arabic and Droid Arabic Kufi. Noto Nastaliq Urdu was checked in a run of
its own, with the fonts of `shoot.sh`. CI has none of them, and does check the
cure: the letters of its main font, DejaVu Sans Mono, are higher and lower than
that font's own rows (18 px and not 14 at size 12), so they were cut too.

### Time

Release builds, T0230 before and this branch after. The machine was busy with
other builds and its clock went up and down, so the table counts the processor's
instructions, in millions, which do not depend on that. They came out the same,
to 0.3 %, in every run.

| | before | after |
|---|---|---|
| draw a page of code | 41.9 | 41.9 |
| a page of Chinese and Japanese | 86.2 | 86.1 |
| a page of Arabic | 30.4 | 26.6 |
| a page of vocalised Arabic | 72.9 | 67.1 |
| show 200 MB of Latin text | 1,830 | 2,187 |
| show 200 MB of Chinese text | 1,834 | 2,190 |
| show 1 GB of Latin text | 9,062 | 10,844 |
| show 20 MB of Arabic | 196 | 1,515 |
| type a letter at the end of 1 GB | 22.4 | 22.4 |
| type its only Arabic letter, with two marks | 22.4 | 23.0 |
| delete it | 22.3 | 26.4 |

- **Typing and deleting** cost the same in a file of any size: nothing looks
  through the file any more. In the review, deleting at the end of 1 GB took
  274 to 290 ms. The last deletion above costs more because the rows change.
- **Showing a file** still reads it once. For 1 GB that is 20 % more
  instructions and 11 % more cycles (2,326 to 2,578 million), about 0.06 s at 4
  GHz. The first version took about 0.25 s more in the review.
- **What is still slow:** showing a very large file full of Arabic, about 3 ms
  for each MB at 4 GHz, since every letter is counted. It happens when the file
  is opened and each time its tab is shown.
- The numbers are from before the second review. Since then the first time a
  letter with marks is seen in a font it is measured in up to eight shapes and not
  in one; after that nothing is measured again.
- A page of Arabic has fewer rows now, so it is drawn faster. On a quiet machine
  a page of code took 2.2 ms before and after.

Nothing runs while FerrisPad is idle.

## Approved (2026-12-29)

The user approved the PR and its merge.
