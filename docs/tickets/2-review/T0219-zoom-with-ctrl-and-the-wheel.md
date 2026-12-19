---
id: T0219
title: Zoom the text with Ctrl and the mouse wheel, and show the zoom level in the status bar
status: review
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
