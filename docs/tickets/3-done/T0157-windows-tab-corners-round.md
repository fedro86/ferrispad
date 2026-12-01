---
id: T0157
title: The tab bar's rounded corners on Windows are as round as on Linux
status: done            # todo | review | done
created: 2026-12-01
severity: minor
area: ui
release: 0.9.11
depends-on: []
issue: 318
---

## Goal

On Windows the tabs' top corners look almost square, while on Linux, and in
the editor mock on ferrispad.com, they are visibly rounded (the user,
2026-12-01: "on Windows the edges of the single file tabs look less rounded
compared to linux or the website").

Measured on the published 0.9.11-rc.2 binaries, light theme, text size 13,
three tabs (`notes.txt`, `todo.md`, `hello.rs`), at the active tab's top-left
corner (bar background `#cbccd0`, tab `#eff1f5`, so coverage =
(value − 0xcb) / (0xef − 0xcb) on the red channel):

| | corner pixel | the pixel right of it | the pixel below it |
|---|---|---|---|
| Linux (shoot.sh, pixel 178,35) | `#d5d7db`, 28 % | `#ebedf1`, 89 % | `#ebedf1`, 89 % |
| Windows (winvm, pixel 269,138) | `#e6e8ec`, 75 % | `#eff1f5`, 100 % | `#eff1f5`, 100 % |

Linux's values are those of a quarter circle of radius 2 (`tab_corner_radius`
at 13 pt), anti-aliased. Windows's corner is nearly full.

The cause, from FLTK's source (fltk-sys 1.5.24), already found by T0153:
on Windows `draw_pie` goes through `Fl_Scalable_Graphics_Driver::pie`, which
fills the box `(x − 1, y − 1, w + 1, h + 1)` with GDI+ (`FillPie`,
anti-aliased, pixel centres on integers). The circle is one pixel too large
and its centre half a pixel off. T0153 clips each shape to its own box
(`clipped_to` in `src/ui/tab_bar.rs`), which removed the pale pixels outside
the straight edges. But what is left inside the box is the flattened part
of that larger circle, so the corner barely curves. The bigger radii (group
pills 8→9 at 13 pt, chips 4→5) have the same offset, less visible.

## In scope

- The corners that `draw_rounded_rect` and `draw_rounded_top_rect`
  (`src/ui/tab_bar.rs`) draw on Windows: tabs, the diff tab, the drop
  highlight, collapsed chips, group pills, the close mark's hover square,
  the scroll arrows. Each corner covers its pixels as on Linux, within
  ±10 percentage points per pixel, at every radius and text size.
- T0153's guarantee stays: no pixel outside a shape's straight edges
  (`shape-edges.py`, `stray: 0`).
- A pixel check for the red proof: a script next to `shape-edges.py`
  (`docs/pr/scenarios/windows/`) that reads a shot, finds the tab bar and
  prints each rounded shape's corner coverage (the corner pixel and its two
  neighbours, as in the table above, for every radius present). It is red on
  master's Windows build and green on the branch's, and gives the Linux
  values on a shoot.sh shot.
- How it is done is the implementer's choice. Two directions to weigh, in
  this order:
  1. a pure helper that computes each corner pixel's coverage of a quarter
     disc (unit-tested: radius 2 gives about 28/89/89 % at the three
     pixels), drawn the same on every platform. It needs the colour under
     the shape, which every caller knows;
  2. a per-platform correction of the box passed to `draw_pie` on Windows.
     FLTK's API takes integers, so check that a whole-pixel correction can
     reach Linux's coverage at all before choosing it.

## Out of scope

- Linux and macOS looks: they stay as they are. With direction 1, Linux's
  shots may differ only by the anti-aliasing of the corner pixels (±10
  points), and the montage must show it.
- Sizes, radii, colours and positions of every shape.
- The lone circles (group dots, the "+" button, the unsaved-changes dot):
  one pie each, not part of a rounded box. Check them in the shots anyway,
  and say what you saw.
- `RFlatBox` buttons and the start page's cards.

## How to test

All the Windows steps run on the host (`/dev/kvm`), in the winvm test VM;
from the VSCode Flatpak terminal, wrap each in
`flatpak-spawn --host bash -lc '…'`. `W=.claude/skills/winvm/winvm.sh`.

1. **Red, on Windows.** Master's CI build, light theme, text size 13:
   ```bash
   $W fetch-build master /tmp/fp-master
   THEME=light TAB_SIZE=13 $W scenario docs/pr/scenarios/windows/tab-bar-shapes.sh \
       /tmp/t0157-master --app /tmp/fp-master/FerrisPad-windows-x64-<sha>/FerrisPad.exe
   nix shell nixpkgs#python3 --command python3 -I \
       docs/pr/scenarios/windows/<corner-script>.py /tmp/t0157-master/tab-bar.png
   ```
   Expected: exit 1; a tab corner reads about 75/100/100 %, as in the table.
   Save the output in `~/Code/personal/ferrispad-wt/T0157.saved/` and name
   it here.
2. **Green, on Windows.** The same with the branch's build, `THEME` light
   and dark, `TAB_SIZE` 13 and 20: exit 0, every corner within ±10 points
   of Linux's. `shape-edges.py` on the same shots: `stray: 0`.
3. **Linux.** `compare.sh docs/pr/scenarios/tab-bar-shapes.sh …`, master vs
   branch, light and dark, sizes 13 and 20: the corner script gives the
   same values before and after (±10 points), and `shape-edges.py` gives
   `stray: 0`.
4. With direction 1: `nix develop -c cargo test corner_coverage` (the
   helper's unit tests) green.
5. `scripts/gates.sh` green.

### Manual check (the user)

1. Download the branch's Windows build and open three files.
2. Expect the tabs' top corners to look as round as in the same build on
   Linux and in the mock on ferrispad.com (before: nearly square).
3. Hover a tab's ×, and open enough tabs for the scroll arrows: the ×'s
   hover square and the arrows have round corners too (same code path,
   in no Windows shot; ferrispad-90's review, 2026-12-01).

## Acceptance criteria

- [x] On Windows every rounded corner of the tab bar covers its pixels as
      on Linux, within ±10 points, light and dark, at text sizes 13 and 20.
- [x] No pixel outside a shape's straight edges (`stray: 0`), on Windows and
      Linux.
- [x] Linux and macOS unchanged beyond the corner pixels' anti-aliasing
      (montages, the user's OK).
- [x] The red pixel check is saved and named in this ticket.
- [x] `scripts/gates.sh` green.

## As built

Direction 1, the pure coverage helper, drawn in device pixels. It is used
on Windows only; Cairo and Quartz keep their pies.

- **`src/ui/corner_coverage.rs`** (new) holds the rounded boxes:
  - `corner_coverage(radius, i, j)` gives the exact share of a corner
    pixel inside the quarter disc, worked out analytically (no sampling).
    At radius 2 it gives 31.6/91.3/91.3 %, where Linux draws 28/89/89 %.
  - `rounded_box_fills(w, h, radius, round_bottom)` turns a box into
    rectangles: the straight parts, then each corner row. A row is its
    partly covered pixels one by one, then the covered rest as one
    rectangle. Every fill lies inside the box and no two overlap.
  - `blend`, and `device_px`, which maps a coordinate the way FLTK's
    `Fl_Scalable_Graphics_Driver::floor` does.
  - `draw_rounded_box(RoundedBox, color, under)` keeps T0153's clip
    (`clipped_to` moved here with it). Then:
    - **on Windows** (`PIE_OVERHANGS`), inside `draw::override_scale()`,
      it draws the fills in device pixels, each partial pixel blended
      from `under` to `color`. A corner at 150 % is as smooth as at 100 %.
    - **on other platforms** it draws the same rectangles and pies as
      before, byte for byte.
- **`src/ui/tab_bar.rs`:** `draw_rounded_top_rect` and `draw_rounded_rect`
  are thin wrappers that take the colour beneath the shape. Every caller
  passes it:
  - the bar's colour for tabs, the diff tab, the drop highlights, chips,
    pills and the scroll arrows;
  - the tab's colour for the close mark's hover square
    (`draw_close_button` gets `tab_bg`).
- **Why not on every platform.** In device pixels, Cairo's 0.5 offset under
  `override_scale` would have to be matched by hand. In logical pixels,
  a Retina Mac or a 200 % Linux desktop would get blocky 2×2 corners in
  place of smooth pies. Linux's and macOS's pies are already right, so
  they stay, and Linux's shots are byte-identical to master's.
- **Why not direction 2.** A whole-pixel correction of the pie box can't
  reach Linux's coverage. GDI+ fills the box `(x−1, y−1, w+1, h+1)` with
  pixel centres on integers. A circle of diameter 2r then needs
  `x + 0.5`. With `x + 1` and `w − 1` the centre is right, but the
  radius is r − 0.5. At r = 2 that gives about 1/38/38 % against
  32/91/91 %.
- **The pixel checks:**
  - `docs/pr/scenarios/windows/corner-coverage.py SHOT [--size N]
    [--scale S]` finds the bar and its shapes as `shape-edges.py` does.
    It compares every pixel of each corner's ceil(r)-square with the
    exact coverage of the shape's radius (tab 2, chip 4, pill 8 at 11 pt,
    scaled), and fails a corner off by more than 10 points.
  - `shape-edges.py` is split into `read_png`, `components`, `find_bar`
    and `shapes`, which the new script imports. Its own output is
    unchanged.
  - The Windows scenario takes `SCALE` (FLTK_SCALING_FACTOR via `setx`).
- **The lone circles** (the pill's dot, the "+" ring, the dirty dot) are
  out of scope and unchanged. On the shots, the pill's white dot and the
  "+" ring look round on both builds.
- **Found on the way.** At 150 %, master's Windows pill and chip show
  thin light seams inside the shape, where a pie and a rectangle meet.
  The branch has none, since the box is drawn in device pixels.

## Verification

Outputs in `~/Code/personal/ferrispad-wt/T0157.saved/`.

- **Red, on Windows** (master `ae85a7d`, CI's build, winvm):
  `corner-coverage.py` exits 1 with `off: 14`. Every corner misses, by
  34 to 68 points. A tab corner reads 76–84/100/100 % against 32/91/91 %.
  - light 13: `red-corner-coverage-master-light-13.txt`
  - light 20: `red-corner-coverage-master-light-20.txt`
  - dark 13, dark 20: `corner-master-dark-13.txt`,
    `corner-master-dark-20.txt`
  - at 150 %: `corner-master-light-13-s150.txt`
  - `shape-edges.py`: `stray: 0` on all of them (T0153's clip).
- **Green, on Windows** (branch `5761918`, CI's build, winvm), light and
  dark, sizes 13 and 20, and light 13 at 150 %:
  - `corner-coverage.py` exits 0, `off: 0`, every pixel within 4 points
    (`corner-branch-*.txt`);
  - `shape-edges.py` gives `stray: 0` (`edges-branch-*.txt`).
- **Linux** (`compare.sh`, sizes 13 and 20, light and dark, in
  `~/Code/personal/ferrispad-wt/uitest-T0157/s13` and `s20`):
  - the branch's shots are byte-identical to master's (`cmp`);
  - `corner-coverage.py` gives `off: 0`, within 9 points;
  - `shape-edges.py` gives `stray: 0`.
- **Unit tests:** `nix develop -c cargo test corner_coverage`, 8 passed.
- **Gates:** `scripts/gates.sh` green (`gates-3.log`, and the pre-commit
  hook at each commit).

## Affected files

- `src/ui/corner_coverage.rs` (new) — the coverage helper and the rounded
  boxes, with `clipped_to`.
- `src/ui/tab_bar.rs` — `draw_rounded_rect`, `draw_rounded_top_rect` and
  their callers, which pass the colour beneath.
- `docs/pr/scenarios/windows/` — the corner-coverage script.

## Notes

- Follows T0153 (#308, #309), which removed the pale pixels outside the
  edges with a clip; its *As built* explains why one FLTK primitive per
  shape (`draw_rounded_rectf`, a polygon with arc vertices) was dropped:
  soft straight edges on Linux, a radius of 5 drawn as 4.
- The measurement in *Goal* came from the rc.2 release binaries: shoot.sh
  on Linux, winvm's `shot` on Windows, three fixture files opened on the
  command line.

## Review

- ferrispad-90 approved the branch at 2a285b9 and again at 7529578, after
  its two optional nits (the `device_px` test, the manual check of the
  hover square and the scroll arrows). CI 4/4 green on 7529578.

## User verification

- 2026-12-01: the user verified the PR on Windows ("ok 319").
