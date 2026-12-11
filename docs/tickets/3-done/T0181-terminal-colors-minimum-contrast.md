---
id: T0181
title: Draw the terminal's colors at a readable minimum contrast
status: done
created: 2026-12-11
severity: moderate
area: ui
release: 0.9.11
depends-on: [T0179]
issue: 365
---

## Goal

The terminal panel draws the colors a program asks for (the 16 ANSI
colors, the 256-color palette and 24-bit RGB) as they are, on light and
dark themes alike. Only near-black on dark and near-white on light are
swapped (`TerminalTheme::effective_fg`). So a colored `ls` or a test run
can be unreadable: on a light theme yellow is 1.27–1.45:1, green
1.62–1.84:1, cyan 1.48–1.69:1 and bright green 1.02–1.16:1. On a dark
theme bright black is 1.94–2.25:1, bright blue 2.84–3.29:1 and magenta
3.16–3.66:1. The user's decision: **minimum contrast is always on**. Every
color the terminal draws is pushed to 4.5:1 against what it is drawn on,
keeping its hue. It is not a setting.

## In scope

- `effective_fg` (`src/ui/terminal_panel.rs`): every glyph color, from the
  palette, 256-color or RGB, is pushed to 4.5:1 against its effective
  background (the cell's own, or the terminal's), keeping the hue. Lighter
  on a dark background, darker on a light one (`push_to_contrast` in
  `src/ui/color.rs` already does this). This replaces the near-black and
  near-white special cases with one rule.
- A color that already reaches 4.5:1 is drawn unchanged.
- The cursor block and the glyph under it stay readable.
- Expose the palette (`ansi_to_color`, or a public table) and the
  effective color as public functions, so the guard calls the real code.
- `tests/ui_surfaces.rs`: remove this ticket's entries (terminal ANSI)
  from the guard's named exception list, and make the terminal check call
  the real functions in place of its mirrored literals.

## Out of scope

- A user setting for it: the user chose always on.
- The terminal's background color, the header and the close button
  (T0179).
- The tab bar's group colors (T0180).

## How to test

### Regression test

```bash
nix develop -c cargo test --lib terminal     # contrast_tests, the grid and VTE tests
nix develop -c cargo test --test ui_surfaces # the surface guard, all 256 colors
```

(On the host, through the gates' private display: `scripts/gates.sh`.)

- Before the fix: `every_terminal_color_reads_on_the_terminal_background`
  (4535 colors below 4.5:1), `every_terminal_color_reads_on_a_colored_cell_background`
  (13889) and `the_cursor_block_reads_under_its_glyph` fail. The guard
  fails with `effective_fg` returning its input, for example
  `Base16OceanLight: terminal ANSI 3: (208, 208, 0) on (224, 226, 230) is
  1.27:1 (< 4.5)`.
- `default_text_keeps_its_look_on_every_theme`: the default text on every
  built-in theme, light and dark slot, is what it was before T0181.
  `explicit_white_and_black_go_through_the_rule`: SGR 37 and 30 are not.
  `default_foreground_is_not_ansi_white` and
  `reverse_video_of_the_default_colors` (VTE): SGR 39 and 0 give
  `DEFAULT_FG`; reverse video of the defaults fills with ANSI 7.
- After the fix all pass, with no terminal exception left in the guard,
  and the full suite stays green.

### Manual repro

From the checkout, with a throwaway config (your own settings are not
touched). The fixture plugin opens a terminal that `cat`s the colored
fixture; `cat` is approved in the throwaway `settings.json`.

```bash
T=$(mktemp -d)
export XDG_CONFIG_HOME=$T/config XDG_DATA_HOME=$T/data XDG_CACHE_HOME=$T/cache
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r docs/pr/scenarios/plugins/terminal-demo "$XDG_CONFIG_HOME/ferrispad/plugins/"
printf '{"theme_mode": "Light", "plugins_enabled": true, "plugin_approvals": {"dir:terminal-demo": {"approved_commands": ["cat"], "denied_commands": []}}}\n' \
  > "$XDG_CONFIG_HOME/ferrispad/settings.json"
nix develop -c cargo run -- docs/pr/scenarios/fixtures/terminal-colors.ans
```

1. Plugins → Terminal Demo → Show Colors. The terminal panel opens on the
   right with the fixture's output.
2. Light theme: 33 (yellow), 92 (bright green), 36 (cyan), `latest`,
   `fifo` and `ignored` read in a darker tone of their own hue (before,
   they nearly vanished). The heading lines (the default text) stay
   near-black, as before.
3. Quit, set `"theme_mode": "Dark"` in that `settings.json`, run again,
   step 1: 90 (bright black) and 94 (bright blue) read; `src`, `ok`,
   `FAILED` and `old.tar.gz` show in blue, green and red (before, they
   were drawn white). The default text is the same light gray as before.
4. On both themes the `on a background` samples (yellow on yellow, blue on
   blue, white on white, black on black) read, in a tone of their color.

Montages: `docs/pr/scenarios/terminal-colors.sh` with `compare.sh`, light
and dark, for the user's OK (a visible change).

## Acceptance criteria

- [ ] Every color the terminal draws is at least 4.5:1 on what it is
      drawn on, light and dark, with its hue kept.
- [ ] A color that already reaches 4.5:1 is drawn unchanged.
- [ ] The guard calls the real palette and the effective color, and its
      exception list has no terminal entry left.
- [ ] Light and dark montages, approved by the user.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## As built

- **The rule** (`src/ui/terminal_panel.rs`, `pub fn effective_fg`): a
  color a program sets is drawn as it is when it reaches 4.5:1
  (`TERMINAL_MIN_CONTRAST`) on what it is drawn on (the cell's own
  background, or the terminal's), and otherwise moved to the nearest
  color of its own hue that does. The near-black and near-white special
  cases are gone. The old near-black case also caught dark red, green and
  blue (brightness under 80), which a dark theme drew white; they now keep
  their hue.
- **`nearest_with_contrast`** (`src/ui/color.rs`), not `push_to_contrast`:
  the red test showed two limits of `push_to_contrast` here. Its fixed,
  truncated steps turned a saturated color's hue by up to 18° near white,
  for example (204, 0, 255) drawn as (239, 223, 255) on red. Its direction,
  by `brightness() < 128`, left black at 4.13:1 on bright blue
  (85, 85, 255), where only white reaches 4.5:1. The new helper bisects the
  mix toward white or black, rounded once, and goes first toward whichever
  of white and black reads better on that background.
  `push_to_contrast` is unchanged, so the widgets that use it keep their
  look.
- **The default text keeps its look** (orchestrator's decision for the
  user, option B): the grid stored the default foreground (SGR 39, SGR 0,
  blank cells) as ANSI 7, so the single rule darkened it only to 4.5:1 on
  light themes: (100, 100, 100) where it was (30, 30, 30). It now has its
  own value, `grid::DEFAULT_FG`, drawn in the theme's terminal text: ANSI 7
  (208, 208, 208) on a dark background, (30, 30, 30) on a light one, as
  before. An explicit SGR 37 or 30 is a color the program set and goes
  through the rule. Reverse video of the default colors fills the cell
  with ANSI 7, as before. The default background (SGR 49) was already
  its own value (`TransparentBg`, the terminal's background): no change.
- **The cursor**: the glyph under the block is drawn in the cell's
  background (`cursor_glyph_color`), so block and glyph keep the cell's
  contrast; it was the terminal's background, which a colored cell could
  match.
- **Cost**: a color that already reads costs one contrast check. The
  moved color is cached per (fg, bg) pair for each draw.
- **Public for the guard**: `vte_handler::ansi_to_color`,
  `terminal_panel::{effective_fg, terminal_background, cursor_glyph_color}`.
  `tests/ui_surfaces.rs` (from T0179, merged in) checks all 256 palette
  colors through them on every theme, and its T0181 exception is deleted.
- **Scenario**: `docs/pr/scenarios/terminal-colors.sh` with the fixture
  plugin `plugins/terminal-demo` (Plugins → Terminal Demo → Show Colors
  `cat`s `fixtures/terminal-colors.ans` in the terminal panel).

### Red tests, then green

Outputs are in `~/Code/personal/ferrispad-wt/T0181.saved/`.

- `red-unit.txt`: the three `contrast_tests` failed on the old
  `effective_fg`: 4535 colors below 4.5:1 on the test backgrounds, 13889
  on the 16 cell backgrounds, and a cursor block (220, 220, 220) under a
  glyph in (224, 226, 230).
- `red-guard-mutant.txt`: `ui_surfaces` with `effective_fg` returning its
  input fails, 1024 `terminal ANSI` lines, for example
  `Base16OceanLight: terminal ANSI 3: (208, 208, 0) on (224, 226, 230) is
  1.27:1 (< 4.5)`. The guard calls the real code.
- `red-default-text-mutant.txt`: `default_text_keeps_its_look_on_every_theme`
  with the default text sent through the rule fails:
  `Base16OceanLight (dark: false)` `(100, 100, 100)` vs `(30, 30, 30)`.
- Review fix: `nearest_with_contrast_moves_no_further_than_needed`
  (`color.rs`) pins "nearest": for every 256-color sample it moves on the
  test backgrounds, the mix 2% short of the result stays below 4.5:1. The
  reviewer's mutant M4 (the result overshot 15% toward white or black)
  passed every other test; it fails this one, 9882 overshoots
  (`nearest-M4-red.txt`), for example `Base16OceanDark: (0, 0, 0) moved
  to (189, 189, 189), but (184, 184, 184) already reads (6.66:1)`.
- `green-unit-2.txt`: `cargo test --lib terminal`, 38 passed. The full
  gates pass in the pre-commit hook on every commit.

## Affected files

- `src/ui/terminal_panel.rs`: `effective_fg` and its callers (cell
  glyphs, cursor), the unit tests.
- `src/ui/color.rs`: `nearest_with_contrast`.
- `src/app/services/terminal/grid.rs`: `DEFAULT_FG`.
- `src/app/services/terminal/vte_handler.rs`: `ansi_to_color` made
  public; SGR 39 sets `DEFAULT_FG`.
- `tests/ui_surfaces.rs`: the exception list and the terminal check.
- `docs/pr/scenarios/`: `terminal-colors.sh`, `plugins/terminal-demo/`,
  `fixtures/terminal-colors.ans`, a README row.

## User verification

2026-12-11: the user verified PR #367 ("ok 367") from the page and the light and dark terminal montages: program colors read on every theme with their hue kept, and text with no color set looks as before.

## Notes

- Origin: T0179's wider contrast guard (`tests/ui_surfaces.rs`), at the
  user's request that every surface reads, not only the dialogs.
- ANSI 0 (black) is `Color::XtermBlack`, FLTK palette index 0. That is
  `Color::Foreground`, so it follows `app::foreground` and is not a
  literal black. The push must work on its resolved RGB.
- `effective_fg` runs per cell on each draw. Keep it cheap, for example
  by caching the pushed color per (fg, bg) pair for the current theme.
- Bold is drawn at regular weight and SGR 2 (dim) is not handled; neither
  changes here.
