---
id: T0153
title: The tab bar's rounded shapes have no pale bumps where a corner meets a straight edge
status: todo            # todo | review | done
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

- `draw_rounded_rect` → FLTK's `draw::draw_rounded_rectf` (already used by
  the start page, `src/ui/start_page.rs`), or one complex polygon with arc
  vertices if `draw_rounded_rectf` turns out not to be exact.
- `draw_rounded_top_rect` (tab bodies, collapsed group chips) the same way,
  for example a rounded rect clipped to its top part. Every caller keeps its
  current size, radius and colours.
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

1. **Red, on Windows (winvm).** Master's CI build (`fetch-build master`):
   launch FerrisPad, make an unnamed group of two tabs (the pill shows a dot),
   `shot` it. The pixel check reports the pixels outside the straight edges'
   box, e.g. "4 pixels above the top edge, at x=12,13,36,37". Saved in
   `T0153.saved/`.
2. **Green.** The same on the branch's CI build: 0 pixels outside, light and
   dark theme, at the default tab-bar text size (13) and at 20.
3. **Linux**, with the new-pr skill's `compare.sh`: master vs branch, light
   and dark, a group pill, a collapsed chip and the active/inactive tabs. No
   change except stray pixels, read edge by edge.
4. `scripts/gates.sh` green.

## Acceptance criteria

- [ ] No pixel of a pill, chip or tab top lies outside its straight edges, on
      Windows (winvm shots) and Linux (compare.sh), light and dark.
- [ ] Sizes, radii, colours and positions unchanged (montages, the user's OK).
- [ ] The red pixel check is saved and named in this ticket.
- [ ] `scripts/gates.sh` green.

## Affected files

- `src/ui/tab_bar.rs`.

## Notes

- Origin: the user's screenshots in winvm's viewer while checking #276,
  2026-11-30.
- macOS (Quartz) also anti-aliases pies: if a Mac check is out of reach,
  say so on the page.
