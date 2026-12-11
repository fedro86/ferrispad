---
id: T0179
title: The side panels (tree, diagnostics) follow the theme like the dialogs, with the same guard test
status: done          # todo | review | done
created: 2026-12-11
severity: minor
area: ui
release: 0.9.11
depends-on: []
issue: 339
---

## Goal

In a plugin's tree panel (the file explorer, or any `tree_view`), the
search box at the top shows "🔍 Find...". When you click it and type, the
text appears in a very light grey that can hardly be seen on the light
theme. Selecting that text with the mouse paints it navy blue with dark
text, which is just as hard to read. The user found both on 2026-12-11.

The cause: `src/ui/tree_panel.rs` styles the box by hand with fixed
colours. The focus handler sets the typed text to `rgb(220, 220, 220)`
(lines ~205–214), a value meant for a dark background. The box never gets
the theme's selection and cursor colours. `apply_theme` (~1001–1016) does
set theme-relative text colours, but the focus and unfocus handlers write
over them with the fixed values, and so do `clear_search` (~306) and the
rebuild (~794).

## Why the earlier theming work missed it

The theming rule (widgets built through the shared themed constructors,
guarded by `unthemed_inputs`/`unthemed_widgets` in
`tests/support/ui_layout.rs`) was applied to the **dialogs** only: the guard
runs over the windows built in `tests/ui_dialogs.rs`. The main window's side
panels were never brought under it, and they still set colours by hand:
`src/ui/tree_panel.rs` has 19 `fltk_rgb(...)` calls and
`src/ui/diagnostic_panel.rs` 9 (for example `browser.set_selection_color(
fltk_rgb(80, 80, 80))`). This ticket closes that gap for the panels, not
just the one search box.

## In scope

- Extend the guard to the side panels, in the style of the existing
  "unthemed inputs" layout checks (`tests/support/ui_layout.rs`,
  `unthemed_inputs`/`unthemed_widgets`): build the tree panel and the
  diagnostics panel in a test (light and dark), and run the same
  `unthemed_widgets` check plus a contrast check on their text, inputs and
  selection. It must fail today, on at least the tree search box, in light
  and dark.
- Style the search box through the shared themed-input path the dialogs
  use (`src/ui/dialogs/widgets.rs`: text, cursor and selection colours from
  the theme), or a helper shared with it. No hand-picked RGB values.
- The placeholder stays dim (`theme.text_dim`), and typed text uses
  `theme.text`. The focus and unfocus handlers and the reset paths read
  those colours from the current theme, so a theme change while the box is
  focused is right too.

## Out of scope

- Search behaviour (what matches, when it filters).
- The tree rows' own selection colour (`tree.set_selection_color`), unless
  the guard test shows it is unreadable too. In that case, list it here and
  fix it the same way.

## How to test

### Regression test

```bash
scripts/gates.sh
```

- Before the fix: the new guard test FAILS for the tree panel's search
  box. Record the reported colours, for example a text colour at contrast
  ratio < 4.5 against the box's background in the light theme.
- After the fix: it passes, and the gates are green.

### Manual check (screenshots, via new-pr)

With `compare.sh`, use a scenario with a plugin `tree_view` (or the file
explorer). Click the search box, type "report", then select the text. The
shots are light and dark, master | branch:
- before: the typed text is almost invisible in light, and the selection is
  navy with dark text;
- after: the typed text and the selection are readable in both themes.

## Acceptance criteria

- [x] Typed text in the tree search box meets contrast ≥ 4.5 against its
      background in light and dark.
- [x] The selection inside the box uses the theme's selection colours,
      readable in both themes.
- [x] No fixed RGB values are left in the search box's styling.
- [x] The guard test failed before and passes after.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/ui/tree_panel.rs`: the search box's construction, its focus and
  unfocus handler, `apply_theme`, and the reset paths.
- `src/ui/dialogs/widgets.rs` (or a shared helper): the themed-input
  styling, if it needs a variant for a flat, borderless box.
- `tests/`: the guard test.

## As built

- **The guard:** `tests/ui_panels.rs` (`side_panels_follow_the_theme`), a
  UI test binary of its own. It builds the tree panel (shown, as a plugin
  shows it) and the diagnostics panel in real windows. On every built-in
  syntax theme, with its own dark flag, it runs:
  - the dialogs' `unthemed_widgets`;
  - a 4.5:1 contrast check on every label drawn inside its widget;
  - the tree's search box while typing: a `Focus` event, as a click sends
    it, then the text must be `theme.text` and read on the box;
  - each diagnostics list entry, in its `@C` color, on the list.

  The diagnostics panel is checked in four states (all passed; errors with
  every level; warnings; info). Each state is checked twice:
  - with the theme applied before the diagnostics arrive;
  - with the diagnostics filled under a built-in theme of the opposite
    brightness, then this theme applied (a light ↔ dark switch while they
    are shown).

  The search box is also checked when it is focused under the opposite
  theme and this theme is applied while it is focused. Colors are compared
  as RGB. These two checks are a *review fix* (ferrispad-3a): the first
  version re-applied the same theme, so a mutant that skipped re-coloring
  the entries on a theme change survived. It now fails with 42 failures,
  such as `(198, 40, 40) on (43, 48, 59) is 2.35:1`
  (`T0179.saved/mut-M1.log`).
  After the box is unfocused empty, its placeholder must be in this
  theme's `text_dim` (second review). Without it, a mutant that left the
  stored colors stale survived (`T0179.saved/mut-M2.log`, 7 failures).
- **Red run** (before the fix, Noto Sans, `--test ui_panels`): 181
  failures, among them:
  - `tree panel, Base16OceanLight: search box text while typing: (220,
    220, 220) on (227, 228, 232) is 1.08:1`;
  - `tree panel, …: input frame FlatBox != INPUT_FRAME`, and `input
    selection (0, 0, 128) != theme (129, 132, 136)` (the navy selection);
  - the header's ↻ and X: `button frame FlatBox … is not a themed button`,
    and `(140, 140, 140) on (36, 40, 50) is 4.38:1` on Base16OceanDark;
  - the diagnostics list: `list not styled as a themed list`, and entries
    such as `@C94 ⚠ … (255, 218, 0) on (250, 250, 250) is 1.32:1` (the
    yellow warning on light), `@C8 • … (85, 85, 85) on (40, 40, 40) is
    1.98:1` (the hint on dark);
  - the warnings header: `label "  ⚠ 1 warning": (255, 255, 255) on (245,
    124, 0) is 2.70:1`.

  The log is in `T0179.saved/red-noto.log`.
- **Shared themed styling** (`src/ui/dialogs/widgets.rs`):
  - `style_text_field` is public, so a panel restyles its own field with
    it;
  - `style_framed_list` gives the look of `list()` to a list a panel has
    already built;
  - `style_icon_button` styles a header's glyph button: flat (`RFlatBox`)
    on `bg`, in `text`. The guard (`unthemed_button`) accepts it as a
    themed look;
  - `Status` (success, error, warning, info, hint) carries the status
    colors, the one place they are defined. `status_bar` gives a status
    bar's colors: white text on the status color, darkened just enough
    (by bisection, keeping the hue) for white to reach 4.5:1.
    `status_text(status, on)` pushes the status color to 4.5:1 on `on`.
- **Tree panel:**
  - no fixed RGB is left; `new()` ends with
    `apply_theme(PanelTheme::default())` (the default syntax theme, dark);
  - `apply_theme` styles the search box with `style_text_field`, and
    stores the (text, placeholder) colors in a shared cell. The focus
    handler and `reset_search` (the show and hide paths) read that cell, so
    a theme change while the box is focused is right too;
  - the header row gets `theme.bg`;
  - the search box now has the dialogs' input frame, a 1 px border.
- **Diagnostics panel:**
  - no fixed RGB is left. The list is a dialog list (frame, shared
    selection) on the editor's background, as the tree panel's;
  - each entry is in its level's `status_text` on that background, as a
    full FLTK color in `@C`;
  - the header is in its status's `status_bar` colors;
  - `apply_theme` re-colors the header and the entries without showing or
    hiding anything.
- **Why the list is on the editor's background and not `input_bg`:** the
  first try used `input_bg`, which is a mid grey on dark themes. Every
  status color had to be pushed almost to white to read on it, and the
  colors were lost (seen in the first montage).
- **Visible changes:**
  - the warnings header keeps its white text. White on the orange
    (245, 124, 0) was 2.70:1, so the bar is darkened just enough, to
    (185, 94, 0), 4.5:1. The other bars already read under white and keep
    their colors. A first version turned the text black; the user chose
    white on a deeper orange (review fix, relayed by the orchestrator);
  - the ↻ and X glyphs are in the text color;
  - the entries' colors are readable on light (the yellow warning was
    1.32:1) and on dark.
- Out of scope, unchanged: the tree rows' selection (`style_panel_selection`,
  T0104), which the guard does not flag.

### Wider scope: every surface (the user's request, 2026-12-11)

The user asked that text contrast hold on every panel and everything
that opens, not only the dialogs, the tree and the diagnostics.

- **The guard** (`tests/ui_surfaces.rs`, one test, private Xvfb). It runs
  on every built-in theme. Text needs 4.5:1; glyphs that carry meaning
  (×, +, arrows) need 3:1.
  - Real widgets, themed as the app themes them:
    - the whole `build_main_window`: menu bar, tab and tree context menus,
      update banner, status bar, the toast at all four levels, the
      terminal and split chrome, tree, diagnostics;
    - the start page;
    - Find and Replace;
    - FLTK's tooltip.
  - What the tab bar, the split view and the terminal draw themselves,
    from the functions that pick their colors.
  - The main editor is left out: its text is the syntax theme's own style
    table.
  - The first run gave 182 failures (`T0179.saved/surfaces-1.log`, then
    `surfaces-2.log` with the editor left out).
- **Fixed here.** One rule throughout: white text stays white and its fill
  darkens just enough (`color::fill_under_white`); dim text lightens just
  enough.
  - The tree's search placeholder, and the plugin settings' placeholders:
    `DialogTheme::placeholder()`, the dim text pushed to 4.5:1 on the
    field. On dark themes it was about 2:1 on the lighter field. The
    dialogs' guard (`unthemed_inputs`) now expects it.
  - `DialogTheme.text_dim` on dark themes is lightened from (140,140,140)
    just enough to reach 4.5:1 on the lightest surface it is drawn on
    (dialog, card or editor background). Before it was 3.73–4.46:1: the
    start page version, ★ Star link and "more...", the Find/Replace hint,
    the split view line numbers. The tab bar's inactive title gets the
    same rule on its tab (4.26 and 4.45 before).
  - The terminal header's ✕ was never themed (1.46:1 on dark). It now
    uses `style_icon_button`.
  - The update banner in dark mode: white kept, the olive darkened just
    enough (4.05 before).
  - The Warning toast. Dark: white kept, the orange darkened as in the
    diagnostics bar (2.70 before). Light: the text darkened to read on
    its pale fill (2.99 before).
  - The start page's Wiki buttons: white kept, the accent darkened just
    enough (2.41–3.78 before). Under the pointer the accent is a deeper
    tone in both modes; before, it was lighter in dark mode, which white
    could not read on. `accent` has no other use.
  - The status bar's warning fill uses the same `fill_under_white`.
- **Left to two follow-up tickets**, on the guard's named exception list
  (`EXCEPTIONS`). An entry that matches no failure fails the guard, so
  each ticket deletes its own:
  - T0180: the tab bar's group names (white on the group colors) and the
    inactive tab's hover ×;
  - T0181: the terminal's ANSI palette (minimum contrast always on).

- **Review fix (ferrispad-3a, at 5cc5ffb).**
  - The stale-entry check could not fire. Its own message names the
    entry's parts, so the `retain()` that drops excused failures dropped it
    too. Mutant J, an entry that matches nothing, passed. Stale messages
    are now collected apart and added after the `retain()`. Mutant J now
    fails: `exception [": nothing fails here "] (T9999) matches no failure
    any more: delete it` (`T0179.saved/mutant-J.log`).
  - The terminal's foreground (ANSI 0) and default text (ANSI 7) are named
    outside the `terminal ANSI ` prefix, so T0181's exception does not
    cover them, and they stay guarded.

### Verification

- `scripts/gates.sh` is green (`T0179.saved/gates-*.log`).
- `compare.sh docs/pr/scenarios/tree-search.sh`, master vs branch, light
  and dark. The new scenario clicks the search box, types "mod" and selects
  it with Ctrl+A.
  - Before: on light the typed text cannot be seen, and the selection is
    navy.
  - After: the text is readable, and the selection is the theme's grey
    band, in both themes. The diagnostics list's colors read on both.

- Review fix (the warning bar): `cargo test --lib status_bar_keeps_white_text`
  checks that every status bar reads under white, that a color which
  already reads is unchanged, and that the warning's is no deeper than
  needed and keeps its hue. `compare.sh docs/pr/scenarios/diagnostics-warning.sh`,
  light and dark: white text on the deeper orange.

## User verification

2026-12-11: the user verified PR #340 ("ok 340") after reading the page and the montages: the tree search text, the diagnostics list, the warning bar (white text on a deeper orange, the user's choice), the start page's Wiki buttons and the lighter dim text on dark themes.

## Notes

- Found by the user on 2026-12-11 while checking a plugin tree panel on the
  light theme.
