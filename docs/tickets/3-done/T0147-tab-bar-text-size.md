---
id: T0147
title: The tab bar's text size is a setting, with a larger default, and the whole bar scales with it
status: done            # todo | review | done
created: 2026-11-30
severity: ~
area: ui
release: 0.9.11
depends-on: [T0146]
issue: 293
---

## Goal

The tab bar's text and controls are small: tab titles at 11 pt, the close
"×" at 10 pt, and the "+" button and the scroll arrows sized to match
(`tab_bar.rs` constants: `TAB_FONT_SIZE`, `CLOSE_FONT_SIZE`,
`PLUS_FONT_SIZE`, `PLUS_SIZE`, `SCROLL_ARROW_WIDTH`, `ITEMS_HEIGHT`, the
pill paddings). The user wants them 2–4 points larger by default, and a
setting to choose the size (2026-11-30).

## In scope

- **A setting** "Tab Bar Text Size" in File → Settings… (near the editor
  font size), stored as `tab_font_size`. Range 10–20 (the user's
  decision, see Notes), using T0145's ranged number field. An older
  `settings.json` without it reads as the new default. It applies when Settings is saved, with no restart.
- **A larger default.** 13 pt for the titles (+2), with the other parts
  scaled from it. The PR's montages show 11 (today), 13 and 15 side by
  side, light and dark, so the user picks the default before review. The
  ticket records the choice.
- **The whole bar scales from one size.** The title font, the close glyph
  and its hit box, the "+" button, the scroll arrows, the pill
  paddings and corner radius, the group underline, and the bar's height
  are all derived from the text size by one pure function (a
  `TabBarMetrics` struct). At 11 pt it gives today's values exactly, so
  T0127's look is kept at that size. `TAB_BAR_HEIGHT` stops being a
  const: every user of it (the split view's tab-mode height, layouts,
  tests) reads the live metric.
- **The minimum window size follows.** `bar_min_width` (T0143) and the
  menu-bar floor (T0146) use the live metrics, so the minimum grows with
  the text size.
- **Tests.** The metrics at 11 pt equal today's constants (no visual
  change at the old size). Layout at 9, 13 and 20 pt: no overlap, and the
  hit boxes match the drawn parts. The setting round-trips, and an old
  file reads as the default. (Planned at 9/13/20; the range starts at 10.)

## Out of scope

- The menu bar's and the status bar's font sizes.
- The editor font (its own setting).
- Per-theme sizes.

## How to test

### Tests

Run them on a private display (T0122), e.g. with `scripts/gates.sh`, or:

```bash
nix develop -c cargo test --lib tab_bar     # 31 tests, all pass
nix develop -c cargo test tab_font_size     # settings_persistence: 1 test
nix develop -c cargo test --test fltk_main_thread -- menu_width_cache start_page_minimum min_window
```

- `tab_bar_metrics_at_11_are_the_old_constants`: `metrics(11)` equals
  T0127's constants, field by field.
- `tab_bar_metrics_grow_with_the_text`: no size shrinks from one point to
  the next across 10–20.
- `every_text_size_lays_out_without_overlap`: at 10, 13 and 20 pt, with a
  pill, a chip, tabs and a diff tab, at every width from 0 to 1600 px, no
  part overlaps another or leaves the bar.
- `every_text_size_puts_the_close_box_on_the_mark`: at 10, 13 and 20 pt,
  the close box covers the drawn "×", is centred on it within 1 px, stays
  inside the tab, and a click on the label still selects the tab. **Red
  before the fix** (a fixed 4 px in `close_box_x`):
  `20 pt, tab 0 [142, 251): box [215, 240) off the mark (226, 236)`.
- `a_tab_text_size_out_of_range_is_clamped`: 0, 9, 21 and `u32::MAX` give
  the range's ends.
- `test_tab_font_size_default_13`: a `settings.json` without the key reads
  13; 17 round-trips.
- `menu_width_cache_measures_only_on_change` (main thread): the cached
  menu-bar width is measured again only when a top-level menu is added or
  the menu's text size changes, equals the uncached measure, and leaves
  FLTK's current font as it found it.
- `start_page_minimum_fits_the_work_area` (main thread): with a menu bar
  three screens wide, the start page no longer grows the window past the
  work area. **Red before the clamp:** `the start page grew the window to
  1920x300, past the 640x480 work area`.
- T0146's `min_window_fits_the_menu_bar` and T0143's
  `min_window_editor_size_fits_the_bars` still pass.

### Manual check

1. `cargo run`, open several files: the titles, the "×" and the "+" are
   visibly larger than in 0.9.11-rc.1 (default 13 pt).
2. Settings → Tab Bar Text Size 18 → Save: the bar grows at once, titles
   and buttons stay aligned, and clicking "×" and "+" still hits. With
   the file tree open, its header row grows with the bar.
3. Shrink the window: the minimum is larger at 18 than at 11.
4. Split view in tab mode: its height follows the taller bar.

## Acceptance criteria

- [ ] The setting exists, applies on Save, and an old file reads as the
      default.
- [ ] The default chosen by the user from the montages is recorded.
- [ ] At 11 pt the bar is pixel-identical to today (montage).
- [ ] No overlap or hit-box mismatch at any size in the range.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## What was done

- `tab_bar.rs`: the 38 constants became `TabBarMetrics`, built by the pure
  `const fn metrics(size)`: each value is T0127's at 11 pt, scaled by
  `size / 11` and rounded (`scaled`). `bar_top_gap` (4 px under the menu)
  does not scale. The close box's reach past the right padding became the
  scaled `close_box_overhang` (4 at 11 pt), found by the close-box test.
  The bar keeps its metrics in `TabBarState`; layout, drawing and hit test
  take them as `m`. The live value for other layouts is a UI-thread
  `CURRENT`, read by `bar_height()` (in place of `TAB_BAR_HEIGHT`) and
  set by `set_text_size` at startup and on Save.
- `settings.rs`: `tab_font_size: u32` (default 13), with
  `DEFAULT_TAB_FONT_SIZE` and `TAB_FONT_SIZE_RANGE = 10..=20`; the value
  is clamped where it is used (`metrics_for_setting`).
- Settings dialog: "Tab Bar Text Size:" under Font Size, T0145's
  `ranged_int_input` with the hint "(10–20)". Named "Tab Bar" so it is
  not read as the indentation "Tab Size" right below it.
- Apply on Save (`dispatch::apply_tab_text_size`): the bar relayouts and
  sets its height in its Flex column (`TabBar::apply_text_size`), the file
  tree's header row follows (`TreePanel::follow_bar_height`), the split
  column recalcs (a split view in tab mode follows), and the minimum
  window size follows on the next loop turn (T0143).
- Users of the old const: `main_window.rs`, `split_panel.rs`,
  `tree_panel.rs` read `bar_height()`.
- The minimum window size with T0146's menu floor (merged from master):
  the editor's minimum reads the tab bar's live metrics through
  `TabBar::min_width`, so it grows with the text at once. From
  ferrispad-90's review of #294, done here:
  - `MenuWidthCache` (`menu.rs`, held in `LayoutWidgets`): the menu bar's
    width was measured on every loop iteration, mouse moves included. It
    is now measured only when a top-level label, its font or size
    changes, and the measure restores FLTK's current font.
  - The start page's minimum is clamped to the screen's work area
    (`main_window::work_area_of`, shared with `apply_min_size`), and is
    applied again when a top-level menu appears while the page shows.
- Screenshot scenarios: `tab-bar-sizes.sh` (every part of the bar at
  `TAB_SIZE`, with the fixture plugin `diff-demo` for the diff tab),
  `tab-bar-live.sh` (13 → Settings → 20 → Save, then the split view) and
  `tab-bar-live-tree.sh` (the tree's header follows).

### Verified in the real app (shoot.sh, isolated Xvfb)

- 11 pt is pixel-identical to master, light and dark (`compare -metric
  AE` = 0).
- 9 pt is too small to read; 10 pt reads. 17 and 20 pt show no clipping;
  at 20 pt long titles end in an ellipsis and the bar's minimum width
  grows (about 711 px with a diff tab), clamped to the work area.
- The Settings dialog at font 16 and 18, light and dark: the new row fits,
  nothing clipped.
- Save at 20: the bar, the tree's header and a split view in tab mode take
  the new height at once.

## Affected files

- `src/ui/tab_bar.rs` (metrics), `src/app/domain/settings.rs`,
  `src/ui/dialogs/settings_dialog.rs`, `src/ui/main_window.rs` and every
  user of `TAB_BAR_HEIGHT`.
- `src/dispatch.rs`, `src/ui/tree_panel.rs`, `src/ui/split_panel.rs`,
  `src/main.rs`.
- `src/ui/menu.rs` (`MenuWidthCache`), `src/ui/start_page.rs` (the
  clamp), `tests/fltk_main_thread.rs`, `tests/settings_persistence.rs`.
- `docs/pr/scenarios/tab-bar-sizes.sh`, `tab-bar-live.sh`,
  `tab-bar-live-tree.sh`, `plugins/diff-demo/`, `fixtures/diff-me.txt`.

## Notes

- Origin: the user, 2026-11-30.
- Depends on T0146 (the menu floor in the minimum width), because both
  change `editor_min_size`.
- **Decided by the user, 2026-11-30: default 13, range 10–20** (relayed
  by ferrispad-03). The ticket planned 9–20; the 9 pt montage was too
  small to read, so ferrispad-39 and ferrispad-03 proposed 10–20, and the
  default from 11, 13 and 15.

## Review

ferrispad-90 approved at 321494c:
- the full gates;
- five mutants, each caught by its test (the range clamp, the
  close-box offset, the cache key, the font restore, the start-page
  clamp);
- every montage read edge by edge, with no clipping at 10 or 20 pt.

Two doc nits were fixed forward in 7ef222e. The startup window size that
39 saw while shooting is pre-existing (T0143). It is T0150, not this
ticket.

## User verification

The user verified on 2026-11-30 ("ok 300"): the larger tab text by
default (13 pt), the setting applied on Save at 20 and at 10, and the
menus kept whole at the minimum width.
