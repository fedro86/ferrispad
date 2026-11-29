---
id: T0142
title: The tab bar, terminal, split view and start page follow the window while it is being resized
status: done            # todo | review | done
created: 2026-11-29
severity: minor
area: ui
release: 0.9.11
depends-on: []
issue: 282
---

## Goal

On macOS, while the user drags the window's edge, the tab bar, the
terminal panel, the split view and the start page keep their old layout,
clipped or misplaced. They jump into place only when the mouse is released
(the user, 2026-11-29). The text area follows, because FLTK resizes it
itself.

The cause: these components are relaid out by `Message::WindowResize`
(sent from the window's `Event::Resize` handler, `main.rs` ~411, handled
in `dispatch.rs` ~1118: `tab_bar.handle_resize()`,
`terminal_panel.handle_resize()`, the split panel's `fixed`/`recalc`), and
by `Message::StartPageRelayout`. Messages are handled only when the main
loop's `app.wait()` returns. During a live resize, Cocoa runs its own
tracking loop, and `app.wait()` does not return until the drag ends, so
the messages wait in the queue. On X11 and Windows the loop keeps running
while resizing, which hides the problem there.

## In scope

- Each of these components relays itself out **in FLTK's resize path**,
  synchronously: the widget's own `resize_callback` (or a group `resize`
  override). It no longer waits for a queued Message. That covers the tab
  bar (`TabBar::handle_resize`: its state is already an `Rc<RefCell<…>>`
  owned by the widget), the terminal panel (grid and PTY size), the split
  view's tab-mode height, and the start page's column threshold.
- `Message::WindowResize` and `Message::StartPageRelayout` are removed, or
  kept only for what truly needs `AppState`. If one stays, the ticket says
  why.
- Borrow safety: a resize callback can fire while a borrow is held
  elsewhere, for example during a relayout that resizes a child. Use
  `try_borrow_mut` and skip, never panic. Repeated resize steps during a
  drag stay cheap: no work when the width or the cell grid did not change.
- No timers and no polling: still 0% CPU when idle.

## Out of scope

- Behaviour that is already right on X11 and Windows (it must stay so).
- The text area and the tree panel, which FLTK already resizes.
- Window geometry tracking (`install_geometry_tracking`), which already
  runs in `resize_callback`.

## How to test

### Regression test (Linux, private Xvfb via the gates)

```bash
nix develop -c cargo test live_resize
```

- A UI test builds the main window with tabs and several tab labels, a
  visible terminal panel and a tab-mode split. It calls `wind.resize(…)`
  to a narrower width **without draining the message channel or running
  `app.wait()`**, which is what a Cocoa live resize looks like. Then it
  asserts the tab bar's relayout (`widget_w` and the tabs' positions), the
  terminal's grid columns, and the split view's height.
- Before the fix: it fails, because the layout is still the old one until
  `Message::WindowResize` is handled. Record the red run here.

### Manual check

1. Linux: `cargo run`, open several tabs and the terminal, drag the window
   narrower and wider. Expected: the same as today (no regression).
2. macOS (pending the user): the same drag. Expected: the tab bar,
   terminal and start page follow the edge during the drag. Before: they
   jump only on release.

## Acceptance criteria

- [ ] Every component in scope is relaid out inside the resize itself.
- [ ] Regression test added and green; it failed before the fix.
- [ ] No borrow panic during repeated resizes; 0% idle CPU unchanged.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `src/ui/tab_bar.rs`, `src/ui/terminal_panel.rs`, `src/ui/start_page.rs`,
  `src/ui/main_window.rs` (the split parent).
- `src/main.rs` (the `Event::Resize` handler), `src/dispatch.rs`,
  `src/app/domain/messages.rs`.

## Notes

- Origin: the user, on their Mac, 2026-11-29, while checking T0137.
- Xvfb cannot reproduce Cocoa's tracking loop. The test reproduces its
  effect instead: a resize with no main-loop iteration.

## What was done

Every component in scope now relays itself out in a `resize_callback`,
which FLTK calls from inside `resize()`. There is no Message and no timer
involved. `Message::WindowResize` and `Message::StartPageRelayout` are gone;
nothing needed `AppState` for them.

- **Tab bar** (`src/ui/tab_bar.rs`): the widget's `resize_callback` calls
  `follow_width(&state, widget, new_w)`, the former `handle_resize` body:
  relayout, scroll clamp, redraw.
  - It returns at once when the width is unchanged.
  - It uses `try_borrow_mut` and skips while the state is borrowed: a
    resize can come from inside another relayout, and the next resize or
    `rebuild` catches up.
  - `handle_resize` remains as a thin wrapper.
- **Terminal** (`src/ui/terminal_panel.rs`):
  - its state is now `Rc<RefCell<Option<Box<TerminalState>>>>`, shared with
    the canvas's `resize_callback`;
  - the free functions `fit_grid` (grid and PTY size, `try_borrow_mut`,
    nothing to do unless the cell grid changes) and `write_snapshot` (the
    draw snapshot) serve both the callback and `handle_resize`;
  - `process_output` now drops its borrow before it updates the snapshot.
- **Split view** (`src/ui/split_panel.rs`, `src/ui/main_window.rs`):
  - `is_tab_mode` is an `Rc<Cell<bool>>`;
  - `SplitPanel::follow_parent(&mut parent)`, installed by
    `build_main_window` on the column `split_parent!` names, keeps a visible
    tab-mode panel at the parent's height minus the tab bar;
  - `Flex::recalc` resizes the parent to its own size and so calls the
    callback again: a re-entrancy flag stops that inner call. Docked, the
    panel keeps its dragged height.
- **Start page** (`src/ui/start_page.rs`):
  - its state is now a shared `PageState`, which also keeps the last
    `show`'s inputs (sender, theme background, session, recent files) and
    `page_columns`'s parameters;
  - `show` became a wrapper around a free `build(flex, &mut state, …)`;
  - the page column's own `resize_callback`, installed once in `new` on
    the persistent outer `Flex`, rebuilds the page when the new size
    crosses the column threshold. Its `recalc` re-enters while the state is
    borrowed, and `try_borrow_mut` returns at once;
  - the inner scroll's callback no longer sends anything: it only makes
    the content follow the width, as before;
  - the minimum window size does not depend on the column count, so the
    rebuild does not touch it.
- **Messages:** `Event::Resize` no longer sends anything. `handle_window`
  became `handle_malloc_trim`.

### Red checks (before the fix)

`cargo test --test fltk_main_thread live_resize` on master's code (with
read-only accessors added: `TabBar::layout_width`,
`TerminalPanel::grid_size`, `StartPage::columns`;
`T0142.saved/red.txt`):

```
tab bar laid out for 640 px (before: Some(640)), the widget is 350 px
terminal grid still Some((67, 20)) after the window lost 200 px of height
tab-mode split is 275 px tall, its parent leaves 517
test live_resize_relayouts_without_the_main_loop ... FAILED
assertion `left == right` failed: the page is still in two columns at 560 px wide
test live_resize_start_page_switches_columns ... FAILED
```

- `live_resize_relayouts_without_the_main_loop` builds the real main window
  (`build_main_window`). It shows a terminal (`/bin/cat`) and a tab-mode
  split the way `dispatch` does, then calls `wind.resize(…)` and never
  drains the channel or runs the loop.
- `live_resize_start_page_switches_columns` resizes a window holding a
  start page across its column threshold. The red run above lacked
  `wind.resizable(&flex)`, so it was re-checked on the fixed code by a
  mutation that removes only the rebuild call: it fails with the same
  message (`red-start-page-mutation.txt`).

### After the fix

- Both checks pass.
- `start_page_layout.rs` now lays the page out with no Message loop, and
  asserts that a resize queues no Message.
- Gates green: lib 745 passed, 1 ignored (`T0142.saved/gates.txt`).
- No regression on Linux: `docs/pr/scenarios/live-resize.sh` (five tabs,
  then the window narrower and shorter, then wider) was run through
  `compare.sh` against master. All six shots, light and dark, are
  pixel-identical (ImageMagick `compare -metric AE`: 0).
- Pending user on macOS: the drag recipe below.

## macOS recipe (pending the user)

Build this branch on the Mac (`nix develop -c cargo run`, or the local
`.app`). Use a throwaway config, if the binary is started from a terminal:
`XDG_CONFIG_HOME=$(mktemp -d)`.

1. Open four or five files as tabs. Drag the window's right edge slowly
   narrower, then wider, without releasing.
   Expected: the tab bar re-lays its tabs during the drag. Before: it kept
   the old layout until release.
2. Open a terminal panel (through a plugin that opens one), then drag the
   bottom edge up and down.
   Expected: the terminal's text area and prompt follow during the drag.
3. With no tab open (the start page), drag the window from wide to narrow
   across the point where the two columns become one.
   Expected: the page switches to one column during the drag, not on
   release.

## Review

ferrispad-90 approved 0236ceb: every new callback uses try_borrow(_mut),
the start page rebuilds after FLTK has laid out its children, nothing
references the removed messages, and the red runs and Linux montages
(pixel-identical) were reproduced.

## User verification

The user dragged the window's edge on their Mac: the tab bar, terminal and
start page follow during the drag. "ok 283" (2026-11-29).

The same check showed that below some width the tab bar's right arrow
covers a tab and its buttons overlap. That predates this ticket (the
editor has no minimum window size since T0108) and is T0143.
