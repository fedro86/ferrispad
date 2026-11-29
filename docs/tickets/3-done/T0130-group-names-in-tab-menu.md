---
id: T0130
title: Group names show as typed in the tab context menu
status: done
created: 2026-11-29
severity: minor
area: ui
release: 0.9.11
depends-on: []
issue: 264
---

## Goal

The tab context menu lists the tab groups under "Move to group". A group
name is put into the menu path as it is, so FLTK reads parts of it as menu
syntax:
- `a/b` becomes a submenu `a` with an item `b`;
- `R&D` shows as "RD" with the D underlined;
- a name starting with `_` adds a divider.

Also, two groups with the same name give one menu item, so only one of them
can be chosen. A group name should show exactly as typed, and every group
should be reachable.

## In scope

- Red tests first, as a pure function. The menu labels for a list of groups
  are built by a function that returns the labels, tested without FLTK:
  - `a/b`, `R&D`, `_x` and `@x` stay one item each and read as typed;
  - two groups named `notes` give two distinct items.
  On master these must fail for the reasons above.
- Every group-derived menu label goes through
  `crate::ui::menu::escape_menu_item`. This covers "Move to group/…" and
  any other place in `build_context_menu` that puts a group name into a
  menu path.
- Duplicate names get one simple, readable rule: the second and later get
  their colour appended, e.g. `notes (blue)`. If that still collides, they
  get a number, e.g. `notes (2)`. The order is the groups' order.
- Unnamed groups keep using their colour name, as today.

## Out of scope

- Group pills and chips in the tab bar: they are drawn with `draw_text`,
  which doesn't parse menu or symbol syntax.
- The rename dialog's validation: names stay free text.
- The rest of the menus.

## What was done

- `src/ui/tab_bar.rs`: `move_to_group_items(groups)`, a pure function,
  builds the "Move to group" menu paths, one per group, in order;
  `build_context_menu` zips them with the groups for the messages.
  - The shown label is the group's name, or its colour for an unnamed
    group, as before.
  - It goes through `crate::ui::menu::escape_menu_item`, so `/`, `\`,
    `&`, `@` and a leading `_` are text.
  - Equal labels: a later group gets ` (<Colour>)` (named groups only),
    and if that is taken too, the lowest free ` (n)` from 2. So
    `notes`, `notes`, `notes` with Blue, Green, Green read `notes`,
    `notes (Green)`, `notes (2)`; two unnamed Red groups read `Red` and
    `Red (2)`.
  - `build_context_menu` has no other place that puts a group name into a
    menu path ("Change color/…" uses the fixed colour names).
- Red tests first, in `tab_bar::tests`. A test helper, `fltk_reads`, models
  how FLTK reads a menu path: `\` escapes, `/` submenus, a leading `_`
  divider, then `&`/`&&` and a leading `@`/`@@` when drawn. (It models a
  leading `@` only; `escape_menu_item` doubles every `@`.)
  - `move_to_group_items_read_as_typed`: `a/b`, `R&D`, `_x`, `@x`,
    `notes@home`, `a\b`.
  - `move_to_group_items_tell_equal_names_apart`.

  On master (e75ef21, with the function extracted unchanged and the tests
  added) both failed (`T0130.saved/red-T0130.txt`):
  ```
  misread group names:
  "a/b" -> "Move to group/a/b" reads ["Move to group", "a", "b"]
  "R&D" -> "Move to group/R&D" reads ["Move to group", "RD"]
  "_x" -> "Move to group/_x" reads ["Move to group", "x"]
  "@x" -> "Move to group/@x" reads ["Move to group", "<symbol @x>"]
  "a\\b" -> "Move to group/a\\b" reads ["Move to group", "ab"]

    left: ["Move to group / notes", "Move to group / notes", "Move to group / notes", "Move to group / Red", "Move to group / Red"]
   right: ["Move to group / notes", "Move to group / notes (Green)", "Move to group / notes (2)", "Move to group / Red", "Move to group / Red (2)"]
  ```
- Gates via `scripts/gates.sh`: lib 731 passed, every binary ok
  (`T0130.saved/gates-T0130.txt`).
- Scenario `docs/pr/scenarios/tab-group-menu.sh`. At source time it writes
  a saved session into the run's own `XDG_DATA_HOME`: an ungrouped tab,
  then collapsed groups `a/b`, `R&D`, `notes` (Blue) and `notes` (Green).
  It right-clicks the ungrouped tab, opens "Move to group", shoots the
  screen, then picks the fourth item.
  - compare.sh, master e75ef21 against this branch, light and dark.
    Before: `a ▸ b`, `RD` with the D underlined, one `notes`. After:
    `a/b`, `R&D`, `notes`, `notes (Green)`.
  - The menu shots are cropped to the window for the page
    (`uitest-T0130/cmp2/menu-*-compare.png`).
  - After the pick, `notes.txt` is in the green group (`notes (2)`). On
    master the single `notes` item also leads to the green group, since
    FLTK keeps the last of two equal paths: the blue one could not be
    reached.

### Review round 1 (ferrispad-90, on 2ea63e2: changes requested)

1. **Names that differ only by `&` still merged.** FLTK finds an existing
   item with `compare()` (Fl_Menu_add.cxx in fltk-sys 1.5.24), which
   skips `&` on either side, so `RD`, `R&D` and `R&&D` were one item. The
   dedupe compared the labels as typed. Fixed: `move_to_group_items` keys
   `taken` on the label with every `&` removed, for the base, the colour
   and the number candidates alike.
   - Red first, on FLTK itself: a main-thread check,
     `tab_bar::main_thread_checks::move_to_group_has_one_item_per_group`,
     adds the paths for `RD`, `R&D`, `R&&D`, `notes` ×2, `a/b`, `a`, `_x`
     to a real `MenuButton` and counts the leaf items. On 2ea63e2's
     function it failed (`T0130.saved/red-T0130-amp.txt`):
     ```
     one menu item per group; FLTK holds ["RD", "notes", "notes (Blue)", "a/b", "a", "_x"]
       left: 6
      right: 8
     ```
   - A pure test, `move_to_group_items_tell_ampersand_variants_apart`:
     `RD`, `R&D`, `R&&D` read `RD`, `R&D (Blue)`, `R&&D (2)`.
2. **Doc comment.** `move_to_group_items` had been inserted between
   `build_context_menu`'s doc comment and that function. It now sits above
   that comment.

Gates via `scripts/gates.sh`: lib 732 passed, `fltk_main_thread` 16 passed
(`T0130.saved/gates-T0130-amp.txt`).

## User verification

- Approved by the user on 2026-11-29 ("ok 267", relayed by the
  orchestrator, ferrispad-03).
- Reviewer: ferrispad-90, APPROVE on fcf184b. CI green on fcf184b.

## How to test

1. `scripts/gates.sh`: green, with `move_to_group_items_read_as_typed`,
   `move_to_group_items_tell_equal_names_apart`,
   `move_to_group_items_tell_ampersand_variants_apart` and the main-thread
   check `move_to_group_has_one_item_per_group` (red runs in What was done
   and Review round 1).
2. A compare.sh scenario with groups named `a/b`, `R&D` and `notes` twice.
   Right-click an ungrouped tab and open "Move to group".
   - Before: a submenu "a", "RD" with D underlined, and one "notes".
   - After: `a/b`, `R&D`, `notes` and `notes (<colour>)`, each one item.
3. Manual: create a group, rename it `a/b`, right-click another tab:
   "Move to group" shows `a/b` and moves the tab into it.

## Acceptance criteria

- [x] Each group appears exactly once in "Move to group", written as
  typed, and choosing it moves the tab into that group.
- [x] Gates green; montages read edge by edge, light and dark.

## Affected files

- `src/ui/tab_bar.rs` (`move_to_group_items`, `build_context_menu`) and
  its tests.
- `docs/pr/scenarios/tab-group-menu.sh` and the scenario table in
  `docs/pr/scenarios/README.md`.
