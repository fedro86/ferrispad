---
id: T0150
title: The window opens at its saved size, and does not grow wider at every launch
status: done            # todo | review | done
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
# or only them, with the minimum-size checks they sit next to:
nix develop -c cargo test --test fltk_main_thread -- startup_ diff_tab min_window live_resize start_page_minimum
```

The two startup checks (`main_window::main_thread_checks`) run one launch
the way `main` does (`launch_at`): build the window at the saved rect,
show it, then what `sync_start_page` does before any tab, then what
`sync_min_window_size` does once a tab shows the editor.

- `startup_keeps_the_saved_size`: saved 600×460 (under the gates' 640×480
  Xvfb, above every minimum) opens at 600×460. Width and height are
  checked apart. **Red on master** (ef7d17c):
  `width: saved 600 px on a 640 px screen, opened at 640 px` and
  `height: saved 460 px on a 480 px screen, opened at 480 px` (both
  stopped only by the screen).
- `startup_does_not_creep_launch_after_launch`: from a saved 300×300 (below
  the minimums), three launches in a row, each from the last one's size,
  give the same size. **Red on master** (ef7d17c, 13 pt tabs):
  `saved 300x300, then each launch from the last one's size: 497x404,
  640x480, 640x480`: +197 px per launch, the tab bar's minimum, until the
  screen stops it. (On 2bb8073, before T0147's 13 pt default, the step was
  168: `468x399, 636x480, 640x480`.)
- `diff_tab_keeps_the_window_height`: a diff tab (a split view in tab
  mode) over the editor, then five loop turns of minimum + apply, as the
  main loop runs them: the height stays 400 px. **Red before the second
  fix** (ddfc69a's parent, 77dc6d3):
  `a diff tab over the editor, 400 px high on a 480 px screen: after each
  loop turn [466, 480, 480, 480, 480]`: +66 px per turn, three text lines.
- `parked_diff_tab_leaves_the_editor_minimum`: a diff tab parked behind
  a normal tab, as `TabSwitch` parks it (container hidden directly,
  fixed at 0), leaves the editor's own minimum. **Red before the review
  fix** (ferrispad-90's probe, on 43ae477): `a parked diff tab: minimum
  (197, 66), the editor's alone is (197, 154)`: no room for the menu, the
  tab bar and the status bar.
- T0143's `min_window_editor_size_fits_the_bars` (a really collapsed
  editor still gets its minimum), T0146's `min_window_fits_the_menu_bar`,
  T0147's `start_page_minimum_fits_the_work_area` and T0142's live-resize
  checks stay green: all 33 main-thread checks pass.

### Manual check

1. With a throwaway config (`XDG_CONFIG_HOME` in a temp folder), start
   FerrisPad, resize the window to about 1000×700 and close it.
2. Start it again: same size. Close and start a third time: still the
   same. Before the fix it grows wider each time.
3. With a plugin that opens a diff tab in tab mode (the fixture
   `docs/pr/scenarios/plugins/diff-demo` on `diff-me.txt`), click the diff
   tab several times: the window keeps its height and the status bar
   stays on screen.
4. Drag the window narrower than the menu bar: it still stops at the
   minimum (T0146).

## Acceptance criteria

- [ ] The window opens at its saved size; repeated launches do not grow it.
- [ ] An open diff tab does not grow the window.
- [ ] A collapsed editor still gets its minimum (T0143 unchanged).
- [ ] Regression tests added and green; they failed before the fix.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## What was done

Two causes of the same class, found in two steps (the second by
ferrispad-90's review of #303): a minimum read against an editor at 0 px
that was not a collapsed editor. `editor_min_size` takes "the window
minus the editor" for the chrome around it, so a 0 px editor made the
whole window chrome, and the minimum became the window plus the tab
bar's minimum (width) or plus three text lines (height).
`apply_min_size` grew the window to it, and the close saved the grown
rect (`geometry_to_save`), so it grew again next time.

1. **At startup:** `build_main_window` built the Flex layout but never
   laid it out. Flex sizes its children only on a resize, so until the
   first one the editor and the start page were 0×0. 1100×740 saved
   opened at 1297×806 on master (1100 + 197, the tab bar's minimum at
   13 pt; 740 + 66, three lines at font 16).
2. **With a diff tab open:** in tab mode `handle_split_view` fixes the
   split view at the column's height minus the tab bar, and the editor
   stays visible at 0 px under it (only the start page hides the
   editor). Every loop turn with a Message read the minimum again; the
   split's resize callback (`follow_parent`) gave the split the new
   height, the editor was back at 0 px, and the next turn grew the window
   another 66 px. That is the 1136 seen in #300's shots: 740 + 6 × 66.
   ferrispad-90's probe (eight clicks on the diff tab) grew it to the
   screen's height and pushed the status bar off it.

**One rule for both:** the minimum is measured against what fills the
editor's slot.
- `build_main_window` lays the window out at its rect (`flex.layout()`
  after `flex.end()`), so the slot has its real size from the start.
- `editor_min_size` takes the slot's size instead of the editor widget,
  and `editor_slot(editor, split_panel)` gives it: the editor, plus a
  tab-mode split view shown over it. The width is the editor's (the split
  spans the same column), so T0143's tab-bar minimum, and its overlap
  check with a diff tab, still apply. A docked split stays chrome, like
  the terminal and the tree. A genuinely collapsed editor is still a
  0 px slot and still gets its minimum.
- "Shown over it" is the split container's own visibility
  (`split.widget().visible()`), not `SplitPanel::is_visible`: `TabSwitch`
  parks a diff tab by hiding the container directly, which leaves that
  flag true, and a hidden Flex child keeps its last height. Counting it
  made the minimum height 66 px instead of 154 with a parked diff tab
  (ferrispad-90's second review of #303).
- Chosen over "treat a shown tab-mode split like a hidden editor" (the
  other option given): hiding the editor would skip the minimum
  altogether while a diff tab shows, and lose the width floor; measuring
  the slot keeps one reading for every case.
- The checks no longer resize the window by hand before their first
  reading: it comes out of its build laid out.

### Red, then green

- Red: `T0150.saved/red.txt` (startup, on 2bb8073), `red-merged.txt`
  (startup, on ef7d17c) and `red-diff-tab.txt` (the diff tab, on 77dc6d3),
  next to the worktree; outputs above.
- Red, parked diff tab: `T0150.saved/red-parked.txt`.
- Green: `T0150.saved/green-3.txt`, all 33 main-thread checks.

### In the real app (new-pr `compare.sh`, isolated Xvfb)

`settings.json` asks for 1100×740 in every scenario. The window as shot,
master (ef7d17c) | this fix (ddfc69a), light and dark alike:

| scenario | master | fix |
|---|---|---|
| `start-page.sh` | 1297×806 | 1100×740 |
| `tab-bar-mock.sh` | 1297×806 | 1100×740 |
| `tab-bar-sizes.sh` (a session with a diff tab) | 1297×1136 | 1100×740 |
| `diff-tab-height.sh`, diff tab open | 1297×1136 | 1100×740 |
| `diff-tab-height.sh`, after 8 clicks on it | 1297×1168, status bar off screen | 1100×740 |

`diff-tab-height.sh` is ferrispad-90's probe, committed as a scenario.

## Affected files

- `src/ui/main_window.rs` (`build_main_window`, `editor_min_size`,
  `editor_slot`; the checks and `launch_at`), `src/dispatch.rs`
  (`sync_min_window_size` passes the slot), `tests/fltk_main_thread.rs`,
  `docs/pr/scenarios/diff-tab-height.sh`.
- Not changed: `apply_min_size`, the start page's minimum,
  `handle_split_view`, `src/main.rs`.

## Notes

- Origin: ferrispad-39's observation while shooting T0147 (#300), with
  ferrispad-90's analysis, 2026-11-30. To land before 0.9.11 stable.
- The diff-tab cause: ferrispad-90's review of #303; the orchestrator,
  ferrispad-03, chose to fix it in this ticket (option a), as one rule
  with the startup cause.

## Review

ferrispad-90:
- found the second cause, the tab-mode diff tab over a 0 px editor
  (changes requested at 38f2089);
- found the parked-diff regression with a main-thread probe (changes
  requested at 43ae477);
- approved at 5753123, after confirming with the same probe that a
  parked diff tab leaves the editor's minimum, and that an active one
  still counts the split.

## User verification

The user verified on 2026-11-30 ("ok 303"):
- repeated launches keep the window's size;
- clicking the diff tab several times leaves the height alone, and the
  status bar stays on screen;
- with the diff tab parked, the window can't be squeezed into
  overlapping bars;
- the menus stay readable at the minimum width.
