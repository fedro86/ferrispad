---
id: T0156
title: Ctrl+Tab switches tabs while the editor has the keyboard, instead of typing a tab
status: done            # todo | review | done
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

- [x] Ctrl+Tab / Ctrl+Shift+Tab switch tabs with the editor focused, and
      type nothing.
- [x] Tab still indents as before, with and without "use spaces" (the
      handler's indent code is unchanged; plain Tab shown in compare.sh).
- [x] The helper's test was red before the fix.
- [x] `scripts/gates.sh` green.

## What was done (2026-12-01)

- `src/ui/editor_container.rs`: `tab_key_inserts_indent(state: Shortcut)
  -> bool`, true unless Ctrl, Alt or Meta is held. The Tab handler in
  `src/main.rs` takes the key only when it says so; otherwise it returns
  `false` and FLTK goes on with the key, to the menu's shortcuts. The
  indent code (tab, or spaces with "use spaces") is unchanged.
- **Red** (`T0156.saved/red-tab_key.log`): the current rule was first
  extracted unchanged (`true` for every state) and the test
  `tab_key_indents_only_without_ctrl_alt_or_meta` run against it:
  ```
  Tab with Shortcut(Ctrl): want false, Shortcut(Shift | Ctrl): want false,
  Shortcut(Alt): want false, Shortcut(Shift | Alt): want false,
  Shortcut(Meta): want false, Shortcut(Shift | Meta): want false
  test result: FAILED. 0 passed; 1 failed
  ```
  Green after the fix (`green-tab_key.log`).
- **Seen in the app**, compare.sh, master f87e4c1 vs the branch, light
  and dark:
  - `ctrl-tab.sh` (tabs on, hello.rs and notes.txt, the editor focused at
    the start of notes.txt). Master: Ctrl+Tab types a tab, notes.txt turns
    modified and stays active; Ctrl+Shift+Tab types another. Branch:
    Ctrl+Tab activates hello.rs, Ctrl+Shift+Tab goes back to notes.txt,
    and neither file is modified.
  - `ctrl-tab-tabs-off.sh` (tabs off): Ctrl+Tab, Ctrl+Shift+Tab, then
    `x`, Tab, `y` at the start of hello.rs. Master: two tabs before the
    `x` (Ln 1, Col 6). Branch: `x<tab>y` (Ln 1, Col 4).
- **Tabs off, the check asked by ferrispad-03:** with Next/Previous Tab
  disabled, the Ctrl+Tab our handler lets through types nothing in
  FLTK's `Fl_Text_Editor`: `handle_key()` finds no binding for Tab with
  Ctrl, and runs its default (typing) key function only with no modifier
  (`if (default_key_function_ && !state)`, `Fl_Text_Editor.cxx` in
  fltk-sys 1.5.24). The focus stays in the editor: the `x` typed next
  lands at column 1 (`ctrl-tab-tabs-off.sh`).
- Gates green through the pre-commit hook.

## Affected files

- `src/main.rs`, `src/ui/editor_container.rs`.
- `docs/pr/scenarios/ctrl-tab.sh`, `docs/pr/scenarios/ctrl-tab-tabs-off.sh`.

## Notes

- With tabs off, Next/Previous Tab are disabled (`TAB_ONLY_COMMANDS` in
  `src/ui/menu.rs`); Ctrl+Tab then simply does nothing, and must still not
  type a tab.

## Review

ferrispad-90 approved 6933dae: FLTK's source confirms that with Ctrl, Alt or
Meta held the editor and `Fl_Group` pass Tab on, so the menu shortcut gets
it; the test passes and a no-Meta mutant fails it; the montages (tabs on and
off) match the page. Its nit (the scenario's header comment) is 3edc187.

## User verification

The user verified it on 2026-12-01 ("ok 316").
