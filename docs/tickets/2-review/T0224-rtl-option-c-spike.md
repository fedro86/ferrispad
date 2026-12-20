---
id: T0224
title: Spike right-to-left paragraphs in a patched FLTK text display, with the bidi levels from Rust
status: review
created: 2026-12-20
severity: ~
area: ui
release: 1.0.0
depends-on: [T0222]
issue: 453
---

## Goal

GitHub issue #446 asks for Windows Notepad's right-to-left reading order
(Ctrl + Right Shift). The T0222 study (PR #450) showed that FLTK 1.4.5's
`Fl_Text_Display` lays every line out in buffer order: Arabic, Hebrew and
Persian are shaped but start at the left margin, and the cursor, clicks
and selections are at the wrong place inside right-to-left text. On
2026-12-20 the user picked **option C** (patch FLTK's text display) and
wants full right-to-left support in 1.0.0, even if 1.0.0 comes later.

This spike measures option C on Linux before the implementation tickets
are opened: does a patched `Fl_Text_Display`, fed bidi levels computed in
Rust, edit one mixed Arabic/English paragraph right to left correctly, at
what cost to the code and to speed, and with today's drawing unchanged for
text with no right-to-left character?

## In scope

- **A pinned fork of fltk-rs** (`fltk-sys`, with its bundled FLTK 1.4.5),
  used through `[patch.crates-io]`, on a branch of its own. Record the
  fork's URL and commit, and the size of the patch.
- **A hook from FLTK to Rust** that returns a line's bidi levels (or its
  visual runs) for a paragraph direction, computed with the
  `unicode-bidi` crate. No fribidi, Uniscribe or Core Text bidi in C.
- **In `Fl_Text_Display`:** a document-wide paragraph direction (LTR or
  RTL); in RTL, lines are right-aligned and drawn as visual runs. The
  cursor (`draw_cursor`, `position_to_xy`), clicks (`xy_to_position`,
  `find_x`) and the selection (`draw_string`, without STR #2531's
  repeated text) are mapped between logical and visual order. A line
  with no right-to-left character in an LTR paragraph takes today's
  exact code path.
- **Toggle for the spike:** Ctrl + Right Shift sets RTL, Ctrl + Left
  Shift sets LTR, detected as T0222 Notes §3 found (`event_key()==ShiftR
  || event_key_down(ShiftR)` at the Shift KeyDown, acting on release only
  when no other key went down in between).
- **Measurements, written in the ticket:** the drawing time of a large
  LTR file (no RTL character) before and after the patch, which must be
  unchanged within noise; the same for the RTL fixture; a list of what
  works and what does not (Left/Right, Up/Down, Home/End, word wrap,
  tabs, highlighting colours inside an RTL run); a sized list of the
  implementation tickets that follow.

## Out of scope

- Shipping it: the spike lands only as a study (the ticket, the
  measurements and the shots), and the fork as a branch. The
  implementation tickets are opened from its results.
- Windows and macOS (one platform at a time, after Linux).
- A per-line or auto-detected direction; saving the direction in the
  session; a menu item.
- The status bar's counts (T0223) and the Linux clipping of Arabic-script
  lines: both ship in 1.0.0 with the RTL work, in tickets of their own.
- Upstreaming the patch to FLTK.

## How to test

### Build and tests (Linux host)

```bash
nix develop -c cargo build                    # the patched fltk-sys builds from source (FLTK through cmake)
scripts/gates.sh                              # fmt, clippy -D warnings, the tests on a private Xvfb
```

- The gates are green with the patched FLTK. The spike's own tests:
  - `app::services::bidi::tests` (unit): the runs of the fixture's lines
    by default and in a right-to-left paragraph, a Latin line, a tab
    (rule L1), an empty line, a line with no right-to-left character
    (`None`: FLTK's own path), and the C hook's int triples, its "more
    room" answer and its -1 for bytes that are not UTF-8;
  - `ui::rtl_toggle::tests` (unit): Ctrl + Right Shift and Ctrl + Left
    Shift on release, Windows' Right Shift reported as Left, another key
    in between cancels, no Ctrl or an Alt does nothing, auto-repeat;
  - `tests/rtl_layout_ui.rs` (UI, real X key events): Ctrl + Right Shift
    sets right to left; the Arabic line's start is at the right edge and
    its cursor positions go right to left; the Latin line is
    right-aligned; a click between two letters lands between them, a
    click left of the line gives its end; Left moves on in reading order;
    Ctrl + Left Shift with Z pressed in between changes nothing; Ctrl +
    Left Shift goes back, the Latin line where it was.

### Screenshots (never on the user's screen)

```bash
.agents/skills/new-pr/compare.sh docs/pr/scenarios/ltr-unchanged.sh ~/.cache/ferrispad-uitest-T0224/ltr-unchanged
.agents/skills/new-pr/compare.sh docs/pr/scenarios/editor.sh ~/.cache/ferrispad-uitest-T0224/editor
.agents/skills/new-pr/compare.sh docs/pr/scenarios/rtl-today-sans-arabic.sh ~/.cache/ferrispad-uitest-T0224/rtl-today --font 18
.agents/skills/new-pr/shoot.sh target/debug/FerrisPad ~/.cache/ferrispad-uitest-T0224/rtl docs/pr/scenarios/rtl-option-c.sh --theme light --font 18
# and rtl-option-c-code.sh, rtl-option-c-wrap.sh, rtl-option-c-nowrap.sh, light and dark
cd ~/.cache/ferrispad-uitest-T0224/ltr-unchanged && for f in before/*.png; do \
  nix shell nixpkgs#imagemagick -c magick compare -metric AE "$f" "after/${f#before/}" null:; echo " ${f#before/}"; done
```

- `ltr-unchanged` and `editor`: every pair is pixel-identical (AE 0).
- `rtl-today-sans-arabic`, by default (no shortcut pressed): the lines
  read in the same order as on `master`; the cursor sits at its real
  place inside right-to-left text, and a selection covers the selected
  letters, with no repeated text.
- `rtl-option-c*`, after Ctrl + Right Shift: lines right-aligned and
  read right to left; the cursor after the 3rd letter of line 2 is after
  the 3rd letter from the right; selections cover their letters; line 1
  (English) reads left to right inside the right-to-left paragraph.

### Drawing time

```bash
# the gates' isolation, a 1280x1024 Xvfb, on 2 pinned cores; <checkout> is
# the branch, or a master worktree with tests/draw_timing.rs and
# tests/support/{mod.rs,draw_timing.rs} copied in
runtime=$(mktemp -d) && chmod 700 "$runtime" && cd <checkout> && \
  taskset -c 6,7 env -u DISPLAY -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u DBUS_SESSION_BUS_ADDRESS \
  FLTK_BACKEND=x11 XDG_RUNTIME_DIR="$runtime" FERRISPAD_REQUIRE_UI_TESTS=1 \
  nix shell --flake-registry "" --inputs-from . nixpkgs#xvfb-run --command \
  xvfb-run -a -s "-screen 0 1280x1024x24" nix develop --command \
  cargo test --release --test draw_timing -- --ignored --nocapture       # and --test draw_timing_rtl on the branch
```

### Manual check (a person at the keyboard)

1. `XDG_CONFIG_HOME=$(mktemp -d) nix develop -c cargo run -- docs/pr/scenarios/fixtures/rtl-mixed.txt`
2. Press Ctrl + Right Shift: lines align right. Click inside an Arabic
   word: the caret lands where clicked. Shift+Left selects letters in
   reading order (Left moves on, Right moves back).
3. Press Ctrl + Left Shift: back to the default layout.

## Acceptance criteria

- [x] The fork, its pinned commit and the patch's size are recorded.
- [x] The bidi levels come from Rust (`unicode-bidi`) through a hook.
- [x] Before/after shots of the fixture by default and right to left,
      read edge by edge.
- [x] An LTR-only file draws pixel-identically, and its drawing time is
      unchanged within noise (numbers below).
- [x] What works and what does not, and the implementation tickets with
      sizes, are written below for the user to decide on.

## Affected files

- `Cargo.toml` (`[patch.crates-io]` to the fork, `unicode-bidi`),
  `Cargo.lock`, `THIRD-PARTY-NOTICES.md` (`unicode-bidi`).
- The fork: `Fl_Text_Display.H`, `Fl_Text_Display.cxx`,
  `Fl_Text_Editor.cxx`, cfltk's `cfl_text.h` / `cfl_text.cpp`, fltk-sys's
  `src/text.rs` and `build/source.rs`.
- `src/app/services/bidi.rs` (new: the hook), `src/ui/rtl_toggle.rs`
  (new: the shortcut), `src/ui/editor_container.rs` (installs both).
- Tests: `tests/rtl_layout_ui.rs`, `tests/draw_timing.rs`,
  `tests/draw_timing_rtl.rs`, `tests/support/draw_timing.rs`,
  `tests/support/x11.rs` (`press` / `release`).
- `docs/pr/scenarios/`: `ltr-unchanged.sh`, `rtl-option-c*.sh`,
  `_rtl-arabic-font.sh`, the fixtures `ltr-scripts.txt`, `rtl-code.rs`,
  `rtl-wrap.txt`, the README's rows.

## What was done

A spike on Linux, on branch `ticket/T0224`, tracked by issue #453 (part
of #446; #446 itself is not touched). Nothing of it is meant to land on
`master` as it is: its result is this ticket, the measurements and the
shots, and the fork as a branch.

**The fork.** The public repository
[`fedro86/fltk-sys-ferrispad`](https://github.com/fedro86/fltk-sys-ferrispad)
(the user's choice, 2026-12-20: a repository with just the crate),
branch `main`, with the upstream licenses (fltk-rs and cfltk MIT, FLTK
LGPL 2 with its static-linking exceptions) and a README saying where it
starts from:

- `dcb760a`: `fltk-sys` 1.5.24 exactly as published on crates.io
  (fltk-rs `fbc13b491ac5a4d2030cefde61d6659f714cedc4`, bundled FLTK
  1.4.5 and cfltk);
- `11bb759` and `340d1e7`: the patch;
- `40312b7`: the README only.

`Cargo.toml` pins it by commit, never by branch:
`[patch.crates-io] fltk-sys = { git =
"https://github.com/fedro86/fltk-sys-ferrispad", rev =
"40312b76ed4719a05035a5349d77870968dc5e3b" }` (a path patch has no
`source` in `Cargo.lock`, which `tests/third_party_notices.rs` refuses).

**The patch's size** (`git diff dcb760a 40312b7 -- fltk-sys`): 7 files,
+410 / −5 lines, of which `Fl_Text_Display.cxx` +327 / −5 (256 lines of
code, the rest comments and blank lines), `Fl_Text_Display.H` +36,
`Fl_Text_Editor.cxx` +4, cfltk +23, fltk-sys +20. On the FerrisPad side:
`bidi.rs` 278 lines (half of them tests), `rtl_toggle.rs` 174 (a third
tests), 12 lines in `editor_container.rs`. Unsafe: two FFI calls and the
hook's two slices, each with its `SAFETY` note.

**How it works.**

- `Fl_Text_Display::bidi_hook()` takes a C function that returns a
  visual line's runs (first byte, byte after the last, bidi level) in
  visual order. FerrisPad's is `app::services::bidi::bidi_hook`:
  `unicode_bidi::BidiInfo` and `visual_runs` (rules up to L2, L1's
  trailing whitespace included). No fribidi, Uniscribe or Core Text bidi.
- `handle_vline()`, FLTK's one function that draws, measures and hit
  tests a line, first asks `bidi_layout()`. A line goes on FLTK's own
  path, unchanged, when no hook is set, or in the default mode when no
  byte of it is 0xD6 or more (U+0590 and up: every right-to-left letter
  and mark); a line with such bytes but no right-to-left character
  (CJK, symbols) asks the hook, which answers 0, and goes on the same
  path. Otherwise the line is cut into pieces (one per visual run, cut
  again at each style change and each tab), measured, and placed from
  the paragraph's start edge: the left by default, the right
  (`text_area.w`) in a right-to-left paragraph; tab stops count from that
  edge.
- Drawing: one `fl_draw()` per piece, behind a direction mark (RLM for a
  right-to-left run, LRM otherwise) so Pango gives the piece the run's
  direction (mirrored brackets, neutrals). A selection or highlight change
  inside a piece does not cut it: the piece is drawn whole, clipped to
  each sub-range's visual x range, which is STR #2531's clip done in
  visual coordinates: Arabic letters keep joining across a selection
  edge, and no text is repeated.
- The cursor (`position_to_xy`) sits at the leading edge of the character
  after it (the trailing edge of the last one at the line's end),
  measured by prefix widths inside its piece. Clicks
  (`xy_to_position` → `handle_vline(FIND_INDEX)`) find the piece under
  the pointer and `find_x()` inside it, mirrored in a right-to-left
  piece; outside the line, its nearest visual edge. Up/Down keep the
  visual x (`cursor_x_from_zero`).
- `Fl_Text_Editor::handle_key()` swaps Left and Right in a right-to-left
  paragraph: Left moves on in reading order. Home/End stay logical (the
  line's start is at the right).
- Two paragraph modes, `Fl_Text_Display::paragraph_rtl()`:
  - **default** (changed from the draft's "LTR"): each line in its own
    direction, from its first strong letter (UBA P2–P3), laid out from
    the left. On `master`, Pango already reordered a whole line by its
    first strong letter (T0222 §1), so the default look does not change
    (the `rtl-today` shots read in the same order before and after); what
    changes is that the cursor, clicks and the selection now follow it. A
    strict left-to-right paragraph (Notepad's, and `master`'s order on
    Windows) would reorder Arabic-first lines on Linux and macOS: the
    `rtl-today` comparison of the first build showed it, so the default
    was changed. It is one line in `bidi.rs` (`rtl.then(Level::rtl)`).
  - **right to left**: Ctrl + Right Shift (`rtl_toggle`, T0222 §3's
    rule: the side read at the key press, acting on the release when no
    other key went down). Ctrl + Left Shift goes back to the default.

## Measurements

### LTR text unchanged

- **Pixel-identical**: `compare.sh` of `ltr-unchanged.sh` (Latin with
  accents, Greek, Cyrillic, CJK, symbols, an emoji, tabs; as opened, the
  cursor in the CJK line, a three-line selection) and `editor.sh`
  (`hello.rs` highlighted, the View menu, the Find dialog), light and
  dark: 12 pairs, every one `AE 0` (`magick compare -metric AE`).
- **Drawing time**, `tests/draw_timing.rs` (release, the main window at
  1100x740, 200 pages of 25 lines drawn one after the other, timed to
  `XSync`; 7 rounds after a warm-up; the gates' private Xvfb at
  1280x1024x24, pinned to 2 cores), ms per page, fastest round / median:

  | File (200 pages) | master, 3 runs | branch, 3 runs | Change |
  |---|---|---|---|
  | `ltr-code`: 12,000 lines of Rust, accented Latin in comments (FLTK's own path at once) | 4.65 / 4.73, 4.87 / 4.88, 4.87 / 4.96 | 4.88 / 4.89, 4.87 / 4.89, 4.88 / 4.93 | none within noise (runs 2 and 3: 4.87 both) |
  | `ltr-cjk`: 6,000 lines of CJK, symbols and Greek (bytes over 0xD6: the hook is asked, answers 0) | 7.77 / 7.91, 9.28 / 9.39, 9.30 / 9.45 | 9.55 / 9.57, 9.49 / 9.62, 9.50 / 9.57 | about +2 % (runs 2 and 3), the hook's call per line |
  | `rtl-fixture`, default mode: `rtl-mixed.txt` ×750 (6 of its 8 lines take the bidi path) | 5.80 / 5.85, 6.67 / 6.73, 6.69 / 6.75 | 7.10 / 7.14, 7.26 / 7.31, 7.10 / 7.30 | about +7 % |

  Run 1 of `master` was faster than every other run (the machine was
  shared with other builds; the load average fell from 5 to 1.4 over the
  six runs), so runs 2 and 3, alternated master/branch at the same load,
  are the comparison. An earlier series, at a higher load, gave the same
  picture (`ltr-code` 4.61–4.71 on the branch, 4.75–5.78 on `master`).

### Right-to-left

`tests/draw_timing_rtl.rs`, the branch after Ctrl + Right Shift, same
setup, fastest / median ms per page, two runs:

- `rtl-fixture` in a right-to-left paragraph (every line on the bidi
  path): 6.16 / 6.25 and 6.48 / 8.20;
- `ltr-code` in a right-to-left paragraph (12,000 lines of Rust, every
  line on the bidi path, right-aligned): 6.22 / 6.28 and 6.21 / 6.28,
  about +28 % over the default mode's 4.87: the hook, the pieces'
  measuring and a `position_style()` per byte, for every line. A layout
  cache (implementation ticket 2) is where that would be won back.

- **Binary size**: `cargo build --release`, 15,847,664 bytes on `master`,
  15,944,904 on the branch: +97,240 bytes (+0.6 %), `unicode-bidi`'s
  tables and the patch.

### What works (Linux, X11, Pango)

- Ctrl + Right Shift / Ctrl + Left Shift (real X events in
  `rtl_layout_ui.rs`, and `key ctrl+Shift_R` in the scenarios).
- Lines right-aligned and in visual order: Arabic, Hebrew, Persian with
  Persian digits, Latin words and numbers inside them (`FerrisPad 2.0`,
  `notes.txt`, `1.0.0`), a Latin line inside a right-to-left paragraph.
- The cursor at its visual place (after the 3rd letter from the right,
  the line's end at the left, inside an Arabic word of a Latin line);
  Home/End (logical: the start at the right).
- Left/Right: Left moves on in reading order in a right-to-left
  paragraph; Shift+Left selects in reading order.
- Up/Down keep the visual x (`cursor-down`).
- Clicks land between the letters clicked (`click-ar`, and the UI test).
- Selections: the selected letters only, no repeated text (STR #2531's
  repeat is gone, by default too), Arabic joining kept across the
  selection's edge.
- Word wrap: FLTK still chooses the wrap points in logical order (as the
  UBA does), and each visual line is reordered and right-aligned
  (`rtl-option-c-wrap`).
- Tabs: stops counted from the right edge in a right-to-left paragraph
  (`rtl-option-c-code`).
- Highlighting colours inside right-to-left runs (an Arabic comment and
  string in Rust, `rtl-option-c-code`).
- A CRLF file: the CR stays out of the layout, the cursor after it is at
  the line's end.
- Every other text widget (the split view's panes, dialogs) gets the
  default mode's fixes too, since the hook is global (not shot).

### What does not work, or not yet

- **No word wrap, a right-to-left line wider than the window**: it runs
  off the left edge and cannot be scrolled to (`rtl-option-c-nowrap`):
  FLTK's horizontal scroll is anchored at the left.
- **Arabic-script lines are still cut at the bottom on Linux** (T0222
  §1, its own 1.0.0 ticket): the shots use Noto Sans Arabic
  (`_rtl-arabic-font.sh`) to be readable, and the dots below still clip.
- **The levels are resolved per visual line**, not per paragraph: in a
  wrapped paragraph, neutrals at a wrap point can resolve differently
  from the full UBA (rule L1 is per line, as it should be, but X1–I2 are
  not). A production version resolves the logical line once and
  reorders each visual line (L2).
- **One caret position, two visual places** at a run boundary (after
  `FerrisPad` in an Arabic line): the spike always draws it at the
  leading edge of the next character; no split caret, no affinity.
- **Left/Right are logical** (swapped in a right-to-left paragraph):
  inside `FerrisPad` in an Arabic line, Left moves the caret right on
  screen. Notepad's exact behaviour there was not checked.
- **The caret inside an Arabic word** is placed by measuring logical
  prefixes; a prefix shapes its last letter in final form, so the caret
  can be a pixel or two off the joined glyph's edge.
- **A style change inside an Arabic word** (a syntax colour) breaks the
  joining there, as today: each piece is shaped alone.
- **The direction is the editor widget's**, not the document's: it stays
  when switching tabs, is not saved in the session, has no menu item and
  no status bar sign; the split view's panes cannot be switched.
- **A CR-only (old Mac) file** is one FLTK line holding CRs; the bidi
  algorithm sees each CR as a paragraph end, and the spike lays those
  paragraphs out one after the other, left to right.
- **Not measured on Windows or macOS** (CI builds the patched FLTK there:
  at `1ef05b86` the Windows x64 build and macOS's build, clippy and tests
  were green; nothing was drawn or shot). On Windows GDI draws with a
  left-to-right base (`TextOutW`, T0222 §2): the direction mark may not be
  enough there, and `ETO_RTLREADING` per right-to-left piece is the likely
  fix. macOS's Core Text takes the base direction from the first strong
  character as Pango does, so the marks should work; kerning is off
  there. The Shift detection rule is already proven on all three (T0222
  §3).
- **The gutter and scrollbar stay where they are** (line numbers at the
  left, the scrollbar at the right): no mirrored chrome, as in Notepad.

## Implementation tickets (proposed, sizes: S ≤ 1 day, M 2–4 days, L 1–2 weeks)

1. **Make the fork a release dependency** (S): the repository and the
   pin exist since this spike (`fedro86/fltk-sys-ferrispad`); what is
   left is CI building it on the three platforms,
   `THIRD-PARTY-NOTICES.md`'s FLTK section naming the fork as the source
   of the modified FLTK (LGPL), and the rebase recipe for each fltk-sys
   bump in `docs/guides/BUILD_GUIDE.md`.
2. **Production bidi layout in `Fl_Text_Display`** (L): levels resolved
   per logical line and reordered per visual line; the line layout cached
   per visual line between draw and cursor calls (today every
   `position_to_xy` lays the line out again); C++ cleanup and FLTK-style
   comments; unit tests of the C++ layout through the C API.
3. **Caret and keys** (M): Left/Right (logical as now, or visual), Ctrl +
   Left/Right by words, Shift selections at run boundaries, the caret
   affinity at a run boundary, Home/End, Page Up/Down; double-click word
   selection in Arabic.
4. **Horizontal scrolling in a right-to-left paragraph** (M): a scroll
   offset anchored at the right edge, the scrollbar mirrored, the
   longest-line width with no word wrap.
5. **The direction per document** (M): stored on the document, applied
   on tab switch, saved in the session, Format → Reading Order (the
   menu item and its check), the status bar sign, the shortcuts in the
   shortcut registry, the split view's panes, and the docs (Windows'
   Ctrl+Shift layout switch, T0222 §3).
6. **Windows** (M–L): right-to-left pieces drawn with right-to-left
   reading (`ETO_RTLREADING` / `fl_rtl_draw`), measured the same way, the
   shots in winvm, the Shift side from `event_key_down(ShiftR)`.
7. **macOS** (M): Core Text with the marks, kerning, the Shift side from
   `event_key()`, shots on the real Mac by the user.
8. Already planned for 1.0.0, unchanged: **Arabic-script lines cut on
   Linux** (S–M) and **the status bar's counts** (T0223, S).

Total for full right-to-left support on the three platforms, by these
sizes: about 5–8 weeks of work, with 2 and 6 the largest risks.

## Open questions for the user

1. **The fork's home**: settled on 2026-12-20, a public repository with
   just the crate, `fedro86/fltk-sys-ferrispad` (see *What was done*).
2. **The default mode**: each line in its own direction (the spike,
   `master`'s look on Linux and macOS) or a strict left-to-right
   paragraph (Notepad, `master`'s order on Windows), and so what Ctrl +
   Left Shift does.
3. **Left/Right in a right-to-left paragraph**: logical (the spike) or
   visual.
4. **Upstreaming**: out of scope here; FLTK prefers native widgets for
   right-to-left editing (T0222 §2), so the fork is likely for good.
5. **What lands on `master`**: the spike's code as the first step of
   ticket 1 below, or only its findings (this ticket, the scenarios and
   the timing tests), with the code kept on the branch for ticket 1.

## Notes

- Background, code paths by file and line, options and costs:
  `docs/tickets/3-done/T0222-rtl-reading-order-study.md`, Notes §1–§6, and
  *The user's decision (2026-12-20)*.
- Known costs from the study: the fork must be rebased at each fltk-sys
  bump; the caret inside an Arabic word is placed by measuring prefixes
  (FLTK gives no glyph positions); the three text drivers measure
  differently (kerning is off on Quartz).
- Part of #446. Runs in parallel with T0221 (encoding).
- 0% CPU when idle holds: the layout runs only inside FLTK's own draw,
  cursor and click calls; nothing is cached or scheduled. Single binary:
  `unicode-bidi` is pure Rust, the patch is in the statically linked
  FLTK.
