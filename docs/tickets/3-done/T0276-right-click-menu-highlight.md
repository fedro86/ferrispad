---
id: T0276
title: Every menu shows its highlighted row, in the colors of the theme
status: done
created: 2027-01-02
severity: moderate
area: ui
release: 1.0.0
depends-on: []
issue: 572
---

## Goal

A right click in the text opens FLTK's own menu (Cut, Copy, Paste). In a light theme the
command under the pointer is black on dark blue and cannot be read. In a dark theme it can
be read, but the blue belongs to no theme.

The cause has two halves. This menu has no widget behind it, so FLTK draws its highlight in
`FL_SELECTION_COLOR`, which FerrisPad never sets: it is still FLTK's dark blue (0, 0, 128).
FLTK would then turn the black text white, but FerrisPad lowers FLTK's contrast level to 10
(`FLTK_CONTRAST_LEVEL`, T0078), and black on that blue passes it.

The user asked for the same check on every other menu. In the light themes the highlight of
the menu bar, of a tab's menu and of the file tree's can hardly be told from the menu: 1.08:1
on Ocean Light, 1.09:1 on Solarized Light and GitHub, against 1.64 to 1.70 in the dark themes.
The choices of the dialogs have 1.39 to 1.41:1 in the dark themes. A custom theme with a
mid-gray background leaves less than 4.5:1 for the text too.

## In scope

- One rule for the highlighted row of every menu, always derived from the theme's background:
  at least 1.6:1 between the row and the menu, and at least 4.5:1 for the text, on the row and
  on the menu, in every built-in theme and in custom ones, mid-gray included.
- Every menu: the menu bar with its submenus, a tab's menu, the file tree's menu, Cut, Copy
  and Paste in every text and field, the choices of Settings and of a plugin's settings, and
  the menus of FLTK's own file chooser.
- It follows every theme change, at startup, in Settings (also the live preview and its
  Cancel) and with the dark mode command.
- The menus of the dark themes that are already clear keep their look.
- Every other thing that FLTK draws in `FL_SELECTION_COLOR` is found and looked at. The marks
  of check and radio buttons and of menu items stay as clear as they are.

## Out of scope

- New commands in this menu, and its translation.
- FLTK's sources: no change in the fork.

## How to test

### Tests (red first)

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --lib -- every_menu_shows dark_menus' scripts/gates.sh
FERRISPAD_GATES_CMD='nix develop -c cargo test --test menu_highlight_ui --test ui_surfaces --test split_view_theme_ui' scripts/gates.sh
```

`every_menu_shows_its_highlighted_row` goes over the colors of every menu, for the built-in
themes and 56 other backgrounds. `menu_highlight_ui` reads back the global colors that FLTK
draws the right-click menu and the check marks in, and checks that the theme manager puts the
highlight back. `ui_surfaces` measures the real menus of the main window, of Settings, of the
color picker and of the file chooser. `split_view_theme_ui` checks that the right-click menu
follows every theme change.

### By hand

1. With a light theme, select a word, right click on it and move over Cut, Copy and Paste:
   the row under the pointer is clearly seen and its command can be read.
2. Open View, Format > Font, and the menu of a tab: the same.
3. View > Toggle Dark Mode, without a restart: steps 1 and 2 again.
4. In Settings, open a syntax theme choice: the same. The check marks are dark blue.
5. Right click in the Find field of Find and Replace: the same.

## Acceptance criteria

- [x] The highlighted row is told from its menu (1.6:1) and its text reads (4.5:1) in every
      menu, built-in theme and tested custom background.
- [x] The highlight follows a theme change at once.
- [x] Every kind of menu is checked with a shot, light and dark, before and after.
- [x] The marks of check and radio buttons and menu items are unchanged.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] The user approves the new look from the shots.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## What was done

- `theme::menu_highlight` is the one rule: a color of the theme where it has 1.6:1 on the
  menu, otherwise stepped away from the menu until it has (`push_to_contrast`, the rule of
  the dialog lists). `menu_colors_from_bg`, the dialogs' choices and the file chooser's menus
  use it, each on its own background.
- `theme::text_menu_colors` computes the colors of the right-click menu of every text, and
  `theme::apply_menu_colors` only sets them, as FLTK's global text and selection colors. It is
  called by `dispatch::retheme_panels` in place of the text color alone.
- `ui::contrast`: FLTK asks for the text of a highlighted row with the index of its global
  foreground, so text in that index is always made readable (4.5:1), on any background.
- The marks. With the gtk+ scheme FLTK draws them in `FL_SELECTION_COLOR` too, and a light
  highlight would make them pale on their white box. `contrast::mark_color` keeps them in
  FLTK's dark blue (0, 0, 128), the disabled ones in the same blend as before.
- The text of a menu is black or white where the theme's own has less than 4.5:1 on it. Only
  custom mid-gray themes are concerned.
- Settings no longer puts its own text color back in FLTK's global after a preview: the
  right-click menu of its fields had the text of one theme on the background of the other.
  The theme manager, which keeps its own colors while open, keeps the highlight too.

The right-click menu keeps its background, FLTK's global one, which FerrisPad sets to the
track of the scrollbars. That color also fills the corner between the scrollbars and is part
of FLTK's shades, so changing it would change other things. In the light themes the highlight
is the one of the other menus. In the dark themes that one has 1.05 to 1.08:1 on this darker
background, so the rule makes the row lighter than the menu, not darker.

### Numbers

Row against menu, and text on the row. "Before" of the right-click menu is the row and its
text in FLTK's dark blue.

| Theme | Menus, before | Menus, after | Text | Right click, before | After | Text |
|---|---|---|---|---|---|---|
| Ocean Dark | 1.69 | 1.69 | 12.0 | 1.01, text 12.83 | 1.82 | 7.1 |
| Eighties Dark | 1.70 | 1.70 | 12.3 | 1.03, text 12.83 | 1.83 | 7.2 |
| Mocha Dark | 1.70 | 1.70 | 11.5 | 1.03, text 12.83 | 1.83 | 6.8 |
| Solarized Dark | 1.64 | 1.64 | 13.2 | 1.08, text 12.83 | 1.74 | 8.0 |
| Ocean Light | 1.08 | 1.78 | 8.1 | 12.60, text 1.31 | 2.03 | 8.1 |
| Solarized Light | 1.09 | 1.77 | 8.5 | 13.22, text 1.31 | 2.04 | 8.5 |
| InspiredGitHub | 1.09 | 1.79 | 9.0 | 14.30, text 1.31 | 2.08 | 9.0 |
| custom, gray 127 | 1.57 | 1.75 | 5.0 | 2.25, text 12.83 | 1.66 | 4.9 |
| custom, gray 130 | 1.06 | 1.60 | 6.7 | 3.78, text 1.31 | 1.73 | 7.3 |

### What else FLTK draws in `FL_SELECTION_COLOR`

| What | In FerrisPad |
|---|---|
| Marks of check and radio buttons and menu items | Kept in the dark blue. Settings is the same before and after, pixel for pixel, light and dark. |
| `Fl_Input_`, `Fl_Text_Display`, `Fl_Browser_`, `Fl_Tree`, `Fl_Menu_` (default) | Every one that FerrisPad creates sets its own selection color: no change. |
| The field of FLTK's own question for a new folder, in its file chooser (`fl_input`) | Takes the new color: text selected there is on the theme's highlight, and reads. |
| `Fl_Help_View`, `Fl_Adjuster`, `Fl_Shortcut_Button` | Not used. |

The terminal and the diagnostics do not open this menu.

### Red tests

The right-click menu alone, before any fix:

```
Base16OceanLight: (0, 0, 0) on (0, 0, 128) = 1.31:1
SolarizedLight: (0, 0, 0) on (0, 0, 128) = 1.31:1
InspiredGitHub: (0, 0, 0) on (0, 0, 128) = 1.31:1
```

Every menu, with the right-click menu in the highlight of the others and no rule yet (250
lines in all):

```
Base16OceanDark, right click in a text: row on menu (35, 39, 48) on (30, 33, 41) 1.08:1
Base16OceanDark, a dialog's choice: row on menu (68, 72, 80) on (90, 93, 101) 1.39:1
Base16OceanLight, menu bar, tab, tree: row on menu (221, 222, 226) on (213, 214, 217) 1.08:1
SolarizedLight, menu bar, tab, tree: row on menu (234, 227, 209) on (224, 218, 203) 1.09:1
gray 127, menu bar, tab, tree: text (230, 230, 230) on (136, 136, 136) 2.84:1
```

### After the review

- The first version of `every_menu_shows_its_highlighted_row` set FLTK's global colors in the
  library's test binary, where tests run next to each other. The global text color is the
  terminal's black too, so `every_terminal_color_reads_on_a_colored_cell_background` failed.
  The unit test now only computes; what reads FLTK's globals is in `tests/menu_highlight_ui.rs`,
  a binary of its own. The library's tests with the filters `every_ contrast` and 16 threads:
  12 of 12 runs pass; with the call put back, 12 of 12 fail.
- Each of these was put back on purpose, and a test fails for each: the button color as the
  highlight of the file chooser's Favorites menu (1.19:1 on Ocean Dark) and of the color
  picker's mode choice (1.39:1), the dark blue of the marks on other backgrounds, the text of
  a highlighted row left to FLTK's rule, and the theme manager without either of the two
  places that put the highlight back.

## Affected files

- `src/ui/theme.rs`, `src/ui/contrast.rs`, `src/dispatch.rs`
- `src/ui/dialogs/widgets.rs`, `settings_dialog.rs`, `theme_manager.rs`
- `tests/menu_highlight_ui.rs`, `tests/ui_surfaces.rs`, `tests/split_view_theme_ui.rs`
- `docs/pr/scenarios/`: `right-click-menu.sh`, `-split.sh`, `-viewer.sh`, `menu-highlight.sh`,
  `menu-highlight-chooser.sh`

## Notes

- Reported by the user on 2027-01-02. It is in 0.9.11 too.
- In FLTK: `Fl_Text_Display::handle_rmb`, `Fl_Input::handle_rmb`, and `Fl_Menu_Item::draw`,
  which takes `FL_SELECTION_COLOR` when the menu has no widget.
- Made wider on 2027-01-02, on the user's request: every menu, not only this one.

## Approved (2027-01-02)

The user approved the PR, with the changed look, and its merge.
