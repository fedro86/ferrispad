---
id: T0228
title: Show the invisible bidi control characters in the editor
status: done
created: 2026-12-27
severity: ~
area: ui
release: 1.0.0
depends-on: [T0227, T0229]
issue: 486
---

## Goal

Unicode has invisible characters that change the direction of the text
after them. They are useful in Arabic and Hebrew, but they can also make a
source file read differently from what the compiler sees (the "Trojan
Source" trick, public since 2021). FerrisPad draws nothing for them today.
After this ticket the user can see where they are.

## In scope

- A visible sign in the editor's text for the overrides, embeddings and
  isolates with their ends (U+202A–U+202E, U+2066–U+2069) and for the marks
  (U+200E, U+200F, U+061C).
- Drawing only: the file's bytes, a copy and a save stay as they are.
- The cursor and the selection step over a sign as over one character, and
  a click lands before or after it.
- To settle with the user, from shots: what the sign looks like, and
  whether it is always on or a View item. The marks are ordinary in Arabic
  and Hebrew text, so they may need another answer than the overrides.

## Out of scope

- Zero-width joiners (U+200C, U+200D), ordinary in Persian and in emoji,
  and other invisible characters.
- Warnings, removal or refusal of these characters; look-alike letters.
- Highlighting other whitespace (spaces, tabs, line endings).

## How to test

- Unit tests: which characters get a sign, each of the 12 listed and a few
  neighbours that must not (U+200B, U+200C, U+200D, U+2060).
- UI test, red first: in `a<RLO>b` the cursor's x before and after the RLO
  differ (today they are equal), and after select all and copy the
  clipboard holds the same bytes as the buffer.
- Shots, light and dark, of a new fixture `bidi-controls.txt`: one line per
  character, a line of ordinary Arabic with marks, and a "Trojan Source"
  style line of code.
- `FERRISPAD_GATES_CMD='nix develop -c cargo test --test bidi_signs_ui' scripts/gates.sh`,
  then the same with `--test rtl_random_ui` and `--lib bidi`.
- `compare.sh` on `bidi-controls.sh`, `bidi-controls-lines.sh` and
  `bidi-controls-viewer.sh`.
- By hand: open a copy of `docs/pr/scenarios/fixtures/bidi-controls.txt`, type a
  letter, save, and check with `od -c` that only that letter was added.

## Acceptance criteria

- [x] Every listed character is visible, in light and dark themes.
- [x] Copy and save keep the bytes.
- [x] The user has approved the look and the default from the shots.
- [x] A left-to-right file draws pixel-identically to `master`
      (`ltr-unchanged.sh`, `AE 0`), and no slower beyond noise
      (`tests/draw_timing.rs`, numbers in the ticket).
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork: `Fl_Text_Display.cxx`, `Fl_Text_Display_bidi.cxx`
- `src/app/services/bidi.rs`
- `Cargo.toml`, `Cargo.lock`, `THIRD-PARTY-NOTICES.md`,
  `scripts/notices/components.md`, `docs/guides/BUILD_GUIDE.md` (the fork's tag)
- `tests/bidi_signs_ui.rs`, `tests/support/pixels.rs` (new) and the other bidi tests
- `docs/pr/scenarios/`

## Notes

- Size: M (S up to a day, M 2–4 days, L 1–2 weeks).
- Asked by the user on 2026-12-27 (T0224, decision 7). Third part of
  T0224's ticket 2, and not in its 6–9 week estimate.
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

The drawing is in the fork, on the branch `T0228-show-bidi-controls`: three commits
on T0229's tag `1.5.24-ferrispad.16`, with the tag `1.5.24-ferrispad.24`. For the
merge it was joined with T0243's change: FerrisPad pins the tag `1.5.24-ferrispad.32`,
which holds both. In FerrisPad only `src/app/services/bidi.rs` changed.

Each of the 12 characters is shown as a sign:

- the overrides, embeddings, isolates and their two ends as a small box with the
  character's name: `RLO`, `LRI`, `PDF` and so on;
- the three marks as a small flag that points the way the mark works. The Arabic
  letter mark has a foot. They are ordinary in Arabic and Hebrew, so their sign is
  a quarter of the font's size wide.

A sign has the color of plain text, not of the comment or string it is in: in a
pale comment it was hard to see. In a selection it has the selection's color. The
name's font is at least 8 pixels, for small text. Between the name and the box there is
at least one free pixel on every side, and the box is never higher than its row. Where the
row is too low for both (text of size 6 or 7, with the tests' font), only the box's left
and right sides are drawn.

**No View item.** With the marks as flags, an Arabic or Hebrew line reads as
before, and the other nine are rare in ordinary documents. So the signs are always
on. The shots on the PR page show two other looks, and the marks as boxes or not
shown. The user approved this look: boxes with the name, flags for the marks, always
on.

### Where the signs show

| Line | How |
|---|---|
| any line up to 16384 bytes, also Latin code with one control | the layout of T0226; the sign is a piece of its own |
| a wrapped line | the same; the signs count for where the line is cut |
| both panes of a split view, the read-only viewer, every other text display | the same |
| a line over 16384 bytes, or with too many changes of direction (T0227's limits) | FLTK's own code draws it, and the sign is text: `«RLO»`, `›` for LRM, `‹` for RLM and ALM, in the color of the text around it |

A Latin line with a control goes through the layout now. A line without one does
not, as before.

### The sign and the text around it

A sign never moves text to another place in the order: an override and its end
stand outside the text they turn. A unit test compares the order of the letters
with and without signs for every line of five characters out of a set with all
kinds.

**The cursor** has a place on each side of a sign, as with any character. Before
the sign is its left side in left-to-right text and its right side in
right-to-left text. An RLM or an ALM in a Latin line is like a Hebrew word of one
letter there. Left and Right step over a sign in one press, a click goes to
the nearer side, and a selection covers it whole. The status bar's column does
not change: it counts bytes, as before.

### Two defects next to it, fixed here

- **A joiner next to a space.** The joiner was taken out with the space when the
  space was measured, so its letter had another form: in "ه" + U+200D + space the
  cursor was 4 to 5 pixels off. It stays with the letter now, on either side of
  the space.
- **Places in the wrong order inside an override.** `rtl_random_ui` with seed 102 and 900
  lines has none now. There were two causes. The end of the override was measured
  as part of the text; it is a sign of its own now. And where Arabic text is cut to
  measure it, a joiner is added, to keep the form of the letter at the cut. In a
  left-to-right override that joiner changed the first letter instead, so "با1." was
  9 pixels too narrow. It is not added there any more.

### Word wrap

FLTK counts a row's width character by character, and a sign's width there cannot
depend on the rest of the line. So it counts the wider of the two forms of the
sign, and a row with signs can end a little early. After a row with a sign, the next one is
counted from its first character. FLTK takes the width of another character for
it, which with signs made rows begin elsewhere than `line_start()` says. Rows without a sign keep FLTK's way.

### The cache's key

Nothing was added: a sign's width comes from the text and the font's size, and
both are compared already. `bidi_cache_ui.rs` has a line with controls now, so all its
events (zoom, font, styles, edits, width) are checked with signs.

### The widths that are kept

Word wrap asks for the width of every sign of a row, at every key. The widths are kept
for the last eight pairs of font and size (and graphics driver and scale), and forgotten
when the hook is set, as the layouts are.

### Functions of the fork that changed

- `Fl_Text_Display.cxx`: `handle_vline`, `draw_string`, `string_width`,
  `measure_proportional_character`, `wrapped_line_counter`.
- `Fl_Text_Display_bidi.cxx`, new: `bidi_control`, `bidi_is_direction_mark`,
  `bidi_name_size`, `bidi_flag_width`, `bidi_measured_signs`, `bidi_forget_signs`,
  `bidi_number`, `bidi_sign_width`, `bidi_draw_sign`,
  `bidi_named`, `bidi_named_width`, `bidi_draw_named`, `bidi_wrap_width`.
- The same file, changed: `bidi_hook`, `bidi_may_be_rtl` (now `bidi_may_need_layout`),
  `bidi_add_pieces`, `bidi_measure_pieces`, `bidi_is_invisible`, `bidi_override`,
  `bidi_advance`, `bidi_find`, `bidi_draw`. `bidi_is_control` and `bidi_copy` are gone.

### Tests

Red first, on T0229's fork: `tests/bidi_signs_ui.rs` failed with "the cursor
before and after the RLO", 55 and 55. (The ticket's `a<RLO>b` has two places since
T0226, because the b is turned, so the test uses an RLO at the end of a line.)
The two defects failed there too: "ه" with its joiner was 7 pixels wide and is
drawn 11 wide, and inside the override the places were 45, 50, 63, 59, 69, 72, 92 and
so on, up to 123, 119.

- `bidi_signs_ui.rs` (new): every control in lines of code, Arabic and
  Hebrew, and in a line over 16 KB; wrapped lines with all of them; the
  neighbors without a sign, each sign another picture at sizes 12 and 16, the
  text around it, the keys, copy, wrapped rows, the two defects. The free pixels around a
  name are counted at sizes 6 to 24, and at 6 to 12 next to two other fonts. In a line that
  FLTK draws: the order of the signs, a click after some of them, and the same in a file
  that has an Arabic letter elsewhere.
- Each of these changes to the fork makes `bidi_signs_ui.rs` fail: less room in the
  box; no new count of the row after a sign; a sign in the comment's color; no signs in each of the four `find_x()` calls; the
  sign of an end before it; signs drawn as other text when the file has an Arabic letter;
  kept widths used for another font, or for another size.
- `bidi.rs`: which characters have a sign, and the order.
- `rtl_random_ui.rs` has all 12 controls in its lines. 900 lines each with seeds 1 to
  9, 21, 22, 31, 32 and 102, on the first version: what is left is a row that FLTK cuts in two ways, in
  text without controls (seeds 1, 8 and 22), and a loose joiner before a flag, T0229's
  known limit (seed 7).

### Measurements

- **Pixels.** `ltr-unchanged.sh`, `ltr-nowrap.sh` and `editor.sh`, light and dark, 24 shots, and
  `rtl-code.sh`, `rtl-nowrap.sh` and `rtl-long.sh`, text without controls, 14 shots, against
  `master` (34d23641): no pixel of the text differs. The corners of the window's frame vary by
  a shade in two shots, and also between two runs of `master`.
- **Time.** `tests/draw_timing.rs`, release build on one fast core, median ms per
  page, two runs each:

| Page | T0229 | T0228 |
|---|---|---|
| code | 5.0, 5.0 | 5.0, 5.0 |
| Chinese | 8.9, 9.7 | 9.0, 9.5 |
| right-to-left text | 3.8, 4.3 | 3.7, 4.0 |

The same runs took 313.0 billion instructions before and 315.0 now, 0.6 % more.
No new pass over the text was added: the characters are looked for where a line
is already read.

**Keys**, in wrapped text: billions of processor instructions per key press with its redraw,
release build, the median of the presses that the counter saw whole.

| Text | Key | T0229 | T0228 | |
|---|---|---|---|---|
| code | Right | 0.0340 | 0.0344 | +1.2 % |
| right-to-left lines | Right | 0.0224 | 0.0226 | +0.9 % |
| Latin, a 16 KB line | Right | 0.1997 | 0.2064 | +3.4 % |
| Arabic and Latin, a 16 KB line | Right | 0.2314 | 0.2371 | +2.5 % |
| Arabic and Latin, a 200 KB line | Right | 0.8243 | 0.8569 | +4.0 % |
| Latin, a 16 KB line | a letter | 0.2302 | 0.2387 | +3.7 % |
| a mark in each word, a 16 KB line | a letter | 0.2661 | 0.3802 | +43 % |
| a `PDI` in each word, a 16 KB line | a letter | 0.2771 | 0.3345 | +21 % |
| a mark in each word, a 1 MB line | a letter | 4.37 | 4.78 | +9 % |

The review counted the first version: +1.0 % in code and right-to-left lines, +3.5 to 4.4 %
in wrapped 16 KB lines, +5.4 % in a wrapped 200 KB line. With a mark in each word a
letter took 1.24 there in a 16 KB line and, by the review's count, 51 in a 1 MB line, before the
widths were kept.

### Known limits

- A sign inside an Arabic word parts its letters, also where they join on the
  page.
- In a line that FLTK draws, the sign is text and has the color of the text
  around it.
- This is about the editor's text, the split view and the viewer; other parts of
  the window are as before.

### Not checked

Wayland, Windows and macOS on screen. The save with `od -c` is in the recipe below
for a person; that a copy keeps the bytes is a test.

## Approved (2026-12-29)

The user approved the PR and its merge.
