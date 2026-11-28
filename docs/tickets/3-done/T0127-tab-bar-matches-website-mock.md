---
id: T0127
title: The tab bar matches the website's mock, pixel for pixel
status: done
created: 2026-11-28
severity: ~
area: ui
release: 0.9.11
depends-on: []
issue: 258
---

## Goal

The homepage of ferrispad.com shows a mock of the editor. Its tab bar looks
better than the real one. The tabs are compact, as wide as their file name,
and spaced more tightly, and the group pill is a little different. The user
wants the real tab bar to match that mock pixel for pixel: geometry, spacing,
font sizes and shapes. Colours stay the app's own theme colours.

## The reference

The mock is plain HTML with Tailwind classes:
`~/Code/personal/fedro-websites/sites/ferrispad/templates/home_partial.html`,
in the `<!-- Tab bar -->` block. Tailwind classes are exact CSS pixels:

| class | px |
|---|---|
| `px-3` | 12 |
| `px-2` | 8 |
| `py-1.5` | 6 |
| `py-1` | 4 |
| `py-0.5` | 2 |
| `ml-0.5` | 2 |
| `ml-1` | 4 |
| `mb-1` | 4 |
| `mb-0.5` | 2 |
| `mr-2` | 8 |
| `pl-1` | 4 |
| `rounded-t-sm` | 2 |
| `rounded-t` | 4 |
| `rounded-lg` | 8 |
| `w-5 h-5` | 20 |

`text-[11px]` sets the size only. The line height is the page's 1.5, so
16.5 px.

A 1:1 render (devicePixelRatio 1) and a 4× crop of its tab bar are in
`~/Code/personal/ferrispad-wt/mock-compare/` (`site.png`,
`mock-tabbar-4x.png`). The render's colours are caught mid-transition, so
take only geometry from it.

The bar, left to right (`flex items-end`, `pl-1`, no bottom padding):

1. **Collapsed group chip** (`core (6)`, `plugins (3)`):
   - 12 px horizontal padding and 6 px vertical;
   - 11 px bold white text on the group colour;
   - 4 px radius on the top corners only;
   - 2 px between chips.
2. **Expanded group pill** (`ui`):
   - 12 px horizontal padding and 2 px vertical;
   - 11 px bold white text;
   - 8 px radius on all four corners;
   - 4 px from the item before it, floating 4 px above the bar's bottom.
3. **Tab** (`editor.rs`):
   - 8 px horizontal padding and 4 px vertical;
   - 11 px regular text;
   - 2 px radius on the top corners;
   - a 3 px underline in the group's colour, inside the tab, at its bottom;
   - 4 px after the pill, then 2 px between tabs;
   - the width fits the label plus the close mark: no fixed width;
   - when space runs short, the label is truncated with an ellipsis, as today.
4. **Close mark ×**:
   - a 10 px glyph, 4 px after the label;
   - drawn in the tab's dim text colour, not a bold dark glyph.
5. **New-tab "+"**:
   - a 20×20 circle with a 1 px border in the chrome border colour, filled with
     the editor background;
   - a 12 px bold "+";
   - pushed to the right edge, with 8 px from the edge and 2 px above the
     bottom.

The bar is as tall as its tallest item, the collapsed chip: about 28 px.
Today `TAB_BAR_HEIGHT` is 32.

## In scope

- Tab geometry and spacing as in the reference (items 3 and 4):
  - fit-to-label width;
  - padding, gaps, corner radius and font sizes;
  - the thin close mark.
- Group chips and the expanded pill as in the reference (items 1 and 2).
- The "+" button and the bar height as in the reference (item 5). All other
  layout that uses `TAB_BAR_HEIGHT` follows the new height.
- The tab bar takes the pointer (`Event::Enter => true`). On master it
  refuses `FL_ENTER`, so FLTK never sends it `FL_MOVE` and nothing in the
  bar is ever drawn hovered: not a close mark, a pill, a chip or the "+".
  ferrispad-90 found it in review, and ferrispad-03 put the fix here,
  since the dim close mark relies on the hover.
- Colours come from the active theme, as today:
  - the active tab uses the editor background and chrome text;
  - inactive tabs use the theme's inactive-tab background and dim text;
  - group colours are `GroupColor`'s.
  No absolute colours are added (see the themed-components rule).
- The new metrics are guarded by unit tests on the layout's pure
  computation:
  - a tab's width = label width + 2×8 + 4 + close-mark width;
  - 2 px gaps between tabs;
  - the bar height.

## Out of scope

- The window title bar and its "traffic light" dots: the operating system
  draws them.
- The menu bar, editor, gutter and status bar.
- New behaviour: grouping, drag-and-drop, the scroll arrows, the context menu
  and the diff tab keep working as today, with the new metrics.
- The website. The mock is the reference and is not changed.

## How to test

1. `scripts/gates.sh`: everything green, including the new layout tests.
2. With the new-pr skill's `shoot.sh`, add a scenario that rebuilds the mock's
   tab bar:
   - a collapsed group `core` with 6 tabs;
   - a collapsed group `plugins` with 3 tabs;
   - an expanded group `ui`, orange, with `editor.rs` (active), `tabs.rs` and
   `theme.rs`.
   Shoot it light and dark with `compare.sh` (master vs branch).
3. Put the branch shot's tab bar next to the mock's crop at the same scale
   (1:1 and 4×) in a montage, and read it edge by edge:
   - chip, pill and tab heights and widths;
   - gaps and corner radii;
   - text baseline, close-mark size and position;
   - the "+".
   A difference of more than 1 px is a finding. The fonts differ (browser
   `system-ui` vs FLTK Helvetica), so glyph shapes are not compared, only
   their size and placement.
4. The user compares the montage with the website and gives the OK on the
   look before the merge.

## What was done

- `src/ui/tab_bar.rs`:
  - The constants are the mock's: `ITEMS_HEIGHT` 29, `BAR_PAD_LEFT` 4,
    `TAB_H_PADDING` 8, `TAB_GAP` 2, `PILL_GAP` 4, `CHIP_H_PADDING` 12,
    `TAB_CORNER_RADIUS` 2, `CHIP_CORNER_RADIUS` 4, `PILL_CORNER_RADIUS` 8,
    `GROUP_UNDERLINE` 3, `PLUS_SIZE` 20, `PLUS_RIGHT_GAP` 8,
    `PLUS_BOTTOM_GAP` 2. Each has a comment with its Tailwind class.
  - Above the items, `BAR_TOP_GAP` 4: the bar is
    `TAB_BAR_HEIGHT` = 4 + 29 = 33 px. The user's feedback on the first
    look (2026-11-29, relayed by ferrispad-03): the style is "molto bello",
    but the tabs sat too close to the menu bar, and master's few pixels
    there were a little better. So the bar keeps a 4 px gap above its
    tallest item (master had 2 px above its chips and active tab). The
    items stay bottom-aligned, with the mock's geometry. The user also
    chose to keep the app's own group colours and the "+" as it is.
  - A tab is as wide as its label: `natural_tab_width` = 8 + label + 4 +
    close mark + 8, at 11 px. When the bar is short, `fit_cap` shrinks only
    the widest tabs (a water-fill), never below `MIN_TAB_WIDTH` (60). Below
    that floor the bar scrolls, as before. `MAX_TAB_WIDTH` is gone. A cut
    label ends in "...", as before.
  - The layout measures text through a `Measure` function stored in the
    state: FLTK's `draw::width` in the app, a fake in the unit tests. So the
    layout stays pure and its tests need no display.
  - Drawing: every tab starts 1 px below the bar's top (active and inactive
    alike). The close mark is a thin 10 px `×` in the dim text colour; it
    takes the tab's text colour while the pointer is on its tab (on the
    active tab that is the bright text; an inactive tab's text is already
    dim). Its click box is 14 px, centred on it. On the mark itself, a hover
    square is drawn 2 px around it, clear of the label.
  - `handle_tab_bar` accepts `Event::Enter`, so the bar gets `Event::Move`
    and its hover works at all (see In scope). Chips are as tall as the bar, with 4 px top corners and
    bold 11 px text. The pill is 21 px tall, 4 px above the bottom, fully
    rounded. The "+" is a 20 px ring in the new theme-relative
    `ThemeColors::border` (one step from the editor background, like the
    mock's `chromeBorder`), filled with the editor background.
  - Chip and pill text is drawn with `draw_text` at a fixed baseline.
    Before, `draw_text2` read `@` in a group name as a symbol.
- `src/ui/tree_panel.rs`: the header height is `TAB_BAR_HEIGHT`, as its
  comment always said, so the tree header and the tab bar still line up.
- A main-thread check, `tab_bar_accepts_the_pointer` (`tab_bar.rs`
  `main_thread_checks`, registered in `tests/fltk_main_thread.rs`): the
  bar's widget must accept `Event::Enter`. Red first, on the branch before
  the fix:
  `the tab bar refuses FL_ENTER, so FLTK never sends it FL_MOVE` (saved in
  `~/Code/personal/ferrispad-wt/T0127.saved/red-T0127-hover.txt`).
- Ten new unit tests in `tab_bar.rs`:
  - `bar_is_the_mock_under_a_top_gap`;
  - `a_tab_is_as_wide_as_its_label_and_close_mark`;
  - `an_unsaved_tab_makes_room_for_its_dot`;
  - `tabs_are_two_px_apart`;
  - `the_pill_sits_four_px_from_its_neighbours`, on the mock's own groups;
  - `the_plus_button_sits_eight_px_from_the_right_edge`;
  - `fit_cap_shrinks_only_the_widest_tabs`;
  - `many_tabs_shrink_to_fit_then_scroll`;
  - `the_close_box_covers_the_mark`;
  - `a_label_too_long_for_its_tab_ends_in_an_ellipsis`.
- Scenarios:
  - `docs/pr/scenarios/tab-bar-mock.sh` rebuilds the mock's bar from a
    saved session (`core` 6 and `plugins` 3 collapsed, `ui` orange and
    expanded), with `fixtures/editor.rs` holding the mock's code. Its last
    three shots hover the active tab's close mark, the active tab, and the
    "+";
  - `docs/pr/scenarios/tab-bar-many.sh` opens every text fixture, for the
    fit, the ellipsis (`--size 900x300`) and scrolling (`--size 420x300`).

### Measured against the mock

The bar's items, in px from the top-left corner of the items' rows: in
the branch that is 4 px below the bar's top, under `BAR_TOP_GAP`. The mock
is its 1:1 render, `mock-compare/site.png`; the branch is
`tab-bar-mock.sh` in Base16 Ocean dark (light measures the same).

| Item | Mock x, width | Branch x, width | Rows (top–bottom) |
|---|---|---|---|
| bar | 0, 894 | 0, 1100 | 0–28 both |
| `core (6)` chip | 4, 66 | 4, 66 | 0–28 both |
| `plugins (3)` chip | 72, 82 | 72, 81 | 0–28 both |
| `ui` pill | 158, 34 | 157, 34 | 4–24 both |
| `editor.rs` | 196, 69 | 195, 69 | 1–28 both |
| `tabs.rs` | 267, 62 | 266, 61 | 1–28 both |
| `theme.rs` | 331, 72 | 329, 72 | 1–28 both |
| underline | | | 26–28 both |
| "+" ring | right edge − 28, 20 | right edge − 28, 20 | 7–26 both |

The text sits the same:
- the tab labels' baseline is row 17 in both;
- chip and pill text ends on row 18 in both;
- the `×` covers rows 13–16 in the mock and 12–16 here;
- each label starts 8 px into its tab (12 px into a chip), with the font's
  own side bearing of 0–1 px.

Every gap and padding is exact. The widths differ only where the text
does: "plugins (3)" and "tabs.rs" are 1 px narrower in FLTK's font than
in the browser's `system-ui`. Those two pixels add up, so `theme.rs`
starts 2 px further left than in the mock.

### Seen in the app

`compare.sh` (master fd02f86 vs the branch, light and dark) on:
- `tab-bar-mock.sh`, at font 16 and 18;
- `tab-bar-many.sh`, at 1100, 900 and 420 px wide;
- `tab-labels.sh`, `file-tree.sh` and `editor.sh`.
Every shot was read edge by edge: nothing is clipped and nothing
overlaps. The tree header and the tab bar line up at 33 px. With the gap,
`tab-bar-mock.sh`, `tab-bar-many.sh` (420 and 900 px) and `file-tree.sh`
ran again: the menu bar ends on row 29 of the window, rows 30–33 are the
bar's background, and the chips start on row 34. The scroll arrows sit in
the items' rows.

The hover shots (`tab-bar-mock.sh`, master vs branch, light and dark)
show no hover at all on master. On the branch they show:
- the square behind the active tab's close mark, 2 px clear of the label;
- the mark in the tab's text colour while the pointer is on the tab;
- the "+" filled and its sign bright.

Pending user, on the real desktop: **the diff tab**. It needs an MCP
review, which no scenario drives. It uses the same tab shape and close
mark.

Gates: `scripts/gates.sh` green on the branch, with the hover fix and the
top gap, saved in
`~/Code/personal/ferrispad-wt/T0127.saved/gates-T0127-gap.txt`: lib 728
passed (1 ignored), `tab_bar_accepts_the_pointer` ok, every integration
binary ok.

## Acceptance criteria

- The montage shows the branch's tab bar matching the mock's geometry within
  1 px, in light and dark.
- Many tabs still fit or scroll as before, and truncate with an ellipsis. No
  label is clipped mid-glyph, and nothing overlaps (UI layout defects are
  blocking).
- Gates are green.

## Affected files

- `src/ui/tab_bar.rs`: constants, width computation, drawing.
- Anything that uses `TAB_BAR_HEIGHT` (`src/ui/main_window.rs`, …).
- `docs/pr/scenarios/`: the new scenario and its fixtures.

## Notes

- Today's values in `tab_bar.rs`:
  - `MAX_TAB_WIDTH = 200` and `MIN_TAB_WIDTH = 60`;
  - `TAB_H_PADDING = 10` and `CORNER_RADIUS = 6`;
  - the close mark is drawn bold at 20 px;
  - tab text is 12 px and group labels 11 px.
- `MIN_TAB_WIDTH` may stay as the floor before scrolling. The cap becomes the
  label's own width.

## User verification

The user approved PR #259 on 2026-11-29 ("ok per tutti e tre"), relayed by
the orchestrator (ferrispad-03). The three were the new look, the hover and
the 4 px space under the menu bar. Earlier feedback, also on 2026-11-29:
- the style is "molto bello";
- keep the app's own group colours;
- leave the "+" as it is;
- add a few px under the menu bar (done in 94048b6).

The reviewer (ferrispad-90) approved e78b1f4, then the hover delta up to
d82ebe2, then the gap delta up to 096cdac.

On the acceptance criteria:
- the geometry matches within 1 px per item; `theme.rs` starts 2 px off,
  the sum of two 1 px text-width differences between the fonts (see
  *Measured against the mock*);
- many tabs fit, cut with "...", or scroll;
- the gates are green.

Not verified on the desktop: the diff tab, which needs an MCP review to
appear.

This commit only moves the ticket and updates the page.
