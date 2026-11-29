---
id: T0143
title: The editor window has a minimum size, so the tab bar and the status bar never overlap
status: done            # todo | review | done
created: 2026-11-29
severity: minor
area: ui
release: 0.9.11
depends-on: [T0142]
issue: 286
---

## Goal

With a document open, the main window can be shrunk to almost nothing.
Below some width, the tab bar's right scroll arrow is drawn on top of a
tab, and the bar's buttons overlap each other. The user saw it on macOS
on 2026-11-29 while checking T0142, and it applies to every platform.
The start page already sets a minimum window size while it is shown
(T0108, `StartPage::enforce_min_window_size`). The editor deliberately had
none ("The editor has no minimum window size (T0108)", `start_page.rs`
`hide()`), which leaves the tab bar free to be squeezed below the width
its own layout needs.

## In scope

- **The tab bar's minimum width**, computed by a pure function from its
  layout constants and font metrics: left padding, the scroll arrows, one
  tab at `MIN_TAB_WIDTH`, and the bar's buttons (new tab, list, and any
  other fixed button), with their gaps. Unit-tested.
- **A minimum window size while the editor shows.** Width: the larger of
  the tab bar's minimum (when tabs are on) and the status bar's minimum
  content, plus the window chrome around the editor column (tree panel,
  docked terminal or split, when shown). Height: the menu bar, the tab
  bar, a few text lines and the status bar. Set with `size_range`, and
  recomputed when a side panel opens or closes, the font changes, or the
  start page hides. The start page keeps its own, larger minimum, and
  hiding it applies the editor's instead of `size_range(1, 1, …)`.
- **The tab bar never draws overlapping parts.** At its minimum width and
  above, the arrows, the visible tabs and the buttons never overlap. If a
  layout ever gets less width (a WM that ignores `size_range`), it drops
  tabs from view rather than draw over the arrows or the buttons.
- **Tests.** A pure test of the layout at its minimum width (no two hit
  rectangles intersect). A UI test, on the private Xvfb, that resizes the
  window below the minimum and checks that `size_range` holds, or that
  the layout does not overlap.

## Out of scope

- The start page's minimum (T0108), apart from the hand-over when it
  hides.
- Redesigning the tab bar (T0127's look stays).
- Dialogs' minimum sizes.

## How to test

### Tests

```bash
nix develop -c cargo test min_window
```

- Before: the overlap test fails at a narrow width (for example 200 px),
  where the right arrow's rectangle intersects the last tab's. After: it
  passes, and the window can't be made narrower than the minimum.

### Manual check

1. `cargo run`, open 5 tabs, drag the window as narrow as it goes.
   Expected: it stops at the minimum width; arrows, one tab and the
   buttons are fully visible, nothing overlaps. Before: the arrow covers
   a tab and the buttons overlap.
2. Open the file tree, then the terminal docked at the side: the
   minimum grows by their width.
3. On the Mac (pending the user): the same drag.
4. Screenshots with compare.sh at the minimum width, light and dark.

## Acceptance criteria

- [ ] No overlap in the tab bar or the status bar at any window size the
      window allows.
- [ ] The minimum follows tabs on/off, side panels and font size.
- [ ] Regression test added and green; it failed before the fix.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `src/ui/tab_bar.rs`: the minimum-width function, and the layout guard.
- `src/ui/start_page.rs`: `hide()` hands over to the editor's minimum.
- `src/ui/main_window.rs` and/or `src/app/state.rs`: applying
  `size_range` when the editor shows and when panels change.
- `src/ui/status_bar.rs` (or wherever the status bar lives), if its
  content needs a minimum too.

## Notes

- Origin: the user, 2026-11-29, on macOS, while checking T0142 (#283).
  It predates T0142: the tab bar's relayout is the same, only its timing
  changed.
- Depends on T0142, which moved the tab bar's relayout into
  `resize_callback`. Build on that.

## What was done

### The tab bar never draws one part over another

`src/ui/tab_bar.rs`, `compute_layout`:
- A run of tabs no longer shows "at least one" tab. A tab that doesn't fit
  between the arrows is left out of view.
- When the bar is too narrow even for its two arrows (`available < 0`), it
  shows neither arrows nor tabs.
- The diff tab and the + button are placed only where they fit, right of the
  left arrow (or the left padding).
- At any width, the visible parts never overlap and never leave the bar.

`bar_min_width(diff_tab_width)` is a pure function: the two arrow slots,
one tab at `MIN_TAB_WIDTH`, and the + button and the diff tab with their
gaps. `TabBar::min_width()` applies it with the current diff tab; that is
168 px without one.

### A minimum window size while the editor shows

- `src/ui/main_window.rs`:
  - `editor_min_size(wind, editor, tab_bar, text_size)` gives the width as
    the larger of the tab bar's minimum and `STATUS_BAR_MIN_WIDTH`
    (`status_bar.rs`, 24 Courier-12 characters, 168 px), plus everything
    beside the editor column;
  - it gives the height as `MIN_TEXT_LINES` (3) lines plus everything above
    and below;
  - both are measured from the live layout (window minus editor), so they
    follow the tree panel, the terminal and docked panels as they open and
    close, and the font size;
  - `apply_min_size` calls `size_range` only when the minimum changed, and
    grows a window that is smaller.
- `dispatch::sync_min_window_size` runs on every main-loop iteration, right
  after `sync_start_page`. It is cheap (arithmetic and a cached compare)
  and reactive: no timer.
  - While the start page shows, the start page keeps its own minimum
    (T0108).
  - When the page hides, the editor's minimum is applied in the same
    iteration. `StartPage::hide` no longer resets it to `size_range(1, 1)`.

### Red check (before the fix)

`cargo test --lib min_window` on master's layout (`T0143.saved/red.txt`,
`red-overlaps.txt`): `min_window_tab_bar_never_overlaps` lays 5 tabs out at
every width from 0 to 400 px, with and without a diff tab. It failed with
parts leaving the bar at every narrow width, and with overlaps, for example
`15 px: left arrow [6, 30) overlaps + [-13, 7)`.

### After the fix

- `min_window_tab_bar_never_overlaps` passes.
- `min_window_tab_bar_shows_one_tab_at_its_minimum`: at `bar_min_width`, both
  arrows, one whole tab and + show, with no overlap; one pixel less and the
  tab goes.
- `min_window_editor_size_fits_the_bars`, a main-thread check on a private
  Xvfb, on the real main window:
  - the minimum grows by the terminal's width when it is shown;
  - a window squeezed to 200×150 is grown back to the minimum;
  - there the tab bar is at least its `min_width`, the status bar at least
    `STATUS_BAR_MIN_WIDTH`, and the editor at least three lines tall.
- `docs/pr/scenarios/min-window.sh` with `compare.sh`:
  - Xvfb has no window manager, so `size_range` is not enforced there, and
    the shots show the bar's own guard;
  - at 140 px, master draws the right arrow over the tab, and the branch
    leaves the tab out;
  - at 200 px, both are the same.

## macOS recipe (pending the user)

Build this branch on the Mac (`nix develop -c cargo run`).

1. Open five files as tabs. Drag the window as narrow and as short as it
   goes.
   Expected: it stops at about 170 px wide plus any side panel. The arrows,
   one whole tab and + are visible, nothing overlaps, and at least three
   lines show. Before: the arrow covered a tab and the buttons overlapped.
2. Open the file tree (or a terminal panel) and drag again.
   Expected: it stops wider, by the panel's width.
3. Close every tab (the start page), then reopen a file.
   Expected: with the start page, the window keeps the start page's larger
   minimum; with a file open, the editor's smaller one applies again.

## Review fixes (ferrispad-90 on 068206c)

1. **A long diff title.** The diff tab's title comes from a plugin or an
   agent. At its natural width, "Diff: " plus "very_long_path/" ×30 gave
   2771 px, so `size_range` and a resize past any screen.
   - The diff tab is now laid out at most `DIFF_TAB_MAX_WIDTH` (220 px)
     wide. Its title ends in an ellipsis, as `draw_tab_title` already does
     for a shrunk tab. `bar_min_width` counts it at that width.
   - `apply_min_size` clamps the minimum to the work area of the screen the
     window is on (`screen_num` + `screen_work_area`), through the pure
     `clamp_to_work_area`.
   - Tests: `min_window_a_long_diff_title_is_capped` (a 2000+ px title is
     laid out at most 220 px, and the bar minimum grows by at most that),
     `min_window_is_clamped_to_the_work_area`, and in the main-thread check
     a 100 000 × 100 000 minimum never grows the window past the work area.
   - Mutation (`T0143.saved/red-diff-cap.txt`): without the cap, the diff
     tab doesn't fit even at 800 px and is left out, and the test fails.
2. **A collapsed editor.** `sync_min_window_size` returned when the
   editor's width was ≤ 0, which is exactly when the minimum is needed.
   With the terminal open at 300×200, the editor is −250 px wide, and the
   right minimum, (718, 143), was never applied.
   - The guard is now "the window is not shown yet" (and the editor is not
     hidden by the start page). The work-area clamp keeps a stale reading
     on screen.
   - The main-thread check now lays the window out first; until a real
     resize, Flex has not sized the editor. It squeezes a terminal layout
     to 300×200 until the editor collapses, and asserts:
     - the minimum read there is the same as at full size, (718, 143);
     - applying it grows the window to that minimum, clamped to the work
       area (Xvfb's screen is 640×480).
   - The bars-fit part runs without the terminal, where the minimum fits
     the test screen.
3. **Screenshots** reshot on the branch head, with text captions on the
   page, because the montage labels collide at these narrow widths.

## Review

ferrispad-90 approved c453fea after one round of changes: the diff tab
is capped at 220 px with an ellipsis, the minimum is clamped to the
screen's work area, and a collapsed editor no longer skips the minimum.

## User verification

The user dragged the window narrower with five tabs open, and checked
the start-page hand-over, then approved: "ok 287" (2026-11-29). The
terminal panel is opened only by a plugin, so its larger minimum was
left to the main-thread check, which opens it in the real window.
