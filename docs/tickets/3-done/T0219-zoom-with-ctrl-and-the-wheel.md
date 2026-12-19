---
id: T0219
title: Zoom the text with Ctrl and the mouse wheel, and show the zoom level in the status bar
status: done
created: 2026-12-19
severity: ~
area: ui
release: 1.0.0
depends-on: []
issue: 447
---

## Goal

GitHub issue #446 (an external user, moving from Windows Notepad): Ctrl and
the mouse wheel should zoom the text, as in Notepad and most apps, and the
status bar should show the zoom level. Today the only way is Format → Font
Size, which changes the saved setting.

## In scope

- A view zoom on top of the saved font size: Ctrl + wheel up/down zooms the
  editor in and out (Notepad's steps: 10 % between 10 % and 500 %, or the
  nearest step set that maps to whole font sizes; record the choice).
  Keyboard too: Ctrl+= / Ctrl++ in, Ctrl+- out, Ctrl+0 back to 100 %, if
  the shortcut registry has them free (check `shortcut_registry.rs`; on a
  clash, `ask`). On macOS the same literal Control keys as FerrisPad's
  other shortcuts.
- A View → Zoom submenu with the same three actions, through a new
  `Message` (one-line `sender.send`, handled in `dispatch.rs` → `handle_view`).
- Every editor pane follows the zoom (split view too); line numbers follow
  the text. The tab bar, the menus and the status bar do not.
- The status bar shows the zoom level ("100%") on the right side, next to
  Ln/Col, and keeps its narrow-window rules (T0143: `STATUS_BAR_MIN_WIDTH`).
- The zoom is not saved in the settings; the saved font size is unchanged.
  Whether it survives a restart through the session is the user's call:
  default not, note it.

## Out of scope

- The line ending and the encoding in the status bar (T0220, T0221).
- Zooming the terminal panel, the tree or the diagnostic panel.
- Pinch-to-zoom on a trackpad (Ctrl + two-finger scroll works as the wheel).

## How to test

1. Unit tests for the zoom steps (in, out, the limits, reset) and for the
   status bar's text at each width, through
   `scripts/linux-container.sh -- nix develop -c cargo test zoom`.
2. A UI test through `scripts/gates.sh` that sends Ctrl + MouseWheel to the
   editor and checks the editor's text size and the status bar's label.
3. Screenshots with new-pr's shoot.sh: 100 %, zoomed in, zoomed out, light
   and dark, wide and narrow window; the Windows VM (winvm) at 100 % and
   zoomed, maximized and narrow.
4. `scripts/gates.sh` green.

## Acceptance criteria

- [ ] Ctrl + wheel and the keyboard shortcuts zoom every editor pane, with
      limits, and Ctrl+0 resets.
- [ ] The status bar shows the level and still fits a narrow window.
- [ ] The saved font size is unchanged by zooming.
- [ ] Gates green; shots on Linux and Windows.

## Affected files

- `src/app/domain/messages.rs`, `src/main.rs`, `src/dispatch.rs`
- `src/ui/menu.rs`, `src/ui/status_bar.rs`, the editor's event handler
- `src/app/state.rs` (zoom applied on top of `font_size_clamped()`)

## Notes

- Tracking: open this ticket's own issue, and say "Part of #446" in it and
  in the PR body. Do not close, comment on or label #446: the user answers
  there when all the parts have landed.

## What was done (2026-12-19)

- **The zoom** (`src/app/domain/zoom.rs`): a percent on top of the saved
  font size, held by `ViewController::zoom_percent`, never saved.
  **Step set chosen:** Notepad's, 10 % apart between 10 % and 500 %, with
  one rule for whole font sizes: a step is taken only when the size it
  draws (`round(base × percent / 100)`) is a whole size in 6..=96 and
  differs from the current one. A step that draws the same size is
  skipped (at size 8, 120 % → 140 %), a step past 6..=96 is the limit. At
  the default 16: 40 % (6) to 500 % (80), every step 10 %. A base changed
  while zoomed (Format → Font Size, Settings) keeps the percent; the size
  is clamped to 6..=96 and zooming out comes back.
- **The inputs:**
  - `Message::Zoom(ZoomStep::{In, Out, Reset})`, routed in `main.rs` to
    `dispatch::handle_view` → `AppState::zoom`;
  - **View → Zoom → Zoom In / Zoom Out / Reset Zoom**, with the
    built-in shortcuts `Ctrl+Equal`, `Ctrl+Minus`, `Ctrl+0` (the names
    the Key Shortcuts dialog writes; FLTK shows them as Ctrl+=, Ctrl+-,
    Ctrl+0). They were free in `BUILTIN_SHORTCUTS` and
    `RESERVED_SHORTCUTS` (no clash, so no `ask`); they are added to the
    reserved list, so a plugin cannot take them, and rebindable in the
    dialog. `parse_shortcut` learned `Equal` and `Minus`;
  - **Ctrl + the wheel** over the editor (`editor_container::
    install_editor_handler`, the editor's one handler, moved out of
    `main.rs` so the UI test installs the same) and over the split
    view's panes (`split_panel::sync_scroll`): up zooms in, down out.
    The rule is `zoom_input::wheel_zoom_step`: Ctrl held, not Alt or
    Meta (Cmd); Shift does not matter;
  - **aliases** in the main window's handler, for a key no widget took
    (`zoom_input::key_zoom_alias`): Ctrl and "+" (Shift+= on a US
    keyboard, its own key on Italian or German ones) and the keypad's
    +, - and 0. The main keys =, - and 0 are left to the menu, so a
    rebound shortcut never fires twice. They are fixed, not in the
    shortcut dialog.
  - macOS: the literal Control key, as FerrisPad's other shortcuts
    (FLTK reports Command as Meta, which never zooms).
- **What follows the zoom:** the editor's text and its style table
  (`AppState::apply_editor_text_size`, also used by `set_font_size` and
  `apply_settings`), the line numbers (`linenumber_size`: FLTK's default
  at 100 %, zoomed with the text; the gutter is resized), and the split
  view's panes (`propagate_font_to_panels`, and `WidgetController` when a
  split view opens). The terminal and the diagnostics panel take the
  saved size, as before; the tab bar, the menus and the status bar do not
  change.
- **The status bar** (`status_bar.rs`): the right side is "Ln X, Col Y",
  then the `StatusInfo` segments, each after four spaces: today only the
  zoom ("100%"). T0220/T0221 add a field to `StatusInfo` and a line to
  `StatusInfo::segments`. When the bar is too narrow for every segment,
  the last ones are left out first; Ln/Col always stays.
  `STATUS_BAR_MIN_WIDTH` now covers "Ln 99999, Col 999    500%" plus the
  margin: 32 columns, 224 px (was 24, 168 px). The window's minimum is
  the menu bar's width anyway (T0146), so nothing visible moves.
- **Not saved, not in the session** (the ticket's default, the user's
  call): a restart opens at 100 %. The saved font size and
  `settings.json` are never touched by zooming (checked by the UI test,
  byte for byte).

### Tests

- Unit tests, `scripts/linux-container.sh -- nix develop -c cargo test --lib zoom`:
  19 passed (14 before the wheel bursts). `zoom.rs`: the steps at 16, the limits (40 % / 500 %), every
  step from every base 6..=96 changes the size and stays in range, the
  skipped steps at 8, the largest and smallest bases, a base grown while
  zoomed, reset, the label. `zoom_input.rs`: Ctrl + wheel and the key
  aliases (and what is not one). `status_bar.rs`: the zoom shows after
  Ln/Col at every width from the minimum bar to 160 columns with a long
  CJK path, and is left out before the position when too narrow.
- UI test `tests/zoom_wheel.rs` (`ctrl_wheel_and_keys_zoom_the_editor`),
  through `scripts/gates.sh` (or the one-UI-test recipe in `AGENTS.md`
  with `--test zoom_wheel`). It builds the real window, menu and
  `AppState`, installs the editor's real handler, and sends real X
  events (`XSendEvent`) to the window: wheel buttons 4/5 with
  ControlMask, then KeyPress Ctrl+= and Ctrl+0. It checks the Messages
  FLTK emits, the editor's text size (16 → 18 → 14 → 16 → 80 → 16), the
  line numbers' size, the status bar's label ("110%", "90%"), that the
  wheel without Ctrl does not zoom, and that `settings.json` is
  unchanged. Mutation check: with `wheel_zoom_step` returning `None`
  it fails, `Ctrl + wheel up: left: [] right: [In]`.
- `scripts/gates.sh`: green (2 min 58 s, warm).

### Screenshots

- Linux (`new-pr` compare.sh, scenario `docs/pr/scenarios/zoom.sh`,
  light and dark, fonts 16 and 18): 100 %, 130 % and 70 % by Ctrl +
  wheel (xdotool holds Control around wheel buttons), 120 % by Ctrl+=
  twice, the View → Zoom submenu, a 420 px window at 120 % and 100 %.
  `min-window.sh` at 200 px (below the enforced minimum, no window
  manager in Xvfb): Ln/Col and "100%" stay, the path is left out.
- Windows (winvm, darwin-arm64 profile, `WINVM_MEM=4G`, about 2 min a
  run): the native ARM64 build of the branch's build-only `release.yml`
  run 50539913350 (head 7d09115, not signed or published), artifact
  `windows-bin-arm64`, `FerrisPad-v0.9.11-dev.7d09115-windows-arm64.exe`,
  sha256 `a2dec59c93d7f9d92fde6c0c4a4d430adbf3c14564c642ac350ebd0487685f8a`.
  Scenario `docs/pr/scenarios/windows/zoom.sh`, light and dark: Ctrl +
  wheel really sent as QMP input (Control down, usb-tablet wheel
  notches, Control up), the pointer parked off the shots. A 640x520
  window at 100 % and 130 % (three notches up); maximized (super+Up) at
  130 %, 70 % (six notches down) and 100 % (Ctrl+0). Every shot: the
  text, the line numbers and the status bar's level as on Linux;
  `settings.json` still says `"font_size": 16` at the end. The VM was
  stopped after each run (`winvm: down`, `pgrep -fl 'qemu|swtpm'` empty).

```bash
THEME=dark WINVM_MEM=4G .agents/skills/winvm/winvm.sh scenario \
  docs/pr/scenarios/windows/zoom.sh <outdir> --app <FerrisPad-…-windows-arm64.exe>
```

### Manual check (a person at the keyboard)

1. `cargo build && HOME=$(mktemp -d) target/debug/FerrisPad` (macOS) or
   `XDG_CONFIG_HOME=$(mktemp -d) nix develop -c cargo run` (Linux); type a
   few lines.
2. Hold Control and turn the wheel up over the text: the text and the
   line numbers grow one step a notch, the status bar's right end says
   110%, 120%, …; down: they shrink. The tab bar, the menus and the
   status bar keep their size.
3. Control+= and Control+- step the same way; Control+0 gives 100%.
   View → Zoom has the three items with these shortcuts.
4. Format → Font Size → 20 while zoomed: the text follows (20 at the
   zoom); Control+0 gives 20 at 100 %.
5. Quit and start again: 100 %, and the font size is the one chosen in
   Format → Font Size.

## Review fixes (2026-12-19, review of head 08ce551)

1. **Non-Linux builds** (blocking): `tests/zoom_wheel.rs` compiled its
   imports on macOS and Windows where the Linux-only test body was gone:
   13 clippy errors (unused imports, `needless_return`) failed CI's
   `build (windows x64)` and the macOS gates. The whole file is now
   `#![cfg(target_os = "linux")]`. Checked with a native macOS
   `cargo clippy --all-targets --all-features -- -D warnings` on the host
   (a build, no window), and by CI.
2. **Split view line numbers** (blocking): the panes zoomed their text but
   kept 14 px line numbers and their gutter. Each `Pane` now keeps its
   line numbers' 100 % size and draws them at the zoom
   (`Pane::set_zoom`), and resizes its gutter (`Pane::size_gutter`).
   `SplitPanel::set_zoom(font, size, percent)` does both panes and
   redraws; it runs when a split view opens (`WidgetController::
   show_split_view`, before the gutters are sized) and on every zoom
   change with one open (`AppState::zoom` now takes the split panel, so
   the test runs the app's own path). UI test: a 200-line split opened at
   500 % has line numbers at 70 px (14 at 500 %), then zoomed out to 40 %
   they are 6 px, no taller than the lines, with a narrower gutter.
   Red: with `Pane::set_zoom` not setting the size, the test fails
   `[(14, 40), (14, 40)] left: 14 right: 70`.
3. **The window minimum** (the reviewer's decision): measured at the saved
   font size, not the zoom (`AppState::min_window_text_size`, used by
   `sync_min_window_size`). A temporary zoom never resizes the window, so
   Ctrl+0 needs nothing to shrink back.
4. **Only what zooms is touched**: `AppState::zoom` returns whether the
   zoom changed, and updates the editor and the split view only then.
   `Message::Zoom` no longer calls `propagate_font_to_panels`, so the
   terminal and the diagnostics are never redrawn by a zoom, and nothing
   at a limit. UI test: one more Zoom In at 500 % returns false.
5. **Known limit, macOS** (no change): FLTK's Cocoa backend learns that
   Control is held from `flagsChanged:` events, which a window gets only
   while it is the key window. Control + the wheel over a FerrisPad
   window that is not focused may therefore scroll instead of zooming
   until it is clicked. For the user's macOS check: try it on the focused
   window, and on an unfocused one.
6. Nit: `tab_key_inserts_indent`'s doc names `install_editor_handler`, no
   longer `main.rs`.
7. **Shots of the split view** (compare.sh, scenario
   `docs/pr/scenarios/zoom-split.sh`, fixture plugin
   `docs/pr/scenarios/plugins/split-lines-demo`, light and dark): Ctrl +
   the wheel over a pane (the pane's own handler, `sync_scroll`), five
   notches up to 150 %, eleven down to 40 %: both panes' text and line
   numbers follow, in step.
   - Found on the way, **not fixed here** (outside the ticket, older than
     it): a plugin's split pane without `line_numbers` gets none, though
     `SplitPane::from_lua_table` means `true` as the default.
     `table.get("line_numbers").unwrap_or(true)` never falls back: mlua
     converts a missing key (nil) to `false`, so it succeeds. The
     existing `diff-demo` fixture shows no line numbers for this reason;
     the new fixture sets `line_numbers = true`. Worth a ticket of its own.

## The wheel on macOS: bursts, not events (2026-12-19, the user's test of a252d1a)

The user tested a release build of a252d1a on the Mac. Everything else
was fine, but one notch of a Logitech MX Master 3S (MagSpeed wheel, macOS
scroll acceleration, Logi Options+ smooth scrolling) zoomed 40 % → 250 %,
and the next 250 % → 460 %. Cause: FLTK's Cocoa handler
(`cocoaMouseWheelHandler`, fltk-sys 1.5.24) rounds each `NSEvent` delta
**and adds one**, so each of the dozens of small pixel-precise events of
one smoothed notch, its momentum tail included, is an `FL_MOUSEWHEEL` of
at least 1, and the zoom took one step per event. The same goes for a
trackpad or Magic Mouse swipe.

What a notch gives as `Fl::event_dy`: X11, ±1 (one button press per
notch); Windows, ±1 (FLTK adds `WM_MOUSEWHEEL` deltas up to whole notches
of 120); Cocoa, `round(deltaY) + 1`, so a classic notch (`deltaY` 1.0) is
2, and a smoothed or precise device sends a stream of 1s, 2s, 3s….

**The rule** (`zoom_input::WheelBurst::feed`, pure, no timer: its state
changes only on a wheel event, timed by `Instant` at the event):

- Ctrl + wheel events of one direction less than a **gap** apart are one
  burst. The burst's first event is one step, at once. After it, one more
  step each time **threshold** units (`|dy|`) have added up, at most one
  step an event and no backlog.
- The other direction starts a new burst (a step at once). Ctrl let go
  ends it, and that event scrolls. A sideways event with Ctrl keeps the
  burst going and neither zooms nor scrolls.
- One burst state for the whole UI thread, so the editor and the split
  view's panes share it.

**The constants** (named, `src/ui/zoom_input.rs`, to tune with the user's
hardware; neither the coordinator nor the executor can test it):

| System | gap | threshold | constant |
|--------|-----|-----------|----------|
| macOS | 80 ms | 200 units | `COCOA_BURST_GAP_MS`, `COCOA_STEP_UNITS` (`COCOA_TUNING`) |
| X11, Windows | 50 ms | 1 unit | `NOTCH_TUNING`: every notch a step, as before |

With the macOS values, in the unit tests: a modelled MagSpeed notch (25
events 12 ms apart, dy 8 decaying to 1, 67 units) is **1 step**; two
notches a second apart, 2 steps; a fast spin of 12 such notches 60 ms
apart, overlapping, **4 steps** (was one an event, about 300); a trackpad
swipe of 30 events 16 ms apart, 1 step (was 30), and with a 60-event
momentum tail still 1; a long swipe of 100 events of dy 3, 2 steps;
classic notches 120 ms apart (dy 2), one each. To tune: if one notch
still gives 2 steps, raise `COCOA_STEP_UNITS`; if a fast spin gives too
few, lower it; if one notch gives 2 steps with a pause inside it, raise
`COCOA_BURST_GAP_MS`.

Tests (`cargo test --lib zoom_wheel`, 6): `zoom_wheel_needs_ctrl`,
`zoom_wheel_burst_of_small_events_is_one_step`,
`zoom_wheel_smooth_mouse_notch_is_one_step`,
`zoom_wheel_notches_are_one_step_each` (X11/Windows notches 10 ms apart
still one each), `zoom_wheel_direction_change_resets`,
`zoom_wheel_ctrl_release_resets`. The X11 UI test is unchanged and green.
Native macOS `cargo clippy --all-targets --all-features -- -D warnings`
clean (it compiles the `COCOA_TUNING` branch).
