---
id: T0147
title: The tab bar's text size is a setting, with a larger default, and the whole bar scales with it
status: todo            # todo | review | done
created: 2026-11-30
severity: ~
area: ui
release: 0.9.11
depends-on: [T0146]
issue: ~
---

## Goal

The tab bar's text and controls are small: tab titles at 11 pt, the close
"×" at 10 pt, and the "+" button and the scroll arrows sized to match
(`tab_bar.rs` constants: `TAB_FONT_SIZE`, `CLOSE_FONT_SIZE`,
`PLUS_FONT_SIZE`, `PLUS_SIZE`, `SCROLL_ARROW_WIDTH`, `ITEMS_HEIGHT`, the
pill paddings). The user wants them 2–4 points larger by default, and a
setting to choose the size (2026-11-30).

## In scope

- **A setting** "Tab Text Size" in File → Settings… (near the editor font
  size), stored as `tab_font_size`. Range 9–20, using T0145's ranged
  number field. An older `settings.json` without it reads as the new
  default. It applies when Settings is saved, with no restart.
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
  file reads as the default.

## Out of scope

- The menu bar's and the status bar's font sizes.
- The editor font (its own setting).
- Per-theme sizes.

## How to test

### Tests

```bash
nix develop -c cargo test tab_bar_metrics
```

- `metrics(11)` equals the old constants. Layouts at 9/13/20 pt have no
  overlap and correct hit boxes. Settings default and round-trip.

### Manual check

1. `cargo run`, open several files: the titles, the "×" and the "+" are
   visibly larger than in 0.9.11-rc.1 (default 13 pt).
2. Settings → Tab Text Size 18 → Save: the bar grows at once, titles and
   buttons stay aligned, and clicking "×" and "+" still hits.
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

## Affected files

- `src/ui/tab_bar.rs` (metrics), `src/app/domain/settings.rs`,
  `src/ui/dialogs/settings_dialog.rs`, `src/ui/main_window.rs` and every
  user of `TAB_BAR_HEIGHT`.

## Notes

- Origin: the user, 2026-11-30.
- Depends on T0146 (the menu floor in the minimum width), because both
  change `editor_min_size`.
