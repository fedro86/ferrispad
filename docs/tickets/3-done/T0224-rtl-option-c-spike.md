---
id: T0224
title: Spike right-to-left paragraphs in a patched FLTK text display, with the bidi levels from Rust
status: done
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

The code lives on branch **`spike/T0224-rtl-code`** (`82eb485b`, see
*The user's decisions*); this branch keeps the findings only and builds
on the stock `fltk-sys` from crates.io. Every step below that needs the
patched FLTK runs in a checkout of the code branch:

```bash
git worktree add ../t0224-rtl-code origin/spike/T0224-rtl-code   # or any checkout of that branch
```

### Build and tests (Linux host)

```bash
scripts/gates.sh            # here: fmt, clippy -D warnings, the tests on a private Xvfb, stock fltk-sys
                            # tests/draw_timing.rs builds, and is #[ignore] (a measurement)
# in the code branch's checkout:
nix develop -c cargo build  # the patched fltk-sys builds from source (FLTK through cmake)
scripts/gates.sh            # green with the patched FLTK, the spike's own tests included
```

- On the code branch the gates are green with the patched FLTK (CI too,
  on Linux x64 and arm64, Windows x64 and macOS, at `82eb485b`). The
  spike's own tests, all on the code branch:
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

From the code branch's checkout (the `rtl-option-c*` scenarios and
`_rtl-arabic-font.sh` live there):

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
  letters, with no repeated text. The pieces of a mixed line sit on
  different baselines (`rtl-plain-light` differs from `master` in 1731
  pixels): a known defect, see *What does not work*.
- `rtl-option-c*`, after Ctrl + Right Shift: lines right-aligned and
  read right to left; the cursor after the 3rd letter of line 2 is after
  the 3rd letter from the right; selections cover their letters; line 1
  (English) reads left to right inside the right-to-left paragraph.

### Drawing time

```bash
# the gates' isolation, a 1280x1024 Xvfb, on 2 pinned cores; <checkout> is
# this branch or master once it lands (the "before", stock fltk-sys), or
# the code branch's checkout (the "after", with draw_timing_rtl too)
runtime=$(mktemp -d) && chmod 700 "$runtime" && cd <checkout> && \
  taskset -c 6,7 env -u DISPLAY -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u DBUS_SESSION_BUS_ADDRESS \
  FLTK_BACKEND=x11 XDG_RUNTIME_DIR="$runtime" FERRISPAD_REQUIRE_UI_TESTS=1 \
  nix shell --flake-registry "" --inputs-from . nixpkgs#xvfb-run --command \
  xvfb-run -a -s "-screen 0 1280x1024x24" nix develop --command \
  cargo test --release --test draw_timing -- --ignored --nocapture       # and --test draw_timing_rtl on the code branch
```

### Manual check (a person at the keyboard)

1. In the code branch's checkout:
   `XDG_CONFIG_HOME=$(mktemp -d) nix develop -c cargo run -- docs/pr/scenarios/fixtures/rtl-mixed.txt`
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

On this branch (what lands on `master`, the findings):

- This ticket.
- `tests/draw_timing.rs` and `tests/support/draw_timing.rs` (the drawing
  time of the main editor, `#[ignore]`; they build and run on the stock
  `fltk-sys`: they were the "before" of the measurements),
  `tests/support/mod.rs`.
- `docs/pr/scenarios/`: `ltr-unchanged.sh` and its fixture
  `ltr-scripts.txt`, the README's row.

On branch `spike/T0224-rtl-code` only (`82eb485b`, removed here because
they need the patched FLTK or drive its shortcut):

- `Cargo.toml` (`[patch.crates-io]` to the fork, `unicode-bidi`),
  `Cargo.lock`, `THIRD-PARTY-NOTICES.md` (`unicode-bidi`).
- `src/app/services/bidi.rs` (the hook), `src/ui/rtl_toggle.rs` (the
  shortcut), `src/ui/editor_container.rs` (installs both), the two
  `mod` lines.
- Tests: `tests/rtl_layout_ui.rs`, `tests/draw_timing_rtl.rs`,
  `tests/support/x11.rs` (`press` / `release`).
- `docs/pr/scenarios/`: `rtl-option-c.sh`, `rtl-option-c-code.sh`,
  `rtl-option-c-wrap.sh`, `rtl-option-c-nowrap.sh`, `_rtl-arabic-font.sh`,
  the fixtures `rtl-code.rs` and `rtl-wrap.txt`, their README rows.

In the fork, `fedro86/fltk-sys-ferrispad`: `Fl_Text_Display.H`,
`Fl_Text_Display.cxx`, `Fl_Text_Editor.cxx`, cfltk's `cfl_text.h` /
`cfl_text.cpp`, fltk-sys's `src/text.rs` and `build/source.rs`.

## The user's decisions (2026-12-20)

1. **The fork's home** (open question 1): a public repository with just
   the crate, `fedro86/fltk-sys-ferrispad`, pinned by URL and rev.
2. **The default mode** (open question 2): each line takes its own
   direction, from its first strong letter, as the spike does, and the
   same on all three platforms (on Windows that changes `master`'s order,
   which is a strict left-to-right paragraph there today: ticket 6).
   Ctrl + Left Shift returns to that mode; Ctrl + Right Shift forces a
   right-to-left paragraph.
3. **Left/Right in a right-to-left paragraph** (open question 3):
   **visual**. Left always moves the caret left on screen, also across an
   embedded English word. The spike's logical swap is replaced in
   implementation ticket 3, resized below.
5. **What lands on `master`** (open question 5): only the findings. The
   code stays on branch `spike/T0224-rtl-code` (`82eb485b`, pushed, no
   PR) for implementation tickets 1 and 2; `ticket/T0224` removes the
   `[patch.crates-io]` pin, the Rust hook, the toggle and everything that
   needs the patched FLTK, in new commits.
6. **The override defect** (2026-12-27; *What does not work*, explicit
   overrides): confirmed as a normal correctness bug, not a security
   defect. Ticket 2 fixes it.
7. **Visible bidi controls** (2026-12-27): ticket 2 also gives the
   editor a way to show the bidi control characters, which are invisible
   today and can make a source file read differently from what it says
   ("Trojan Source").

Open question 4 (upstreaming) stays open.

The user approved the PR and its merge on 2026-12-27.

## What was done

A spike on Linux, on branch `ticket/T0224`, tracked by issue #453 (part
of #446; #446 itself is not touched). Only its findings land on
`master` (the user's decision 5 below): this ticket, the LTR timing test
and the `ltr-unchanged` scenario. The code, as it was measured and shot,
is branch `spike/T0224-rtl-code` at `82eb485b` (no PR), where
implementation tickets 1 and 2 start; `ticket/T0224` removed it in new
commits, so `master` stays on the crates.io `fltk-sys`.

**The fork.** The public repository
[`fedro86/fltk-sys-ferrispad`](https://github.com/fedro86/fltk-sys-ferrispad)
(the user's choice, 2026-12-20: a repository with just the crate),
branch `main`, with the upstream licenses (fltk-rs and cfltk MIT, FLTK
LGPL 2 with its static-linking exceptions) and a README saying where it
starts from:

- `dcb760a`: `fltk-sys` 1.5.24 from crates.io (fltk-rs
  `fbc13b491ac5a4d2030cefde61d6659f714cedc4`, bundled FLTK 1.4.5 and
  cfltk), **not byte for byte** (found in review, checked against the
  `.crate` file, sha256 `1c4875e0…` as in `Cargo.lock`):
  `cfltk/fltk/src/Fl_win32.cxx` already has fltk-sys's own
  `cfltk/fltk.patch` applied, and the 13 `Makefile`s under
  `cfltk/fltk/` are missing (the crate has 1656 files, `dcb760a` 1643;
  re-review). The built library is
  the same: `build/source.rs` applies that patch on Windows anyway (its
  `git apply` failure on a patched file is ignored), `Fl_win32.cxx` is
  compiled only on Windows, and cmake reads none of the missing files;
- `11bb759` and `340d1e7`: the patch;
- `40312b7`: the README only; `74f7e21` and `7141dc8`: the README
  corrected about `dcb760a`, no code change.

The code branch pins `40312b7`; `74f7e21` and `7141dc8` differ from it
in the README only, so the pin needs no change.

`Cargo.toml` pins it by commit, never by branch:
`[patch.crates-io] fltk-sys = { git =
"https://github.com/fedro86/fltk-sys-ferrispad", rev =
"40312b76ed4719a05035a5349d77870968dc5e3b" }` (a path patch has no
`source` in `Cargo.lock`, which `tests/third_party_notices.rs` refuses).

**The patch's size** (`git diff dcb760a 40312b7 -- fltk-sys`): 7 files,
+410 / −5 lines, of which `Fl_Text_Display.cxx` +327 / −5 (256 lines of
code, the rest comments and blank lines), `Fl_Text_Display.H` +36,
`Fl_Text_Editor.cxx` +4, cfltk +23, fltk-sys +20. On the FerrisPad side:
`bidi.rs` 276 lines at `82eb485b` (half of them tests), `rtl_toggle.rs`
174 (a third tests), 12 lines in `editor_container.rs`. Unsafe: three FFI
calls (`set_bidi_hook`, `set_paragraph_rtl`, `paragraph_rtl`) and the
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
    first strong letter (T0222 §1), so the default mode keeps `master`'s
    **order** (the `rtl-today` shots read in the same order before and
    after), and the cursor, clicks and the selection now follow it. The
    **look** does change on every line that holds a right-to-left letter
    (found in review): each piece is its own `fl_draw()`, so its own Pango
    layout, placed by its own font's ascent, so the pieces of one line
    sit on different baselines and the spacing at run boundaries changes
    (see *What does not work*, and ticket 2). A
    strict left-to-right paragraph (Notepad's, and `master`'s order on
    Windows) would reorder Arabic-first lines on Linux and macOS: the
    `rtl-today` comparison of the first build showed it, so the default
    was changed. It is one line in `bidi.rs` (`rtl.then(Level::rtl)`).
  - **right to left**: Ctrl + Right Shift (`rtl_toggle`, T0222 §3's
    rule: the side read at the key press, acting on the release when no
    other key went down). Ctrl + Left Shift goes back to the default.

## Measurements

"The branch" below is the code as it was measured, now branch
`spike/T0224-rtl-code` (the fltk-sys code is the same at `82eb485b`).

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
  paragraph; Shift+Left selects in reading order (logical; the user chose
  visual movement, ticket 3).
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

- **The pieces of one line sit on different baselines**, in every mode,
  on every line with a right-to-left letter, in every text widget (found
  in review). Each piece is drawn by its own `fl_draw()` (fork
  `Fl_Text_Display.cxx`, the `DRAW_LINE` branch of `handle_vline_bidi`),
  so by its own Pango layout, placed by the ascent of the font Pango picks
  for it. On `master` the whole line is one layout with one baseline. In
  `rtl-today-sans-arabic.sh` at font 18, by default (no shortcut),
  `master` against `838600e`: `rtl-plain-light` differs in 1731 pixels
  (`magick compare -metric AE`; 1700 in dark), and the reviewer's run of
  `rtl-today.sh` at the default font gives 1069. Line 3's Latin sits
  higher than its Arabic and the gap between `FerrisPad` and `هذا` shrinks;
  line 5's Hebrew sits above `1.0`; line 7's `notes.txt` and line 8's
  `Hello` and `world 42` sit above their Arabic. The right-to-left shots
  show the same. Ticket 2 draws a line's pieces on one baseline.
- **Explicit overrides are drawn in logical order** (found in review):
  RLO … PDF (U+202E … U+202C) and LRO … PDF. `unicode-bidi` gives the
  overridden letters their level (`cd` in `ab<RLO>cd<PDF>ef` at level 1), but the
  piece is drawn behind an RLM, which sets Pango's base direction and does
  not reverse strong letters: "left <RLO>WXYZ<PDF> right" shows `left WXYZ right`
  where `master` shows `left ZYXW right`. The caret and the selection
  follow the levels, so they are mirrored against glyphs that are not:
  selecting W and X highlights the glyphs `YZ`. The bytes are shown in
  logical order, which hides less than `master` does, so the reviewer
  triaged it as a correctness bug, not a security defect, and the user
  confirmed that on 2026-12-27 (decision 6). Ticket 2 draws each piece inside an
  override (RLO or LRO … PDF) instead of a mark: a piece is one resolved
  level, so an override gives exactly the algorithm's order.
- **Long lines are slow, and their memory grows with the line** (found
  in review). The hook runs the bidi algorithm on the whole visual line
  at every draw, every `position_to_xy` (which copies the whole line
  first), every Up/Down and every `measure_vline`, twice when the line
  has more than 32 runs; the C side then allocates `(len + 1)` pieces of
  about 40 bytes, about 40 bytes per byte of the line, at each call. The
  reviewer's bench of the same `unicode-bidi` 0.3.18 calls (release, a
  loaded machine): a 10 MB line takes about 1.4 s per call, by default
  or right to left; a 100 MB line 9.8 s by default and 15.8 s right to
  left (5.5 million runs), at about 790 MB of peak memory. A one-line
  minified JSON or log of 10–100 MB with one Arabic word would freeze for
  seconds on each keystroke (FerrisPad opens files up to 1.9 GiB).
  Ticket 2 caches the layout per line, allocates pieces by run count,
  and bounds huge lines.
- **Left-to-right lines pay a copy too** (found in review, not timed):
  `position_to_xy` and Up/Down copy and scan the whole visual line
  (`bidi_x`) before FLTK's own prefix copy, on every line, left to right
  included. The pixels and the draws are unchanged (`ltr-unchanged`,
  `draw_timing`), but cursor moves on long lines cost more. Ticket 2's
  cache removes the copy.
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
  screen. Notepad's exact behaviour there was not checked. The user chose
  visual movement (decision 3): implementation ticket 3.
- **The caret inside an Arabic word** is placed by measuring logical
  prefixes; a prefix shapes its last letter in final form, so the caret
  can be a pixel or two off the joined glyph's edge.
- **A style change inside an Arabic word** (a syntax colour) breaks the
  joining there, as today: each piece is shaped alone.
- **The caret at the start of a right-to-left line** is flush with the
  editor's right border (x 1093–1098 of 1100 in the `wrap-rtl` shot).
- **Shift before Ctrl never toggles**: the shortcut is armed only when
  Ctrl is already down at the Shift press. Notepad was not compared.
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
  §3). **Linux on Wayland** was not checked either: the spike ran on X11
  only.
- **The gutter and scrollbar stay where they are** (line numbers at the
  left, the scrollbar at the right): no mirrored chrome, as in Notepad.

## Implementation tickets (proposed, sizes: S ≤ 1 day, M 2–4 days, L 1–2 weeks)

Tickets 1 and 2 start from branch `spike/T0224-rtl-code` (`82eb485b`),
which has the pin, the hook, the toggle and their tests.

1. **Make the fork a release dependency** (S): land the pin to
   `fedro86/fltk-sys-ferrispad` and `unicode-bidi` from the code branch
   (CI already builds it there on Linux x64 and arm64, Windows x64 and
   macOS); `THIRD-PARTY-NOTICES.md`'s FLTK section naming the fork as the
   source of the modified FLTK (LGPL); the LGPL 2 §2(b) notice that FLTK's
   COPYING (exception 3: changes under sections 1, 2 and 4) asks for, a
   prominent "changed by FerrisPad, and when" header in each modified FLTK
   file (`Fl_Text_Display.cxx`, `Fl_Text_Display.H`,
   `Fl_Text_Editor.cxx`; today they have only inline "fork, T0224"
   comments); the rebase recipe for each fltk-sys bump in
   `docs/guides/BUILD_GUIDE.md`, starting from the pristine unpacked
   `.crate` (not a cargo registry copy, see `dcb760a` above), then the
   patch.
2. **Production bidi layout in `Fl_Text_Display`** (L, at its top end
   with the review's findings): levels resolved per logical line and
   reordered per visual line; the line layout cached per line between
   draw and cursor calls (today every `position_to_xy` lays the line out
   again, and copies it), with the pieces allocated by run count, not by
   byte; a bound for huge lines (a byte limit above which a line falls
   back to FLTK's own path, or the layout of the visible part only), with
   a timing test on a 10 MB line; one baseline for all the pieces of a
   line, and the spacing at run boundaries as one layout gives it; each
   piece drawn inside an override (RLO or LRO … PDF) instead of a mark,
   so explicit overrides show in the algorithm's order; the hook's runs
   checked on the C side, increasing, disjoint and inside the line, the
   line falling back to FLTK's own path otherwise (fail closed: today an
   overlapping run would overflow the piece array; FerrisPad's hook cannot
   return one, but the C side takes the runs as untrusted); C++ cleanup
   and FLTK-style comments; unit tests of the C++ layout through the C
   API. The default mode is each line in its own direction (decision 2).
   Also **a way to show the bidi control characters** (decision 7): the
   embeddings, overrides and isolates with their ends (U+202A–U+202E,
   U+2066–U+2069) and the marks (U+200E, U+200F, U+061C) get a visible
   sign in the editor's text. It is drawing only: the file's bytes, a
   copy and a save stay as they are, and the caret and the selection
   step over the sign as one character. To settle in ticket 2, with
   shots for the user's OK: the look of the sign, and whether it is
   always on or a View item (the marks are ordinary in Arabic and Hebrew
   text; overrides are rare). A test line for each character, and one in
   the "Trojan Source" style.
3. **Caret and keys** (L, was M: decision 3 makes Left/Right visual):
   Left/Right move the caret to the visually adjacent position, across
   run boundaries and through an embedded English word (Left always goes
   left on screen), by grapheme cluster (Arabic ligatures such as لا, combining marks);
   Shift+Left/Right extend the one logical selection to the new caret,
   which can look split on screen at a run boundary; the caret affinity
   at a run boundary (which of its two visual places); Ctrl + Left/Right
   by words, visually too; Home/End, Page Up/Down; double-click word
   selection in Arabic. It needs ticket 2's layout cache to step from
   one visual position to the next. Unit tests of the stepping on
   `rtl-mixed.txt`'s lines, and UI tests with real key events.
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
   shots in winvm, the Shift side from `event_key_down(ShiftR)`. The
   default mode, each line in its own direction (decision 2), changes
   Windows' look: today GDI draws an Arabic-first line in a left-to-right
   paragraph. After ticket 2's piece allocation by run count: Windows
   does not overcommit memory, so the spike's 40 bytes per byte of a
   line would be committed there.
7. **macOS** (M): Core Text with the marks, kerning, the Shift side from
   `event_key()`, shots on the real Mac by the user.
8. Already planned for 1.0.0, unchanged: **Arabic-script lines cut on
   Linux** (S–M) and **the status bar's counts** (T0223, S).

Linux on Wayland is checked in ticket 2 (the spike ran on X11 only).

Total for full right-to-left support on the three platforms, by these
sizes: about 6–9 weeks of work (5–8 before ticket 3 grew), with 2, 3 and
6 the largest risks; ticket 2 is at the top of L with the review's
findings (one baseline, overrides, long lines, run checks), and is the
first to split if it does not fit two weeks. The visible bidi controls
(decision 7) came after that estimate and are not in it; they are the
natural part to split off.

## Open questions for the user

1. **The fork's home**: answered on 2026-12-20, a public repository with
   just the crate, `fedro86/fltk-sys-ferrispad` (see *The user's
   decisions*).
2. **The default mode**: answered on 2026-12-20, each line in its own
   direction on all three platforms; Ctrl + Left Shift returns to it
   (decision 2).
3. **Left/Right in a right-to-left paragraph**: answered on 2026-12-20,
   visual (decision 3, ticket 3).
4. **Upstreaming**: out of scope here; FLTK prefers native widgets for
   right-to-left editing (T0222 §2), so the fork is likely for good.
5. **What lands on `master`**: answered on 2026-12-20, only the findings;
   the code stays on `spike/T0224-rtl-code` (decision 5).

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
