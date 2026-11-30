---
id: T0156
title: Ctrl+Tab switches tabs while the editor has the keyboard, instead of typing a tab
status: todo            # todo | review | done
created: 2026-11-30
severity: major
area: ui
release: 0.9.11
depends-on: []
issue: 315
---

## Goal

File → Next Tab (Ctrl+Tab) and File → Previous Tab (Ctrl+Shift+Tab) do
nothing while the editor has the keyboard, which is almost always: the
editor inserts a tab character (or spaces) instead. Found by ferrispad-3b
on 2026-11-30 in a compare.sh scenario on master f1cfe9f: after
`key ctrl+Tab` / `type x` twice and `key ctrl+Tab`, line 1 of a.txt read
"<tab>x<tab>x<tab>a" and the active tab never changed
(`ferrispad-wt/uitest-T0154/s13/before/dirty-inactive-light.png`).

Cause, in `src/main.rs` (the "use spaces" Tab handler, around line 437):
the editor's `handle()` takes every `KeyDown` whose `event_key()` is
`Key::Tab`, whatever the modifiers, inserts the indent and returns `true`.
The key is consumed, so it never becomes an `FL_SHORTCUT` and the menu's
Ctrl+Tab / Ctrl+Shift+Tab items never fire.

## In scope

- The Tab handler inserts an indent only for Tab with no Ctrl, Alt or
  Meta/Cmd held; with any of them it returns `false`, so the key reaches
  the menu shortcuts. Plain Tab and Shift+Tab behave as today.
- The decision lives in a pure helper (for example
  `tab_key_inserts_indent(state: Shortcut) -> bool`), used by the handler.
- A regression test on that helper, red first: Ctrl, Ctrl+Shift, Alt and
  Meta → no insert; none and Shift → insert. To be red, the test is written
  against the current rule (every Tab inserts), extracted unchanged first.

## Out of scope

- Shift+Tab as outdent (a feature, not this bug).
- Other key handlers.

## How to test

1. `cargo test tab_key` — the new test fails on the current rule
   (Ctrl+Tab "inserts"), passes after the fix.
2. compare.sh, master vs branch: two files open, the editor focused,
   `key ctrl+Tab`. Master: a tab is typed and the first tab stays active.
   Branch: the second tab becomes active and its text is unchanged. Then
   `key ctrl+shift+Tab`: back to the first tab.
3. Manual (`cargo run`): with two tabs, click in the text, Ctrl+Tab and
   Ctrl+Shift+Tab switch tabs; plain Tab still indents (spaces when "use
   spaces" is on).
4. `scripts/gates.sh` green.

## Acceptance criteria

- [ ] Ctrl+Tab / Ctrl+Shift+Tab switch tabs with the editor focused, and
      type nothing.
- [ ] Tab still indents as before, with and without "use spaces".
- [ ] The helper's test was red before the fix.
- [ ] `scripts/gates.sh` green.

## Affected files

- `src/main.rs` (or the module the helper moves to).

## Notes

- With tabs off, Next/Previous Tab are disabled (`TAB_ONLY_COMMANDS` in
  `src/ui/menu.rs`); Ctrl+Tab then simply does nothing, and must still not
  type a tab.
