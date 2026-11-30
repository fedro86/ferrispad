---
id: T0146
title: The window's minimum width keeps every top-level menu readable
status: done            # todo | review | done
created: 2026-11-29
severity: minor
area: ui
release: 0.9.11
depends-on: []
issue: 292
---

## Goal

T0143 gave the editor window a minimum size: the tab bar's minimum
(about 168 px) plus the side panels. But the menu bar (File, Edit, View,
Format, Plugins, Help) is wider than that. At the minimum, the last menus
are cut off, and Help and the others can't be read or clicked (the user,
2026-11-29). The minimum width should never be narrower than the menu
bar's natural width.

## In scope

- **The menu bar's natural width:** the sum of its top-level labels'
  widths at the menu's label font, plus FLTK's per-item padding and the
  bar's margins. It is measured from the live `MenuBar` (its top-level
  items), so a Plugins menu, a plugin's top-level entry or a font change
  is covered. A pure function takes the label widths and the padding and
  is unit-tested. The FLTK measurement is a thin wrapper.
- `editor_min_size` (`main_window.rs`) takes
  `max(menu bar width, tab bar and status bar minimum + chrome)`. The menu
  bar spans the whole window, so it is compared with the window width,
  not the editor column. The start page's own minimum (T0108) gets the
  same floor.
- The work-area clamp from T0143 still applies last.
- A main-thread check (private Xvfb): build the real main window, apply
  the minimum, and assert that the last top-level menu item's right edge
  is inside the window. On master it is outside (red).

## Out of scope

- Collapsing menus into an overflow ("»") button.
- The tab bar's own minimum (T0143).

## How to test

### Tests

```bash
nix develop -c cargo test min_window
```

- Pure: menu width from label widths and padding.
- Main-thread: at the minimum width the last menu ("Help") is fully inside
  the window. Before the fix it is clipped.

### Manual check

1. `cargo run`, open a file, and drag the window as narrow as it goes.
   Expected: it stops where "Help" is still fully visible and clickable.
   Before: it stops at about 170 px and the menus are cut.
2. Same on the start page.
3. On the Mac (pending the user): the same drag.

## Acceptance criteria

- [x] At the minimum width every top-level menu is readable and clickable,
      on the editor and on the start page.
- [x] Regression test added and green; it failed before the fix.
- [x] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `src/ui/main_window.rs` (`editor_min_size`), `src/ui/menu.rs` (the
  measurement), `src/ui/start_page.rs` (its minimum floor).
- `src/dispatch.rs` (both callers pass the live menu's width),
  `tests/fltk_main_thread.rs` (the new check),
  `docs/pr/scenarios/min-window-menu.sh`.

## Notes

- Origin: the user, 2026-11-29, after T0143 (#287) landed.

## What was done

- **The measurement** (`src/ui/menu.rs`):
  - `menu_bar_width(label_widths)` is the pure layout of
    `Fl_Menu_Bar::draw`: 6 px in, each top-level label plus 16, and 6 px
    after the last item so it does not touch the window's edge;
  - `menu_bar_label_widths(&MenuBar)` measures the live bar's visible
    top-level items the way `Fl_Menu_Item::measure` does: in the item's own
    label font and size when it has one, else the menu's text font and size
    (`theme.rs` sets that to the app's font size). A single `&` is dropped
    and `&&` counts as one `&`. So a plugin's top-level menu or a font
    change is covered;
  - `menu_bar_min_width` combines the two.
- **The floor:** `editor_min_size` takes `menu_w` and returns
  `max(tab bar or status bar minimum + chrome, menu_w)` as the width. The
  menu bar spans the whole window, so the floor is compared with the
  window width, not with the editor column. `StartPage::enforce_min_window_size`
  takes the same `menu_w`. `dispatch.rs` passes
  `menu_bar_min_width(&state.menu)` to both. The work-area clamp of
  `apply_min_size` still comes last.
- The T0143 check passes 0 for the menu width: it builds no menu, and it
  checks the bars, not the menu.

### Red check

`min_window_fits_the_menu_bar` (`tests/fltk_main_thread.rs`, private Xvfb
:99) builds the real main window and menu, squeezes the window to 120×100
and applies the editor's minimum, then does the same with the start page
shown. It was written against master's signatures. On the unfixed code:

```
thread 'main' panicked at src/ui/main_window.rs:767:9:
editor: the window is 168 px wide at its minimum; the menu bar, to Help, needs 316 px
test min_window_fits_the_menu_bar ... FAILED
```

The start page part was already green on master: its own minimum (one
column, 364 px with this layout) is wider than the menu bar at the default
font. It gets the floor anyway, for a larger menu font or more top-level
menus. After the fix all 27 main-thread checks pass, and the pure tests
`min_window_menu_bar_width_from_label_widths` and
`min_window_menu_label_drops_shortcut_marks` pass.

### Seen in the app

`compare.sh docs/pr/scenarios/min-window-menu.sh --before 1590df5`: the
window is squeezed to 200 px (Xvfb has no window manager, so nothing stops
it), then Format → Font Size → 8 changes the minimum, and FerrisPad grows
the window to its minimum width. On master it stays at 200 px with
Plugins and Help cut off. With the fix it grows to 316 px, with every menu
up to Help whole. On the start page both builds are at 364 px. The
editor montages were rebuilt from the single shots with each shot padded
to 340 px, because compare.sh's label is wider than a 200 px shot. The
gates (`scripts/gates.sh`) are green.

Pending the user: the drag on a real desktop with a window manager
(GNOME), and on the Mac.

## CI fix (the check, not the app)

CI failed the start-page half of `min_window_fits_the_menu_bar` (Linux:
"the window is 213 px … needs 326 px"; macOS: 267 against 307), and a
local run passed. Ubuntu's `xvfb-run` opens a 1280×1024 screen, nixpkgs'
a 640×480 one, and with `-s '-screen 0 1280x1024x8'` it failed locally
too. The cause: an earlier check leaves an FLTK group current, so the
check's `build_main_window` became a **subwindow** of the earlier checks'
windows (its parent chain ended in a 900×600 window). The start page's
`top_window()` is then that outer window, and the minimum was applied to
it. In the app the main window is built once, at startup, as a top-level
window. The check now builds its window inside `TopLevelScope` (T0058's
guard for dialogs), and passes on both screens. Its failure message also
reports the window and page width before the minimum is applied.

## Review

ferrispad-90 approved at 83a3bf9: the menu bar measurement, the floor in
both minimums (editor and start page), the work-area clamp applied last,
and the CI fix in the check (`TopLevelScope`). Its notes on caching the
menu width and on the start page's clamp are carried by T0147.

## User verification

The user verified on 2026-11-30 ("ok 294"): with the window dragged as
narrow as it goes, every top-level menu up to Help stays whole, on the
editor and on the start page.
