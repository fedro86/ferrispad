---
id: T0150
title: The window opens at its saved size, and does not grow wider at every launch
status: review          # todo | review | done
created: 2026-11-30
severity: major
area: ui
release: 0.9.11
depends-on: []
issue: 302
---

## Goal

Since T0143 (#287, after 0.9.11-rc.1, so unreleased), the main window
opens **larger than its saved size**. With `settings.json`'s window at
1100×740, master opens at 1268×1136 under the new-pr skill's `shoot.sh`
(ferrispad-39, while shooting T0147, 2026-11-30).

The width fits one rule. On the first loop turn after `show()`, the editor
has not been laid out yet (width ≈ 0). `editor_min_size` then counts
almost the whole window as chrome, so the minimum becomes the window width
plus the tab bar's minimum: 1100 + 168 = 1268. `apply_min_size` grows the
window to that "minimum". `sync_min_window_size` lets a collapsed editor
through on purpose ("A collapsed editor (width <= 0) … does not stop
this"). T0147's larger tab text (default 13 pt) makes the step bigger
(168 → 197 px) but does not cause it.

The geometry saved on close is the current one (`geometry_to_save`), so
the grown window is likely saved, and it would **creep wider at every
launch** up to the work area. The height (740 → 1136) is not explained by
the same arithmetic, so it has to be measured too.

## In scope

- **Red test first**, on a private display (main-thread UI check, as in
  T0143/T0146):
  - build the real main window at a saved geometry, run the startup
    sequence through the first `sync_min_window_size`, and assert that
    the window keeps its saved width and height. It must fail on master
    with the observed growth;
  - two consecutive "launches" (save geometry on close, reopen) leave
    the size unchanged.
- **Fix:** measure the minimum only after the first layout, or lay the
  window out before measuring, so a not-yet-laid-out editor never counts
  as chrome. A really collapsed editor (T0143's case) must still get its
  minimum. Prefer one rule over a startup special case.
- Find and fix the cause of the height growth, with its own assertion.

## Out of scope

- Changing the minimum sizes themselves (T0143, T0146, T0147).
- Window placement across monitors.

## How to test

### Tests

```bash
scripts/gates.sh     # the new checks run under the private Xvfb
# or only them:
nix develop -c cargo test --test fltk_main_thread -- startup_ min_window live_resize
```

Both new checks (`main_window::main_thread_checks`) run one launch the way
`main` does (`launch_at`): build the window at the saved rect, show it,
then what `sync_start_page` does before any tab, then what
`sync_min_window_size` does once a tab shows the editor.

- `startup_keeps_the_saved_size`: saved 600×460 (under the gates' 640×480
  Xvfb, above every minimum) opens at 600×460. Width and height are
  checked apart. **Red on master:**
  `width: saved 600 px on a 640 px screen, opened at 640 px` and
  `height: saved 460 px on a 480 px screen, opened at 480 px` (both
  stopped only by the screen).
- `startup_does_not_creep_launch_after_launch`: from a saved 300×300 (below
  the minimums), three launches in a row, each from the last one's size,
  give the same size. **Red on master:**
  `saved 300x300, then each launch from the last one's size: 468x399,
  636x480, 640x480`: +168 px per launch, the tab bar's minimum, until the
  screen stops it.
- T0143's `min_window_editor_size_fits_the_bars`, T0146's
  `min_window_fits_the_menu_bar` and T0142's live-resize checks stay green.

### Manual check

1. With a throwaway config (`XDG_CONFIG_HOME` in a temp folder), start
   FerrisPad, resize the window to about 1000×700 and close it.
2. Start it again: same size. Close and start a third time: still the
   same. Before the fix it grows wider each time.
3. Drag the window narrower than the menu bar: it still stops at the
   minimum (T0146).

## Acceptance criteria

- [ ] The window opens at its saved size; repeated launches do not grow it.
- [ ] A collapsed editor still gets its minimum (T0143 unchanged).
- [ ] Regression tests added and green; they failed before the fix.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## What was done

- The cause, for both directions: `build_main_window` built the Flex
  layout but never laid it out. Flex sizes its children only on a resize,
  so until the first one the editor and the start page were 0×0. The
  first minimum-size readings then took the whole window for the chrome
  around them:
  - the editor's (`editor_min_size`): width = the window + the tab bar's
    minimum (1100 + 168 = 1268 in the shoot.sh runs; +168 per launch in
    the test);
  - the start page's (`enforce_min_window_size`), which runs first, while
    no tab is open: its height = the window + the page's own minimum
    height (300 → 399 in the test). The height growth in the shoot.sh
    runs (740 → 1136) has the same cause; the amount depends on the
    page's layout at that size.
  The close saves the current rect (`geometry_to_save`), so the next
  launch started from the grown size and grew again.
- The fix, one rule: `build_main_window` lays the window out at its rect
  (`flex.layout()` after `flex.end()`), so no reading ever sees a
  not-yet-laid-out child. No startup special case: a genuinely collapsed
  editor (T0143) is still measured as before, laid out at 0 px.
- Tests: the two checks above, with a `launch_at` helper.

### Red, then green

- Red on master (2bb8073), both checks, output above
  (`T0150.saved/red.txt`, next to the worktree).
- Green with the fix, with T0142's, T0143's and T0146's checks
  (`T0150.saved/green.txt`).

### In the real app (new-pr `compare.sh`, isolated Xvfb)

`settings.json` asks for 1100×740 in every scenario. The window as shot,
master (2bb8073) | this fix, light and dark alike:

| scenario | master | fix |
|---|---|---|
| `start-page.sh` | 1268×806 | 1100×740 |
| `editor.sh` | 1268×806 | 1100×740 |
| `tab-bar-mock.sh` | 1268×806 | 1100×740 |

1268 = 1100 + 168, the tab bar's minimum; 806 = 740 + 66, the editor's
three minimum lines at font 16 (`MIN_TEXT_LINES`): the editor's reading,
taking the whole window for chrome.

## Affected files

- `src/ui/main_window.rs` (`build_main_window`; the checks and
  `launch_at`), `tests/fltk_main_thread.rs`.
- Not changed: `src/dispatch.rs`, `src/main.rs`, `editor_min_size`,
  `apply_min_size`: the readings were right once the layout exists.

## Notes

- Origin: ferrispad-39's observation while shooting T0147 (#300), with
  ferrispad-90's analysis, 2026-11-30. To land before 0.9.11 stable.
