---
id: T0232
title: Make right-to-left text right on Windows
status: review
created: 2026-12-27
severity: ~
area: ui
release: 1.0.0
depends-on: [T0227, T0231]
issue: 512
---

## Goal

Windows draws text with its own system (GDI), which starts every piece of
text from the left. The spike was built on Windows by CI but never looked
at. This ticket makes the right-to-left layout look and behave there as it
does on Linux. Issue #446 comes from a Windows Notepad user, so this is
where it matters most.

## In scope

- Right-to-left pieces drawn with right-to-left reading
  (`ETO_RTLREADING`), and measured the same way, so the cursor fits the
  letters.
- The default mode, each line in its own direction: it changes today's
  look on Windows, where an Arabic-first line is laid out left to right.
- The override characters of T0226 and the signs of T0228, if it has landed.
- Ctrl + Right Shift with the real Windows key codes.
- Checked on the default editor font and on one with Arabic letters.

## Out of scope

- Moving FLTK's Windows drawing to DirectWrite.
- Emoji and font fallback beyond what Windows does today.

## How to test

```bash
# Linux: the same random lines, with Pango
FERRISPAD_GATES_CMD='nix develop -c cargo test --test rtl_random_ui' scripts/gates.sh
# Windows: CI's "build (windows x64)" job runs `cargo test --test rtl_random_ui`

# In the VM, on CI's build of the branch (winvm.sh fetch-build)
W=.agents/skills/winvm/winvm.sh; S=docs/pr/scenarios/windows
FONT_SIZE=48 $W scenario $S/rtl-allah.sh <out> --app <FerrisPad.exe>   # Left goes one letter at a time through the word
$W scenario $S/rtl-layout.sh <out> --app <FerrisPad.exe>               # next to rtl-layout.sh on Linux
$W scenario $S/rtl-click.sh <out> --app <FerrisPad.exe>                # the x is where the click was
$W scenario $S/reading-order-keys.sh <out> --app <FerrisPad.exe>
```

By hand on Windows: open a file with `الله`, zoom in, press Home, then Left
four times. Each press moves the cursor by a quarter of the word.

As planned at first:

- In the Windows VM (`.agents/skills/winvm/winvm.sh scenario`), with
  `docs/pr/scenarios/windows/rtl-today.sh` and a new scenario for the
  right-to-left mode, light and dark, before (`master` before T0225) and
  after. Read each shot edge by edge, next to the Linux shots of the same
  steps.
- Before: line 5 (Hebrew) reads scrambled, and a selection repeats a word.
  After: the same order as on Linux.
- In the VM, clicks between letters followed by a typed `x`, then a save:
  the file's bytes show the `x` where the click was.
- The user's check on a real Windows PC, if there is one at hand.

## Acceptance criteria

- [x] Every line of `rtl-mixed.txt` has the same order as on Linux, in both
      modes.
- [x] Cursor, clicks and selection match the letters.
- [x] Ctrl + Right Shift and Ctrl + Left Shift work.
- [x] Left-to-right text is pixel-identical to before on Windows.
- [ ] The user has seen the shots of the changed default look.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork: `Fl_Text_Display_bidi.cxx`, `Fl_Graphics_Driver.cxx` and `.H`,
  the GDI driver (`Fl_GDI_Graphics_Driver_font.cxx` and `.H`)
- `Cargo.toml` (the rev), `Cargo.lock`, `THIRD-PARTY-NOTICES.md`,
  `scripts/notices/components.md`, `docs/guides/BUILD_GUIDE.md` (the tag)
- `src/ui/rtl_toggle.rs`
- `tests/rtl_random_ui.rs`, `tests/support/ui_layout.rs`,
  `.github/workflows/ci.yml`
- `docs/pr/scenarios/` and `docs/pr/scenarios/windows/`

## Notes

- Size: M–L (S up to a day, M 2–4 days, L 1–2 weeks).
- T0224's ticket 6. It comes after T0227 because Windows commits all the
  memory a program asks for, so the spike's per-byte allocation would cost
  more there.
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

### What was wrong on Windows, and what was not

Looked at first, before any change, on `master` (34d23641, CI's build) in the
Windows 11 VM, next to the Linux shots of the same steps.

*Right already.* Since T0226 every piece of text is drawn whole between two
override characters, and GDI honours them. So the order of every line of
`rtl-mixed.txt`, `rtl-signs.txt` and `rtl-override.txt` is the same as on
Linux, in both reading orders, light and dark, in Courier New and in Segoe UI.
The signs, the digits, the overrides and the selections are right too.
`ETO_RTLREADING`, which this ticket planned, is not needed: nothing uses it.

*Wrong.* The cursor and clicks inside the word "الله" in Courier New,
FerrisPad's default font. The font draws the word as one ligature, one cell
wide. The place of the cursor inside a word was the width of the letters before
it, measured alone; there they are wider than the whole word. One press of Left
went over the whole word, and a click in it went to the wrong letter.

### The red test

`tests/rtl_random_ui.rs` (random lines: cursor, clicks, arrows, widths) now
builds on Windows. On the fork's old tag, 150 lines, Courier New: **199
problems**, all of them in lines with "الله":

```
ORDER "الله #:אבג …" at [6, 8]: 95 then 115
CLICK … at 96 in 95..115: 4, not 6
ARROW …: Left goes from Caret { pos: 6, x: 95 } to Caret { pos: 8, x: 115 }
```

### The fix

Windows can tell where each character of a text stands
(`GetTextExtentExPointW`), also inside a ligature. The fork has a new driver
function, `Fl_Graphics_Driver::place_in_text()`; only the GDI driver answers,
and `bidi_advance()` uses the answer. Linux and macOS measure as before.
Branch `T0232-gdi-rtl` of the fork, tag `1.5.24-ferrispad.37` (`.31` was the
first version).

The fork's `BIDI_TEXT` is `BIDI_TEXT_PIECE` now. Windows' `winspool.h` has a
`BIDI_TEXT` of its own, so the build for `x86_64-pc-windows-gnu`
(`docs/guides/BUILD_GUIDE.md`, the `winvm` skill) failed since T0226. It works
again; the key table and the counts below are from such a build.

After it, on the VM, 150 random lines each: Courier New, Segoe UI, Arial and
Consolas have **0 problems**.

The test also wants enough lines that had to scroll, more than an eighth of
all. A narrow font can give fewer: Consolas with seed 7 had 14 of the 19
needed, so that run by hand ends red with 0 problems. CI's run, in the
default font, has 36.

At a screen scale of 125% or 150% the test still fails on Windows, by one
pixel: the two sides of one place are rounded each on its own (228 and 229).
Courier New, seed 3: 8 problems at 125% (247 without the fix), 16 at 150%
(258 without). Segoe UI at 150%: 9 with it and 9 without. It is not a wrong
letter; the test compares exact pixels.

### Ctrl + Right Shift with real keys

`windows/reading-order-keys.sh` sends scan codes with a held key's repeats:

| Keys | Result |
|---|---|
| Ctrl + Right Shift, Ctrl + Left Shift, quick | switches, each side its own |
| both held a second, Shift up first | switches |
| both held, a click or the wheel, held on, up | no switch |
| both held a second, Ctrl up first | switches (no switch before the fix below) |
| the same, and a click, a letter or the left Shift while the right one repeats | no switch |
| quick, Ctrl up first | switches |
| both Shifts, a click, the left one up, the right one repeats, up | no switch |
| a click cancels, all up, then the right Shift alone | no switch |

With both Shifts down, Windows sends no release for the first one that comes
up, only for the last.

*A difference from Linux, fixed here* (found in review). Windows goes on
repeating a held Shift after Ctrl came up; X11 repeats no modifier.
`src/ui/rtl_toggle.rs` took that repeat for a new press without Ctrl, and
cancelled. Now a Shift that goes down again with the same key name and the same
Shift keys down is a repeat, and changes nothing. A press of the other Shift
differs in one of the two, on every platform. The red test, on the old code:

```
a_shift_that_repeats_after_ctrl_came_up_is_one_press ... FAILED
  left: None
 right: Some(RightToLeft)
```

### The sign in the font of the letters before it

T0226's review asked whether that rule of the measuring holds on Windows with a
font that has no Arabic letters. The question is gone: with the fix Windows is
not measured by that rule. Consolas is clean before and after.

### Checks

- *A click, then an `x`, then a save* (`windows/rtl-click.sh`): line 2 has the
  `x` after its third letter (6 bytes), line 5 says `Fxerris`.
- *Text with no right-to-left letter* (`windows/ltr-unchanged.sh`), the build
  before T0225 against this one: no pixel of the text differs. The rounded
  corners of the editor's frame differ by a few pixels.
- *Linux*: 26 of the 28 shots of `rtl-layout.sh` have no different pixel, and
  two differ only in the rounded corners of the editor's frame.
- *Time*: the same within the noise of the runs. Windows is a debug build in
  the VM, two runs of each; Linux is `draw_timing_keys`, release, medians.

  | Case | Before | After |
  |---|---|---|
  | Windows, redraw, lines of Arabic and Latin | 19, 12 ms | 10, 16 ms |
  | Windows, redraw, 16 KB lines of Arabic | 176, 121 ms | 109, 150 ms |
  | Windows, redraw, 16 KB lines of Arabic and Latin | 697, 754 ms | 691 ms (second run not read) |
  | Linux, Left, right-to-left lines | 2.5 ms | 2.7, 2.6 ms |
  | Linux, Left, 16 KB lines of Arabic and Latin | 25.5 ms | 25.5, 26.2 ms |
- *The signs of T0228*, a local build with its tag on top: the boxes and the
  flags are drawn and stand right. One is wrong: in a line that has no
  right-to-left letter, the sign of U+200E is drawn between two small dashed
  boxes, "LRI" and "PDI". Courier New on Windows shows the two isolates the
  sign is wrapped in. That is for T0228, not here.

### Known limit

Windows draws the parts of the family emoji (👨‍👩‍👧) over each other, and the last
one over the text after it. The test skips the space after it on Windows. Emoji
are out of scope here.
