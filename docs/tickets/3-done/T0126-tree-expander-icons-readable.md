---
id: T0126
title: The file tree's open/close (+/−) boxes are readable on dark themes
status: done            # todo | review | done
created: 2026-11-28
severity: minor
area: ui
release: 0.9.11         # the planned release
depends-on: []
issue: 256
---

## Goal

On a dark theme, the file tree's open/close button next to a folder (FLTK's
"[+]" / "[−]" box) is drawn as a plain white square: its "−" or "+" is
light grey on white and can't be seen. On light themes the box reads as
a black sign on white. Observed on master 935bf2c with shoot.sh, in all
four dark built-in themes (Base16 Ocean, Mocha, Eighties, Solarized).
Noted by ferrispad-90 during a review on 2026-11-28.

**Cause.** FerrisPad sets no open/close icon, so FLTK draws its default
(`Fl_System_Driver::tree_draw_expando_button`, `Fl_Tree_Prefs.cxx`):
- an 11×11 box filled with the global `FL_BACKGROUND2_COLOR`, which
  FerrisPad never sets, so it stays white;
- a 1 px `FL_INACTIVE_COLOR` outline;
- the sign in the global `FL_FOREGROUND_COLOR`. On a dark menu,
  `dispatch::retheme_panels` sets that to light grey (230, 230, 230) for
  the menu text (`theme::menu_foreground`).

So the sign follows the theme and its box does not. On macOS FLTK draws
a ▶/▼ triangle in `FL_FOREGROUND_COLOR` on the tree's own background
instead, which already reads.

## In scope

- The tree panel gives its tree its own open and close icons. They keep
  FLTK's geometry: the same 11×11 box, 1 px outline, and a 5 px sign at
  the same place. Their colors come from the panel's theme:
  - fill: the tree's background;
  - outline: the connector color (`text_dim`);
  - sign: the item text color (`text`).
  They are rebuilt on every theme change, so they are never hand-coded.
- Only the icons change. The global `FL_BACKGROUND2_COLOR` stays as it is,
  because changing it would restyle every input and list that uses it.
- macOS keeps FLTK's own triangles, which already read there.
- A regression check: on every built-in theme, dark and light mode, the
  sign as drawn contrasts with its fill by at least 3:1 (WCAG non-text).

## Out of scope

- The tree's connector lines and their dotted style (unchanged).
- The global `FL_BACKGROUND2_COLOR` and every other widget's colors.
- The folder and file icons drawn in the labels.

## How to test

### Regression test

```bash
flatpak-spawn --host bash -lc "$PWD/scripts/gates.sh $PWD"    # the full gates
# or just this check, on a private display (as gates.sh runs it):
# cargo test --test fltk_main_thread -- tree_expanders_read_on_every_theme
```

- Before the fix, the check FAILS on the dark themes. The sign as drawn
  is FLTK's default, `FL_FOREGROUND_COLOR` (230, 230, 230) on
  `FL_BACKGROUND2_COLOR` (255, 255, 255): 1.25:1.
- After the fix, it passes on all 7 built-in themes in both modes, and
  the full suite stays green.

### Manual repro (isolated, through the new-pr skill)

1. `compare.sh docs/pr/scenarios/file-tree-folders.sh <outdir>` (new:
   "project" open, "src" and "docs" closed), and its Solarized variant
   `file-tree-folders-solarized.sh`.
2. Look at the boxes left of "project", "src" and "docs" in the
   `tree-folders-dark` montage.
3. Before: white squares whose "−" and "+" can't be seen. After: boxes
   on the tree's background with a visible sign in the text color. In
   light, compare the boxes with the old look.

## What was done

Branch `ticket/T0126`, from master 935bf2c.

- `tree_panel.rs`:
  - `expander_pixels(plus, colors)` draws FLTK's default box as pixels,
    with the same geometry as `tree_draw_expando_button`.
  - `ExpanderColors` takes the theme's colors: the tree background, the
    connector color and the item text color.
  - `TreePanel::set_expander_icons` builds both icons and sets them on
    the tree. The panel keeps them alive in `expander_icons`, and drops
    the previous pair only after the tree points at the new one.
  - `apply_theme` calls it on every theme change, except on macOS, which
    keeps FLTK's triangles.
- The global `FL_BACKGROUND2_COLOR` is untouched.
- Tests:
  - the red check `main_thread_checks::tree_expanders_read_on_every_theme`,
    registered in `tests/fltk_main_thread.rs`;
  - the pure `expander_icons_keep_fltks_geometry`, which pins the box,
    the "+" and the "−" pixel by pixel.
- New public scenarios: `file-tree-folders.sh` and
  `file-tree-folders-solarized.sh`, with the fixture plugin
  `plugins/tree-folders` (an open folder and two closed ones).

### Red first

The check failed on master's code, before the fix, on every theme whose
menu is dark (Base16 Ocean, Eighties and Mocha Dark, Solarized Dark, in
both dark-mode settings), for the bug's reason. Example:
`Base16EightiesDark (dark mode true) open box: sign (230, 230, 230) on
(255, 255, 255) is 1.25:1`. The light themes passed: a black sign on
white. Saved in `~/Code/personal/ferrispad-wt/tree-icons.saved/red-T0126.txt`.
Green after the fix.

### Seen in the app (compare.sh, master 935bf2c vs this branch)

- **`file-tree-folders`**, Base16 Ocean and Solarized, light and dark:
  - dark: master shows white squares with no visible sign; the branch
    shows dark boxes with a light "−" and "+";
  - light: the look is kept. The box's fill goes from white to the
    tree's background, its border from dark grey to the connector grey,
    and the sign from black to the item text color.
- **`file-tree`**, **`file-tree-github-mocha`** and
  **`file-tree-github-eighties`** (the T0109 scenarios, both shots).
- Every pair differs only in the boxes: 11×11 at (21,94), or the
  23×51 area holding the three boxes. The one exception is four
  pixels at the editor frame's corners in the Mocha dark selected
  shot, changed by 2/255. That is noise of master's own run: its
  selected and unselected shots already differ there.
- **At 150%** (ferrispad-90's review question): FLTK's keyboard screen
  scaling (Ctrl+plus four times, so the window is shot at 1650×1110), in
  a temporary scenario that is not committed. FLTK scales the 11 px
  images smoothly. The boxes stay square, the signs stay centred, and
  the edges are a little softer than master's vector box.

## Acceptance criteria

- [x] On every dark built-in theme, the open/close box shows a visible
      sign that matches the tree's text.
- [x] Light themes keep their established look, and the user approves
      the before/after montage, light and dark.
- [x] The regression check failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` is green (fmt, clippy `-D warnings`, test).

## Affected files

- `src/ui/tree_panel.rs`: the expander icons (pixels and colors), kept
  alive by the panel and set in `apply_theme`; a `main_thread_checks`
  module.
- `tests/fltk_main_thread.rs`: registers the check.

## Notes

- `Fl_Tree::openicon()` stores the image pointer and does not copy it. A
  fltk-rs image deletes its `Fl_Image` when its last handle is dropped,
  so the panel keeps its own handle to each icon for as long as the tree
  uses it.

## User verification

The user approved the look in both themes on 2026-11-28, light themes
included, relayed by the orchestrator (ferrispad-03). The reviewer
(ferrispad-90) approved 5d63b7a. The 150% screen-scale check it asked
for is in 055a182. This commit only moves the ticket and updates the
page.
