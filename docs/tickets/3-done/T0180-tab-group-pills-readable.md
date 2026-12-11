---
id: T0180
title: Make the tab bar's group names and hover × readable on every theme
status: done
created: 2026-12-11
severity: moderate
area: ui
release: 0.9.11
depends-on: [T0179]
issue: 366
---

## Goal

A tab group's name is drawn in white on the group's color. That color is
too light for white in most of the seven group colors, and lighter still
under the pointer. In light mode, white on Green is 2.98:1 and on Grey
3.36:1; in dark mode, Green is 4.23:1 and Grey 4.42:1. The hover color, +30
on each channel, fails for every color except Red in dark mode. The × of an
inactive tab under the pointer is 2.35–2.85:1 on the dark themes. The
names and the × must read on every built-in theme (WCAG: 4.5:1 for text,
3:1 for the ×), without changing the established look: **the text stays
white, and the fill gets just dark enough** (the user's rule, as for
T0179's warning bar).

**The user's decision on the montages: "original colors, hover only".**
The darkened group colors (yellow to olive, orange to brown) were turned
down. The pills, chips and underline keep their original colors, so
yellow, orange and some others stay below 4.5:1 for the white name, by
the user's choice. Only the hover changes, plus the × under the pointer.

## In scope

- Group pills (named and unnamed) and collapsed group chips: white text and
  dot kept, original `GroupColor` fills kept (the user's decision). Under
  the pointer, a pill or chip gets slightly darker (×0.85 of its color)
  instead of +30 lighter. The 3 px group underline keeps the group's
  color.
- The × of an inactive tab under the pointer (`inactive_text` on
  `close_hover_bg`) reaches 3:1 on the dark themes.
- The pill and chip colors (rest and hover) become public functions, so
  the guard calls the real code. `draw_tab_bar` uses those functions in
  place of the inline `saturating_add(30)`.
- `tests/ui_surfaces.rs`: the hover × entry is removed from the guard's
  exception list, so the guard checks it. The group names' entry becomes
  a permanent, documented exception (the user's decision). The stale
  check still fails it if it ever stops matching.

## Out of scope

- The terminal's ANSI palette (its own ticket).
- Light versus dark decided two ways (see Notes): a 0.9.12 ticket.
- The tab bar's other colors, which already pass the guard.

## How to test

### Regression test

```bash
nix develop -c cargo test --test ui_surfaces
```

- Before the fix, with the exception entries removed, it fails, for
  example `Base16OceanLight: tab bar Green group name: (255, 255, 255) on
  (60, 170, 80) is 2.98:1 (< 4.5)` and `Base16MochaDark: tab bar × (inactive
  tab) under the pointer: (140, 140, 140) on (88, 80, 72) is 2.35:1 (< 3)`.
- After the fix it passes with only the permanent group-name exception
  left in the tab bar, and the full suite stays green.

```bash
nix develop -c cargo test --lib group_fill
```

- Pins the look the user chose: the original colors at rest, ×0.85 under
  the pointer. A lighter hover or a changed rest color fails it.

### Manual repro

1. `nix develop -c cargo run` on a light theme (Base16 Ocean Light).
2. Open three files and group them (tab right-click → group), then pick
   Green, then Grey.
3. Expect the white group name to read clearly on its pill, at rest and
   under the pointer (before: pale, low-contrast pills).
4. Collapse the group: the chip's "name (3)" reads the same way.
5. Repeat on a dark theme (Base16 Ocean Dark). Hover an inactive tab's ×:
   it stands out from the hover square.

Montages: `compare.sh` with a group scenario covering several group
colors, light and dark, for the user's OK (a visible change).

## Acceptance criteria

- [x] Group pills, chips and underline keep their original colors (the
      user's decision); under the pointer they get darker, not lighter.
- [x] The inactive tab's hover × is at least 3:1 on every built-in theme.
- [x] The guard calls public color functions. Its only tab-bar entry is
      the permanent, documented group-name exception, and that entry
      fails the guard if it stops matching.
- [ ] Light and dark montages, approved by the user.
- [x] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `src/ui/tab_bar.rs`: `group_color_to_fltk`, the pill and chip draw
  (inline `saturating_add(30)`), `theme_colors_from_bg` (`close_hover_bg`
  or the × color).
- `src/app/controllers/tabs.rs`: `GroupColor::to_rgb` and `to_rgb_dark`,
  if the table itself changes.
- `tests/ui_surfaces.rs`: the exception list.
- `docs/pr/scenarios/`: a tab-group scenario.

## What was done

- **Red first.** I removed this ticket's two entries from the guard's
  `EXCEPTIONS` and ran `tests/ui_surfaces.rs` on T0179's code: 87 failures,
  all in the tab bar (`T0180.saved/red.log`). For example `Base16OceanDark: tab bar Orange
  group name under the pointer: (255, 255, 255) on (220, 150, 55) is 2.48:1`
  and `tab bar × (inactive tab) under the pointer: (146, 146, 146) on (74,
  79, 88) is 2.65:1 (< 3)`.
- **`tab_bar::group_fill(color, is_dark, hovered)`** (public): the pill,
  the collapsed chip and the 3 px underline all draw with it.
  - First version (1375951): the group's color darkened just enough for
    white (`color::fill_under_white`), and ×0.85 of that under the
    pointer. Reviewed and approved by ferrispad-f5.
  - **The user turned that look down** (yellow to olive, orange to brown)
    and chose **"original colors, hover only"**. Now `group_fill` returns
    the group's original color, and ×0.85 of it under the pointer, which
    used to be +30 lighter. Yellow, orange and some others stay below
    4.5:1 for the white name, by the user's choice.
- **`tab_bar::close_mark_color(colors, tab_text, tab_hovered,
  mark_hovered)`** (public): the × on its hover square is the full text
  color (`active_text`), for active and inactive tabs alike. Before, an
  inactive tab's × kept the dim text on the square.
- **The guard** calls `group_fill` and `close_mark_color` in place of its
  mirrored literals. The hover × is checked with no exception.
  - The group names (`: tab bar ` + ` group name`) are a **permanent,
    documented exception**: "tab group pill text: original colors kept by
    the user's decision (T0180)". Green: `T0180.saved/green-2.log`.
  - The stale check still guards it. A mutant that darkens the fills again
    makes the entry match nothing, and the guard fails: `exception [":
    tab bar ", " group name"] (…) matches no failure any more: delete it`
    (`T0180.saved/mutant-stale.log`).
- **The user's decision is pinned** by a unit test next to `group_fill`,
  `tab_bar::tests::group_fill_keeps_the_group_color_and_darkens_under_the_pointer`
  (review by ferrispad-f5: with the names excused, nothing else held the
  look). For all seven colors, light and dark: at rest the fill is the
  group's own `to_rgb` / `to_rgb_dark`, under the pointer it is that
  color ×0.85, and white reads better on the hover than at rest. Both
  review mutants turn it red: a lighter hover (`fill.lighten(0.12)`,
  `T0180.saved/mutant-P1.log`: "Red (dark: false) under the pointer is
  not its ×0.85 tone") and a changed rest color (`.lighten(0.2)`,
  `T0180.saved/mutant-P2.log`: "Red (dark: false) at rest is not the
  group's own color").
- **Visible change:** the pills keep their colors. Under the pointer a
  pill or chip gets slightly darker instead of lighter. An inactive tab's
  × on its hover square is in the full text color.
- **Scenario** `docs/pr/scenarios/tab-group-colors.sh`: a saved session with
  all seven colors, four groups expanded and three collapsed. Then the
  pointer on a pill, on a chip and on an inactive tab's ×.

## User verification

2026-12-11: the user rejected the first version (darker group fills: yellow to olive, orange to brown) and chose "original colors, hover only". They verified the redone PR #368 ("ok 368") from the tab-bar strips: at rest the bar is identical to before, a group darkens slightly under the pointer, and the hovered close mark reads on dark themes.

## Notes

- Origin: T0179's wider contrast guard (`tests/ui_surfaces.rs`), at the
  user's request that every surface reads, not only the dialogs.
- **Light versus dark is decided two ways** (not fixed here; the
  orchestrator opens a 0.9.12 ticket for it):
  - some surfaces use the app's dark-mode flag (`PanelTheme.is_dark`,
    `view.dark_mode`): the toast, the update banner, the main window's
    color, the terminal's background, and the tab bar's group colors,
    diff tint and drag colors (`st.is_dark`);
  - others use the syntax background's brightness (`< 128`):
    everything on `DialogTheme`, the menus (`menu_colors_from_bg`,
    `menu_foreground`) and the tab bar's `theme_colors_from_bg`.
  - A light syntax theme in dark mode, or a dark one in light mode,
    mixes the two, for example dark-table group pills on a light bar. The
    guard checks only matching pairs.
