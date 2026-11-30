---
id: T0153
title: The tab bar's rounded shapes have no pale bumps where a corner meets a straight edge
status: done            # todo | review | done
created: 2026-11-30
severity: minor
area: ui
release: 0.9.11
depends-on: []
issue: 308
---

## Goal

On Windows, an expanded group's pill in the tab bar (and the other rounded
shapes the tab bar draws) shows pale dots where each round corner meets a
straight edge (the user, 2026-11-30, in winvm: "la pillola rossa ha i bordi
bianchi sui tratti rettilinei").

The cause, read from the user's screenshot pixel by pixel (an orange pill,
light theme, bar background `#cbccd0`, fill `#e6961e`):

- the top edge is row 4, crisp, from x=11 to x=38; row 3 has pale pixels
  (`#d2bfa4`) only at x=12–13 and x=36–37;
- the left edge is column 5, crisp, for rows 13–19; column 4 has pale pixels
  (`#cccbca`, `#d3bc9d`, `#d5b78d`) at rows 10–12 and 20–22. The right side
  and the bottom are the same.

So the corners stick out one pixel past the straight edges, and each straight
edge looks recessed between two pale bumps. `draw_rounded_rect` and
`draw_rounded_top_rect` (`src/ui/tab_bar.rs`) build a shape from three
rectangles and four `draw_pie` quarters. On Windows FLTK anti-aliases the pies
with its own pixel convention, so they don't line up with the crisp
rectangles.

Draw each rounded shape as **one** primitive, so its curves and straight
edges come from the same rasterizer on every platform.

## In scope

- `draw_rounded_rect` and `draw_rounded_top_rect` (tab bodies, collapsed
  group chips, group pills, the close mark's hover square, the scroll
  arrows): no part of a shape outside its own box, every caller with its
  current size, radius and colours. As first written, by one FLTK primitive
  per shape (`draw::draw_rounded_rectf`, or one polygon with arc vertices);
  as built, by a clip on the shape's box (see *As built*: both one-primitive
  routes change the look).
- The tab bar's other `draw_pie` calls (the dots, around lines 1511, 1574,
  1639, 1648): check each one in the shots. A lone full circle is one
  primitive already and stays, unless it shows the same defect.
- A pixel check for the red proof, from a winvm shot (T0141's `shot`): every
  non-background pixel of the pill lies inside the box of its straight edges
  (no pixel above the top edge's row, below the bottom's, or left/right of the
  side edges' columns). It is red on master's Windows build and green on the
  branch's.

## Out of scope

- The look: same sizes, radii, colours and positions. Only the stray pixels go.
- `RFlatBox` buttons and the start page's cards (already one primitive).

## How to test

All the Windows steps run on the host (`/dev/kvm`), in the winvm test VM;
from the VSCode Flatpak terminal, wrap each in
`flatpak-spawn --host bash -lc '…'`. `W=.claude/skills/winvm/winvm.sh`.

1. **Red, on Windows.** Master's CI build, light theme, text size 13:
   ```bash
   $W fetch-build master /tmp/fp-master
   THEME=light TAB_SIZE=13 $W scenario docs/pr/scenarios/windows/tab-bar-shapes.sh \
       /tmp/t0153-master --app /tmp/fp-master/FerrisPad-windows-x64-4dc545d/FerrisPad.exe
   nix shell nixpkgs#python3 --command python3 -I docs/pr/scenarios/windows/shape-edges.py /tmp/t0153-master/tab-bar.png
   ```
   The scenario writes a saved session (an unnamed orange group of two
   tabs, a collapsed blue group "core", two ungrouped tabs) into the
   guest's `%APPDATA%\ferrispad`, starts FerrisPad and shoots the screen.
   `shape-edges.py` finds the bar from the pill, takes each rounded shape's
   straight edges (the box of its exact fill colour) and counts the pixels
   one pixel outside them that are not the bar's background. Expected on
   master: exit 1, `stray: 59`, for example
   `shape #e6961e box x 45-84 y 78-102 (40x25): 23 stray (52,77)#d2bfa4 …`,
   the pale pixels read from the user's screenshot.
2. **Green, on Windows.** The same with the branch's build
   (`$W fetch-build pr/309 /tmp/fp-branch`), for `THEME` light and dark and
   `TAB_SIZE` 13 and 20: exit 0, `stray: 0`, every time.
3. **Linux**, master vs branch, light and dark:
   ```bash
   .claude/skills/new-pr/compare.sh docs/pr/scenarios/tab-bar-shapes.sh ~/Code/personal/ferrispad-wt/uitest-T0153/s13
   flatpak-spawn --host bash -lc "cd $PWD && TAB_SIZE=20 .claude/skills/new-pr/compare.sh docs/pr/scenarios/tab-bar-shapes.sh ~/Code/personal/ferrispad-wt/uitest-T0153/s20"
   ```
   (the second runs on the host so that `TAB_SIZE` reaches the scenario).
   Expected: `magick compare -metric AE` between the before and after shot
   is 0 for each theme and size, and `shape-edges.py` reports `stray: 0`
   on all of them (Cairo's pies already fit their box).
4. `scripts/gates.sh` green.

## Acceptance criteria

- [x] No pixel of a pill, chip or tab top lies outside its straight edges, on
      Windows (winvm shots) and Linux (compare.sh), light and dark.
- [ ] Sizes, radii, colours and positions unchanged (montages, the user's OK).
- [x] The red pixel check is saved and named in this ticket.
- [x] `scripts/gates.sh` green.

## As built

**The decision.** A clip, not one primitive per shape: the orchestrator
accepted the change of means on 2026-11-30. The ticket's goal is no stray
pixels with the look unchanged, and one primitive changes the look (soft
straight edges on Linux, a radius of 5 drawn as 4); see below.


**The cause, from FLTK's source** (fltk-sys 1.5.24):

- On Windows a pie goes through `Fl_Scalable_Graphics_Driver::pie`, which
  calls `pie_unscaled(x - 1, y - 1, w + 1, h + 1)`. The GDI+ driver fills
  that box anti-aliased (`FillPie`, `SmoothingModeAntiAlias`), with pixel
  centres on integer coordinates. So each quarter circle reaches half a
  pixel past the straight edge on both sides, and the pixels just outside
  get a pale blend.
- With Cairo (Linux, X11 and Wayland) a pie spans `x - 0.5 … x + w - 0.5`,
  exactly the pixels a `rectf` of the same box fills, so nothing sticks
  out. Quartz (macOS) uses the same `- 0.5` centre.

**The fix.** `draw_rounded_rect` and `draw_rounded_top_rect`
(`src/ui/tab_bar.rs`) still draw their rectangles and quarter pies, but
inside `clipped_to(x, y, w, h, …)`, which wraps them in
`draw::push_clip` / `draw::pop_clip`. Nothing of the shape can reach past
its own box, whatever convention a platform's pie follows. Every caller
(tabs, the diff tab, the drop highlight, collapsed chips, group pills, the
close mark's hover square, the scroll arrows) keeps its size, radius and
colour. The lone circles (the pill's dot, the "+" button) are one pie each
and stay.

**Not one primitive, as the ticket first proposed.** Both one-primitive
routes were checked and dropped:

- `draw::draw_rounded_rectf` (FLTK's `_rbox`) is a polygon whose vertices
  sit on pixel centres (`x … x + w - 1`). Drawn anti-aliased, every
  straight edge becomes a half-covered line. Tried on Linux (a throwaway
  worktree, `compare.sh` against master): the pill, chip and tab edges
  turn soft and the shapes look one pixel narrower, a visible change. It
  also turns a radius of 5 into 4 and 7 into 8 (`_rbox`), and the chip's
  radius at size 13 is 5. Saved as `T0153.saved/exp-rectf-light-compare.png`
  and `exp-rectf-zoom.png` (master on top, `draw_rounded_rectf` below; the
  page carries it), with the experiment's diff as `exp-rectf.diff`.
- One complex polygon with arc vertices meets the same wall on Windows:
  the GDI+ driver keeps polygon vertices as integer `POINT`s, so an edge
  can only fall on a pixel centre, never between two pixels, and a
  straight edge is half-covered there too.

**The tools added.**

- `docs/pr/scenarios/windows/tab-bar-shapes.sh`: the Windows scenario
  (`THEME`, `TAB_SIZE`). It clicks in the editor rather than `move`s the
  pointer away: as a run's first pointer command, winvm's `move` blocks on
  QMP (its pipeline holds the one QMP connection while it reads the screen
  size), which ends the scenario with "QEMU wrote no …/size.png".
  Reported to the orchestrator; not fixed here.
- `docs/pr/scenarios/windows/shape-edges.py`: the pixel check above. It
  reads the PNG itself (8-bit RGB/RGBA, at most 8192 px a side) and skips
  square regions, so the lone circles are not taken for rounded shapes.
- `docs/pr/scenarios/tab-bar-shapes.sh`: the same bar for `compare.sh`.

## Verification

Red and green on Windows, with CI's builds of master `4dc545d` (run
46497104073) and the branch `b6e7d1b` (run 46521904557); one scenario run
per line, then `shape-edges.py`. Saved in
`~/Code/personal/ferrispad-wt/T0153.saved/win-<build>-<theme>-<size>/` and
`…-check.txt`; the run log is `win-matrix.log`.

| Theme | Size | master | branch |
|-------|------|--------|--------|
| light | 13   | 59 stray, exit 1 | 0, exit 0 |
| light | 20   | 71 stray, exit 1 | 0, exit 0 |
| dark  | 13   | 59 stray, exit 1 | 0, exit 0 |
| dark  | 20   | 71 stray, exit 1 | 0, exit 0 |

Only the stray pixels change on Windows: inside the bar, the pixels that
differ between the master and branch shots are exactly master's stray
pixels (59 at size 13, 71 at 20), and none lies inside a shape's box.
Outside the bar, the editor below it differs at size 20 (about 19,000
pixels, y 127–633, `full-diff.py`): the scenario's click left the cursor
and the current-line highlight on line 1 in master's shot and on line 2 in
the branch's. It has nothing to do with the shapes; at size 13 the editor
is identical. The rest of the image differs only in the taskbar clock.
(Found by the reviewer; `win-diff.py` scans only the bar and one row below
it, so it had caught two of those pixels, at x 1137–1138, y 127.)

Linux (`compare.sh`, master vs branch, Noto Sans, Xvfb): before and after
are identical, `magick compare -metric AE` = 0, light and dark, sizes 13
and 20; `stray: 0` on all of them.

Not checked: macOS (no Mac at hand). From the source, Quartz's pies fit
their box, as Cairo's do, so the clip should change nothing there.

`scripts/gates.sh` green (`T0153.saved/gates-1.txt`).

## Affected files

- `src/ui/tab_bar.rs`: `clipped_to`, used by `draw_rounded_rect` and
  `draw_rounded_top_rect`.
- `docs/pr/scenarios/windows/tab-bar-shapes.sh`,
  `docs/pr/scenarios/windows/shape-edges.py`,
  `docs/pr/scenarios/tab-bar-shapes.sh`: the scenarios and the check.

## Notes

- Origin: the user's screenshots in winvm's viewer while checking #276,
  2026-11-30.
- macOS: not checked on a Mac. Quartz anti-aliases pies too, but its
  `Fl_Quartz_Graphics_Driver::pie` centres the arc on `x + w/2 - 0.5` with
  radius `w/2`, the same pixels as its `rectf` (`x - 0.5`, width `w`), and it
  does not go through `Fl_Scalable_Graphics_Driver::pie`. So nothing should
  stick out there, and the clip should change nothing.

## Review

ferrispad-90 approved ed0543b, agreeing with the clip: in FLTK's source the
clip box gives exactly the rectangles' pixels on GDI (fractional scales
included), Quartz and Cairo, so only the pies' overhang is cut. Its one text
fix (the size-20 difference is the editor's cursor line) is 3a6e213.

## User verification

The user verified it on 2026-11-30 ("ok 309").
