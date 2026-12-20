---
id: T0222
title: Study right-to-left reading order (Ctrl + Right Shift) in the FLTK text editor
status: done
created: 2026-12-19
severity: ~
area: ui
release: 1.0.0
depends-on: []
issue: 449
---

## Goal

GitHub issue #446: Windows Notepad switches a document to right-to-left
reading order with Ctrl + Right Shift (and back with Ctrl + Left Shift),
which matters for Arabic, Hebrew and Persian. FerrisPad's editor is FLTK's
`Fl_Text_Display`/`Fl_Text_Editor`, which lays out, draws and places the
cursor left to right only, with no bidi of its own. Before promising it,
find out what is possible and what it costs. This ticket is a study: its
result is a written answer, not a feature on `master`.

## In scope

- What FerrisPad shows today for Arabic and Hebrew text, mixed with Latin
  and digits, on Linux (Pango), Windows (GDI, the winvm VM) and macOS:
  shots of each, read edge by edge.
- What FLTK 1.4/1.5 offers (Pango's bidi in `fl_draw`, `fl_rtl_draw`,
  anything in `Fl_Text_Display`) and what the Windows and macOS drivers do
  with RTL runs.
- The options, each with a rough size and its risks: right alignment only;
  RTL paragraph direction with the platform's shaping; a custom drawing of
  the text widget (cursor, selection, line wrap, hit testing); or nothing.
- Telling Ctrl + Right Shift from Ctrl + Left Shift (`Key::ShiftR` /
  `Key::ShiftL`) on each platform, and whether macOS gets it.
- A throwaway prototype on a branch if it answers a question; it is not
  merged.

## Out of scope

- Shipping RTL. That becomes its own ticket(s), with the release decided
  by the user after this study.

## How to test

The study is reviewed, not run: the ticket's Notes hold the findings, the
shots (in the PR page) and a recommendation the user can decide on. To see
today's rendering again:

- **Linux** (container Xvfb, Pango), from this worktree on the Mac:
  ```bash
  scripts/linux-container.sh -- nix develop -c cargo build
  .agents/skills/new-pr/shoot.sh /ferrispad-target/debug/FerrisPad ~/.cache/ferrispad-uitest-T0222/linux \
      docs/pr/scenarios/rtl-today.sh --theme light --font 18
  .agents/skills/new-pr/shoot.sh /ferrispad-target/debug/FerrisPad ~/.cache/ferrispad-uitest-T0222/linux-sans-arabic \
      docs/pr/scenarios/rtl-today-sans-arabic.sh --theme light --font 18
  ```
- **Windows** (winvm, ARM64, GDI), with the ARM64 build of a
  `release.yml` run dispatched on this branch (build only, nothing
  published):
  ```bash
  gh workflow run release.yml --ref ticket/T0222      # then, when its windows-arm64 job is green:
  gh run download <run id> -n windows-bin-arm64 -D /tmp/t0222-win-ticket
  .agents/skills/winvm/winvm.sh scenario docs/pr/scenarios/windows/rtl-today.sh \
      ~/.cache/ferrispad-uitest-T0222/windows --app /tmp/t0222-win-ticket/FerrisPad-*-windows-arm64.exe
  ```
  `PROBE=1` with the build of `proto/T0222-shift-keys` runs the Shift-key
  probe instead (Notes, §3).
- **macOS**: needs the real screen; the recipe is in Notes → *macOS*.

## Acceptance criteria

- [x] Shots of today's rendering on Linux, Windows and macOS (PR page;
      macOS shot by the coordinator on the real screen).
- [x] Each option with a size, its risks and the platforms it covers.
- [x] A recommendation; the follow-up tickets are drafted in Notes, to be
      opened if the user picks them.

## Affected files

- This ticket; the scenarios `docs/pr/scenarios/rtl-today.sh`,
  `rtl-today-sans-arabic.sh`, `windows/rtl-today.sh` and the fixture
  `docs/pr/scenarios/fixtures/rtl-mixed.txt`; the PR page.
- Throwaway, never merged: branch `proto/T0222-shift-keys` (a Shift-key
  probe in `src/main.rs` and its scenario `t0222-shift-probe.sh`).

## What was done

A study, no change to the app. Tracking issue #449 (Part of #446; #446
itself is not touched). Shots of today's rendering on Linux, Windows and
macOS,
the FLTK code paths read in `fltk-sys` 1.5.24 (bundled FLTK 1.4.5), a
throwaway Shift-key probe run on Linux, Windows and macOS, and the
options below.

## The user's decision (2026-12-20)

The user read the study and picked **option C, in 1.0.0, with full
right-to-left support**, even if that delays 1.0.0. So the recommendation
in Notes §5 ("A now, C only as a deliberate project") is overruled:

- C is done with the two choices that cut its cost: the bidi levels are
  computed in Rust (`unicode-bidi`) and handed to the patched
  `Fl_Text_Display` through a hook, so no fribidi, Uniscribe or Core Text
  bidi in C; and a line with no right-to-left character in a
  left-to-right paragraph takes today's exact code path.
- FLTK is patched through a pinned fork of fltk-rs with
  `[patch.crates-io]`.
- It starts with a spike on Linux (T0224, the draft in Notes §6), which
  measures the cost before the implementation tickets are opened.
- The status bar's counts (T0223) and the Linux clipping of
  Arabic-script lines ship in 1.0.0 too, as part of the same work.
- T0221 (encoding) goes on in parallel, after T0220.

The user approved the merge of this study on 2026-12-20 ("puoi procedere
con la 452 e la 450").

## Notes

- Tracking: its own issue #449, "Part of #446", never closing or
  commenting #446.

### 1. What FerrisPad shows today

Fixture `docs/pr/scenarios/fixtures/rtl-mixed.txt`: an Arabic line, an
Arabic line with "FerrisPad" and digits, a Hebrew line, a Hebrew line with
Latin and digits, a Persian line with Persian digits, a Persian line with a
file name, and a Latin line with one Arabic word. The keys move the cursor
in buffer (logical) order.

- **Each run of text is shaped and reordered correctly by the platform**:
  Arabic letters join, Hebrew and Arabic words read right to left, Persian
  digits show. That part works on Linux, Windows and macOS.
- **But the line is laid out left to right.** Every line starts at the left
  margin. Nothing switches a document to right-to-left.
- **The base direction differs by platform.** On Linux, Pango takes it from
  the first strong letter of the piece it draws (Core Text on macOS too), so "גרסה 1.0 של FerrisPad
  יצאה ב-2026" reads in the right order (left-aligned). On Windows, GDI
  draws with a left-to-right base, so the same line shows its Hebrew and
  Latin runs in left-to-right order (the Hebrew that follows
  "FerrisPad" is drawn to its right, not its left). A reader of Hebrew reads it as scrambled.
- **The cursor is in the wrong place** inside right-to-left text, on all three platforms:
  after the 3rd letter of "مرحبا بالعالم" it is drawn 3 letter widths
  from the *left* edge, inside the last word; at the line's end it is drawn
  at the right edge, where the line visually *starts*.
- **A selection garbles the line**, on all three: selecting the first Arabic
  word draws that word at the left in the selection colour and repeats it
  next to it ("مرحبا" twice); a selection over "FerrisPad" on line 3 shows
  "هذا" twice and cuts "الإصدار". Hebrew and Persian lines do the same.
  The text itself is not changed: only its drawing.
- **A click lands on the wrong letter** (same cause as the cursor; not shot).
- **Linux only: Arabic-script lines are drawn below their line and cut.**
  With the container's stock fonts, fontconfig falls back to Noto Nastaliq
  Urdu for Arabic and Persian letters (no Arabic font is preferred for
  monospace), a very tall font: the Arabic and Persian lines are almost
  invisible, only the tops of the letters show. With Noto Sans Arabic
  preferred (Fedora's default; `rtl-today-sans-arabic.sh`), the lines are
  readable but still sit a few pixels low, and the dots below the letters
  (ب, ي, the hamza of إ) are cut by the next line. Hebrew (Noto Sans
  Hebrew) is fine. Windows (Courier New) and macOS are not affected.
- **Not RTL, found on the way:** the status bar's `Col` and "N chars
  selected" count **bytes**, not characters (`src/ui/status_bar.rs:103-114`:
  `pos - line_start + 1`, `end - start`): selecting 16 characters of line 3
  says "22 chars selected", and the column after "هذا " is 8, not 5. This
  hits every non-ASCII text (é, ü, CJK), not only RTL.

### 2. Where it comes from (FLTK 1.4.5 in fltk-sys 1.5.24)

FerrisPad's Linux build uses FLTK's Cairo driver with Pango on X11 and
Wayland alike (`fltk-sys` `build/source.rs:110-112`: `FLTK_USE_PANGO=ON`,
`FLTK_GRAPHICS_CAIRO=ON` unless the `no-pango` feature).

**The text drivers** (one `fl_draw()` call = one string, shaped and
reordered by the platform, base direction its own):

| Platform | Draw | Width | Base direction |
|---|---|---|---|
| Linux (X11 + Wayland) | `Fl_Cairo_Graphics_Driver::draw` (`drivers/Cairo/Fl_Cairo_Graphics_Driver.cxx:1365-1376`): `pango_layout_set_text` + `pango_cairo_show_layout`, at the primary font's ascent | `do_width_unscaled_` (`:1436-1444`), `pango_layout_get_extents` | Pango's default auto-dir: the first strong letter of the string |
| Windows (GDI) | `Fl_GDI_Graphics_Driver::draw_unscaled` (`drivers/GDI/Fl_GDI_Graphics_Driver_font.cxx:617-630`): `TextOutW`, default alignment | `GetTextExtentPoint32W` (`:368-386`) | left to right (no `TA_RTLREADING` / `ETO_RTLREADING`); Windows' own shaping still joins and reorders the runs |
| macOS (Quartz) | `draw_CoreText` (`drivers/Quartz/Fl_Quartz_Graphics_Driver_font.cxx:618-640`): `CTLineCreateWithAttributedString` + `CTLineDraw` | `width()` (`:302-320`), `CTLineGetTypographicBounds`; kerning off (`:464`) | Core Text's natural direction (first strong letter) |

**`fl_rtl_draw()`** (`FL/fl_draw.H:1015`) only anchors one string at its
right end: Cairo draws it at `x - width` (`Fl_Cairo_Graphics_Driver.cxx:1388`),
GDI with `TA_RIGHT | TA_RTLREADING` (`Fl_GDI_Graphics_Driver_font.cxx:648-676`),
Quartz at `x - w - dx` (`Fl_Quartz_Graphics_Driver_font.cxx:296`). No
layout, no cursor; `Fl_Text_Display` never calls it.

**`Fl_Text_Display` is a logical-order pixel machine.** `handle_vline()`
(`src/Fl_Text_Display.cxx:2051-2245`) does drawing, measuring and hit
testing in one loop over the line in buffer order:

- the x of a character is the width of the text *before it in the buffer*
  (`string_width()` of the logical prefix, `:2148-2150`, `:2203`);
- the line is cut into pieces at every style change and tab
  (`:2132`): syntax colours, the selection, the highlighted range; each
  piece is one `fl_draw()` at its logical x (`draw_string()`, `:2346`,
  `fl_draw` at `:2450`), so a right-to-left run is reversed *within each
  piece* but the pieces stay left to right;
- for a selection change inside one style (STR #2531, `:2140-2160`), it
  draws the whole text since the style's start, clipped to the piece's x
  range: with reordered text the clip window shows the wrong part, which is
  the duplicated word in the shots;
- the cursor is at `position_to_xy()` → `handle_vline(GET_WIDTH, …)`
  (`:1100-1128`), a click goes through `xy_to_position()` → `find_x()`
  (`:2755`, `:2256-2280`), Up/Down keep the logical x (`:1366-1414`):
  all logical prefixes;
- the line box is `mMaxsize`, the primary font's height (`:533`), the
  baseline `Y + mMaxsize - fl_descent()` (`:2444`); on X11 each line is
  clipped to it (`:2447-2449`, `text_display_can_leak`). Pango lays out a
  piece with a taller fallback font with its own, larger ascent, so those
  glyphs land lower and are cut: the Linux-only clipping above.

Nothing in `Fl_Text_Display` / `Fl_Text_Editor` / `Fl_Text_Buffer`
mentions bidi or a direction. Upstream: FLTK issue
[#1063](https://github.com/fltk/fltk/issues/1063) ("Middle Eastern
languages", open since 2024-09) is about mirrored layouts; for text
editing, FLTK's Manolo proposed `Fl_Native_Input` / `Fl_Native_Input_Multiline`
(fltk.coredev, 2025-05-05; discussion #1174), a widget that hosts each
platform's native text view, "Without these classes, FLTK draws correctly
right-to-left text but is terribly buggy when attempting to input, edit or
select such text." It is not in FLTK 1.4.5, and a native plain-text view
would not carry FerrisPad's highlighting, gutter, diff view or large-file
modes.

### 3. Ctrl + Right Shift / Ctrl + Left Shift

Throwaway probe on `proto/T0222-shift-keys` (never merged): the editor's
`handle` logs every Shift/Ctrl `KeyDown`/`KeyUp` with `app::event_key()`,
`event_state()` and `app::event_key_down(Key::ShiftL / ShiftR)` to
`<temp dir>/t0222-keys.log` and the window title.

| Platform | `event_key()` on Right Shift | `event_key_down(ShiftR)` | Source | Checked |
|---|---|---|---|---|
| Linux X11 | `ShiftR` | true | the X keysym (`Fl_x.cxx`) | probe in the container's Xvfb: `KeyDown key=ShiftR ctrl=true down(ShiftR)=true` |
| Linux Wayland | `ShiftR` | true | the xkb keysym (`drivers/Wayland/Fl_Wayland_Screen_Driver.cxx:695-697`) | source only (shoot.sh runs X11) |
| Windows | **`ShiftL`** for both Shifts | true for Right, false for Left | `Fl_win32.cxx:1112` maps `VK_SHIFT` to `FL_Shift_R` only with the extended-key bit (`:1498`, lParam bit 24); Right Shift is not an extended key (it has its own scan code, 0x36), so it is always `FL_Shift_L`. `Fl::event_key(FL_Shift_R)` is `GetKeyState(VK_RSHIFT)` (`Fl_get_key_win32.cxx:92`, `:119-121`), which is right | probe in winvm (ARM64 build), Shift keys sent by `SendInput` with their scan codes: Right Shift gave `KeyDown key=ShiftL ctrl=true down(ShiftL)=false down(ShiftR)=true`, Left Shift `down(ShiftL)=true down(ShiftR)=false` |
| macOS | `ShiftR` | **never true**; `event_key_down(ShiftL)` is true while either Shift is down | `flagsChanged:` (`Fl_cocoa.mm:2676-2697`) sends `FL_KEYBOARD` / `FL_KEYUP` with `macKeyLookUp[keyCode]`, `kVK_RightShift` → `FL_Shift_R` (`Fl_get_key_mac.cxx:214`); the key-state query folds both Shifts into one | probe on the real Mac, the user's own keys (log `~/.cache/ferrispad-uitest-T0222/macos/t0222-keys.log`, 119 lines): Ctrl + Right Shift gave `KeyDown key=ShiftR ctrl=true down(ShiftL)=true down(ShiftR)=false` and `KeyUp key=ShiftR ctrl=true` |

So the shortcut is doable on every platform, but no single FLTK call tells
the side everywhere: `event_key()` is wrong on Windows, `event_key_down()`
is wrong on macOS, both are right on X11. The rule that works on all
three: the Shift is the right one when
`event_key() == Key::ShiftR || event_key_down(Key::ShiftR)`, read at the
Shift's `KeyDown` (on Windows `down(ShiftR)` is already false at `KeyUp`).
Every `KeyUp` reaches the editor's `handle` six times on every platform
(FLTK sends an unused key event on to other widgets), so a handler must
not count events. Two details for the implementation:

- remember the side at the Shift's `KeyDown`, act on its **release**, and
  only if no other key went down in between, or Ctrl+Shift+S, Ctrl+Shift+Z … would also flip the
  direction;
- on Windows, Ctrl+Shift is also the default "switch keyboard layout"
  hotkey when several layouts are installed (as for most Arabic, Hebrew and
  Persian users); Notepad shares it, so this is expected, but it is worth a
  line in the docs.

Windows 11's own Notepad (the app on the 26H2 ARM64 VM, with the
formatting toolbar) did **not** switch to right-to-left on Ctrl + Right
Shift sent the same way (shots `notepad-ltr` / `notepad-rtl`); the same
SendInput reached FerrisPad's probe. So the shortcut #446 describes is
the classic Notepad's (Win32 Edit controls have it); whether the new app
has it in another build or by another path was not checked further.

### 4. Options

| | What the user gets | Size | Risks | Platforms |
|---|---|---|---|---|
| **A. Nothing for RTL now** (but the two small fixes below) | readable Arabic on Linux, right column numbers | S each | none new | all |
| **B. Right alignment only** | lines start at the right margin; order, cursor, selection and clicks stay as wrong as today | M: `Fl_Text_Display` has no alignment, `handle_vline` is C++, so it needs a patched FLTK (below) for a cosmetic result | looks fixed, is not; a reviewer would call it misleading | all, through the patch |
| **C. Patch FLTK's `Fl_Text_Display` for bidi** (a vendored `fltk-sys` / cfltk fork): per visual line, run the Unicode bidi algorithm with a chosen paragraph direction (Ctrl+Shift), draw visual runs right-aligned, and map logical ↔ visual for the cursor, selection rectangles, clicks, Up/Down and the STR #2531 path | real RTL editing | XL: several weeks; C++ in FLTK's most complex widget, plus a bidi library in C (fribidi on Linux; on Windows Uniscribe `ScriptItemize`/`ScriptLayout`; on macOS Core Text) or our own UBA | a fork to rebase at every fltk-rs release (fltk-sys moves monthly); three text drivers measure differently (kerning off on Quartz); regressions in every file, not only RTL; large-file and wrap paths; upstreaming is uncertain (FLTK prefers native widgets, §2) | all, one platform at a time |
| **D. FerrisPad's own text view in Rust** (a custom-drawn widget replacing `Fl_Text_Editor` for drawing and hit testing, with `unicode-bidi` and the platform shaper through FLTK's `fl_draw` per run) | real RTL editing, under our control | XXL: the editor, gutter, highlight, wrap, diff/split, large-file modes, IME and accessibility all sit on `Fl_Text_Display` today | the biggest regression surface in the app; memory and 0%-idle goals to re-prove | all |
| **E. A native RTL view for RTL documents** (upstream's `Fl_Native_Input_Multiline`, or our own `NSTextView` / Win32 Edit / GtkTextView) | Notepad's exact behaviour, in that view only | L, and not available in FLTK 1.4.5 | no highlighting, gutter or FerrisPad features in that view; GTK is a runtime dependency we refuse (single binary, PHILOSOPHY.md) | Windows and macOS; Linux needs GTK |

### 5. Recommendation

**A now, and C only as a deliberate project.** The honest answer to #446
today is: FerrisPad shapes and shows Arabic, Hebrew and Persian, but it
cannot edit them right to left yet, because FLTK's text editor has no
bidi layout; B would hide that, D and E cost more than the rest of 1.0.
Concretely:

1. Fix the Linux clipping of Arabic-script lines (S–M): find whether the
   line height can account for the fallback font (FerrisPad's line
   spacing, or a fontconfig preference for a sane Arabic fallback when the
   editor font has none), first with a red screenshot from
   `rtl-today.sh`. A pure FLTK fix would be part of C.
2. Fix the status bar's byte counts (S): `Col` and "chars selected" in
   characters (`buf.count_displayed_characters` or UTF-8 counting), with a
   unit test; it matters for every non-ASCII text.
3. Keep #446's RTL point open as a known limitation, and, if the user
   wants RTL editing for a later release, open C as an epic that starts
   with a spike: a patched `Fl_Text_Display` that draws one paragraph
   direction right-aligned with the cursor mapped, on Linux first, to
   measure the real cost before committing.

### 6. Follow-up tickets, drafted (opened only if the user picks them)

- **Arabic-script lines are cut on Linux** (bug, ui): Goal: an Arabic or
  Persian line in the editor shows whole, dots below included, with the
  default editor font. Red: `rtl-today.sh` and
  `rtl-today-sans-arabic.sh` shots. Affected: font setup
  (`src/app/domain/settings.rs` / `services/font_catalog.rs`), maybe
  FLTK.
- **The status bar counts bytes as characters** (bug, ui): Goal: `Col`
  and "N chars selected" count Unicode characters. Red: a unit test on a
  line with "هذا " / "é" (the status bar's text from a buffer and a
  position). Affected: `src/ui/status_bar.rs`.
- **Right-to-left paragraphs in the editor (spike)** (enhancement):
  Goal: measure option C on Linux with a patched FLTK: one paragraph
  direction per document toggled by Ctrl+Right/Left Shift
  (the side from `event_key()` or `event_key_down()`, §3, on release), lines right-aligned, the cursor and a
  selection drawn in the right place. Out of scope: shipping it.

### macOS

Shot on the real screen by the coordinator, with the user's OK (agents
must not open windows on the Mac): master's code (`ticket/T0222` at
`0131c5a`, docs only), a debug build, a fresh `HOME`, the steps of
`rtl-today.sh` with keys sent by System Events (`key down shift` for the
selections: `key code 124 using {shift down}` twice made FLTK delete the
selection, an artefact of the synthetic events; the user checked that
Shift+Right twice with the real keyboard selects two characters). Shots in
`~/.cache/ferrispad-uitest-T0222/macos/`, four of them on the PR page.

- Core Text shapes and reorders each piece like Pango: the base direction
  comes from the first strong letter (line 5 reads as on Linux).
- No clipping: the Arabic fallback fits the line.
- The cursor is at the left-to-right place, and a selection repeats text,
  as on Linux and Windows: line 3 shows "FerrisPad" twice; selecting the
  four Persian digits of line 6 shows "سلام" where "۱۲۳۴" should be.
- The status bar counts bytes here too: `Col 26` at the end of the
  13-letter line 2, "22 chars selected" for 16 letters of line 3.

**The Shift probe**, run by the user with the real keys. Recipe, from
this worktree: `git worktree add /tmp/fp-t0222-proto origin/proto/T0222-shift-keys`,
`cd /tmp/fp-t0222-proto && cargo build && HOME=$(mktemp -d) target/debug/FerrisPad docs/pr/scenarios/fixtures/rtl-mixed.txt`;
click in the text; press Ctrl + Right Shift, Ctrl + Left Shift, Right
Shift alone; then `cat "$TMPDIR/t0222-keys.log"`. Expected from the
source: `key=ShiftR` for the right one. Remove the worktree afterwards.

### Timings (M1 Pro)

- Linux build in the container: 1 min 53 s (warm Nix store); each
  `shoot.sh` run about 1 min.
- `release.yml` dispatched on `ticket/T0222` and `proto/T0222-shift-keys`
  for the ARM64 Windows builds (build only, nothing published): about
  25 min.
- `winvm.sh scenario` (boot, 11 shots, Notepad, shutdown): 3 min 57 s;
  the probe run about 3 min.
