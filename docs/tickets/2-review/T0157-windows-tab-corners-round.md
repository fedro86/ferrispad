---
id: T0157
title: The tab bar's rounded corners on Windows are as round as on Linux
status: review          # todo | review | done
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

## Acceptance criteria

- [ ] On Windows every rounded corner of the tab bar covers its pixels as
      on Linux, within ±10 points, light and dark, at text sizes 13 and 20.
- [ ] No pixel outside a shape's straight edges (`stray: 0`), on Windows and
      Linux.
- [ ] Linux and macOS unchanged beyond the corner pixels' anti-aliasing
      (montages, the user's OK).
- [ ] The red pixel check is saved and named in this ticket.
- [ ] `scripts/gates.sh` green.

## Affected files

- `src/ui/tab_bar.rs` — `draw_rounded_rect`, `draw_rounded_top_rect`,
  `clipped_to`, and their callers if they must pass the colour beneath.
- `docs/pr/scenarios/windows/` — the corner-coverage script.

## Notes

- Follows T0153 (#308, #309), which removed the pale pixels outside the
  edges with a clip; its *As built* explains why one FLTK primitive per
  shape (`draw_rounded_rectf`, a polygon with arc vertices) was dropped:
  soft straight edges on Linux, a radius of 5 drawn as 4.
- The measurement in *Goal* came from the rc.2 release binaries: shoot.sh
  on Linux, winvm's `shot` on Windows, three fixture files opened on the
  command line.
