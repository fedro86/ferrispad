---
id: T0154
title: A tab's unsaved-changes dot takes the close mark's place
status: todo            # todo | review | done
created: 2026-11-30
severity: ~
area: ui
release: 0.9.11
depends-on: [T0153]
issue: 312
---

## Goal

Today a tab with unsaved changes shows a dot before its name
(`tab_label` in `src/ui/tab_bar.rs` draws "● name"), and the close `×` stays
at the right. The user wants the dot to replace the `×` instead (the user,
2026-11-30: "il pallino di dirty, invece di metterlo alla sinistra della
scheda, lo mettiamo che sostituisce la x di chiusura?").

The behaviour, as in most editors with tabs:

- a clean tab: name, then `×` (unchanged);
- a dirty tab: name, then `●` in the `×`'s slot;
- with the pointer over a dirty tab's dot, the slot shows the `×` with its
  hover square, and a click closes the tab as today (the unsaved-changes
  prompt included).

A side effect the user gets for free: the label no longer grows by "● "
when a document becomes dirty, so the tab's width stays the same while
typing and its neighbours don't shift.

## In scope

- `tab_label` returns the name only; the dirty state is drawn in the close
  slot. The slot keeps the `×`'s width, so a tab is the same width clean or
  dirty.
- The dot: a filled circle drawn as one primitive (not a font glyph), centred
  in the slot, sized and coloured from the theme like the `×` today
  (theme-relative, light and dark, active and inactive tabs).
- Hover over the slot of a dirty tab: the `×` and its hover square, as for a
  clean tab. Click: the same close path as today.
- Pure tests: a dirty tab's width equals its clean width; the slot's content
  (dot, `×`, `×` with hover) for each state, from a pure helper rather than
  from pixels.

## Out of scope

- Any other change to the tab's look: sizes, padding, colours, the hover
  square.
- Group chips and pills.
- The window title's own dirty marker, if any.

## How to test

1. `cargo test tab_bar` — the new tests: "a dirty tab is as wide as a clean
   one" (red on master, where the label gains "● "), and the slot states.
2. compare.sh, master vs branch, light and dark: a row of tabs with a clean
   active tab, a dirty active tab, a dirty inactive tab, and a dirty tab with
   the pointer on its dot. Read every shot edge by edge: the dot is centred in
   the slot, nothing is clipped, the names no longer start with "●".
3. Manual (`cargo run`): open a file, type a character, the `×` becomes `●`
   and the tab keeps its width; move the pointer onto the dot, it becomes
   `×`; click, the save prompt appears; Save, the tab closes. Ctrl+S on a
   dirty tab turns the `●` back into `×`.
4. winvm (T0141): one shot of the same row on Windows.
5. `scripts/gates.sh` green.

## Acceptance criteria

- [ ] A dirty tab shows `●` in the close slot, and `×` there on hover; the
      name carries no dot.
- [ ] Clean and dirty tabs have the same width.
- [ ] Closing a dirty tab still asks about unsaved changes.
- [ ] Montages approved by the user, light and dark.
- [ ] `scripts/gates.sh` green.

## Affected files

- `src/ui/tab_bar.rs`.

## Notes

- Depends on T0153 only because both change `src/ui/tab_bar.rs`; T0153's
  single-primitive shapes are the model for drawing the dot.
