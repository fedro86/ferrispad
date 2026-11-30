---
id: T0154
title: A tab's unsaved-changes dot takes the close mark's place
status: review          # todo | review | done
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

1. **Red, then green:**
   ```bash
   nix develop -c cargo test --lib tab_bar
   ```
   (under `xvfb-run -a` with no `DISPLAY`, as `scripts/gates.sh` runs it).
   `a_dirty_tab_is_as_wide_as_a_clean_one` replaces
   `an_unsaved_tab_makes_room_for_its_dot`. On master it fails because the
   dirty tab grows and its neighbour moves:
   `left: [(0, 4, 86), (1, 92, 98), (2, 192, 86)]`,
   `right: [(0, 4, 86), (1, 92, 86), (2, 180, 86)]`
   (`T0154.saved/red-width.txt`). On the branch it passes, with
   `the_close_slot_shows_the_dot_until_the_pointer_is_on_it` (the slot's
   three states) and `every_text_size_puts_the_dirty_dot_in_the_close_slot`
   (at 10, 13 and 20 pt: the dot centred on the mark's slot and on the hover
   square, inside the tab, and a click on it is a close click).
2. **Linux, compare.sh**, master vs branch, light and dark:
   ```bash
   .claude/skills/new-pr/compare.sh docs/pr/scenarios/tab-dirty-dot.sh ~/Code/personal/ferrispad-wt/uitest-T0154/s13
   ```
   Shots: `dirty-inactive` (b and c dirty, d active and clean),
   `dirty-active` (c dirty and active), `hover-dot` (the pointer on b's
   dot), `close-prompt` (the screen after a click on that dot). Expected on the branch: no "●" before any name; the dot in the
   close slot of b and c; on b's slot under the pointer, the `×` on its
   hover square; every tab as wide as when clean.
3. **Windows (winvm)**, the branch's CI build, light and dark:
   ```bash
   W=.claude/skills/winvm/winvm.sh
   $W fetch-build pr/313 /tmp/fp-313
   THEME=light $W scenario docs/pr/scenarios/windows/tab-dirty-dot.sh /tmp/t0154-light \
       --app /tmp/fp-313/FerrisPad-windows-x64-*/FerrisPad.exe
   ```
   The same row, two shots (`dirty-inactive`, `hover-dot`).
4. **Manual** (`cargo run`, throwaway `XDG_CONFIG_HOME`/`XDG_DATA_HOME`):
   open a file, type a character: the `×` becomes `●` and the tab keeps its
   width. Move the pointer onto the dot: it becomes the `×` on its hover
   square. Click: the unsaved-changes prompt appears. Cancel, then Ctrl+S:
   the `●` turns back into `×`.
5. `scripts/gates.sh` green.

## Acceptance criteria

- [x] A dirty tab shows `●` in the close slot, and `×` there on hover; the
      name carries no dot.
- [x] Clean and dirty tabs have the same width.
- [x] Closing a dirty tab still asks about unsaved changes (the click path
      is unchanged: the slot's hit box and `HitResult::Tab { is_close }`
      are the same; to confirm by hand, step 4).
- [ ] Montages approved by the user, light and dark.
- [x] `scripts/gates.sh` green.

## As built

- `tab_label` is gone: a tab's width and its title come from its
  `display_name` alone, so a dirty tab is as wide as a clean one.
- `close_slot(is_dirty, close_hovered)` (pure) says what the slot shows:
  `Mark`, `HoveredMark` (the pointer on the slot, dirty or not) or
  `DirtyDot`. The draw code matches on it: `draw_dirty_dot` or
  `draw_close_button` as before.
- `draw_dirty_dot` fills one circle (`draw::draw_pie`, a lone full
  circle, as the pill's dot) in the colour the `×` would have: dim until
  the pointer is on the tab, then the tab's text colour.
- Its square is `dirty_dot_box`: centred on the `×`'s slot
  (`close_mark_x`, shared with `draw_close_button`) and on the hover
  square. Its diameter is the new metric `dirty_dot_size`, `scaled(5)`:
  6 px at the default size 13. A first try at `scaled(6)` (7 px) sat
  1 px below the `×`; at 6 px the dot's top is the `×`'s top (rows
  48–53 against 48–52 in the Linux shot), measured with
  `T0154.saved/glyph-box.py`.
- Hit testing is untouched: the close box was already the slot's.
- `docs/pr/scenarios/tab-dirty-dot.sh` (Linux) and
  `docs/pr/scenarios/windows/tab-dirty-dot.sh` (Windows). Ctrl+Tab did not
  switch tabs under Xvfb (the typed keys stayed in a.txt), so both click
  the tabs; the Linux clicks land on the tab bodies in both master's
  layout (a dirty tab grows there) and the branch's.

**For the user to judge on the montages:** the dot is the `×`'s colour, as
the ticket asked, so on the active tab it is dim until the pointer is on
the tab; master's dot before the name was in the label's colour. It is
also smaller than master's "●" glyph. Both are one-line changes if a
stronger dot is wanted.

## Verification

- Red: `a_dirty_tab_is_as_wide_as_a_clean_one` on master's code,
  `T0154.saved/red-width.txt` (output under *How to test*).
- Green: `cargo test --lib tab_bar`, 33 passed, with the three new tests
  (`T0154.saved/green-tabbar.txt`); `scripts/gates.sh` green after the
  merge of master (939 tests, `T0154.saved/gates-1.txt`).
- Linux, `compare.sh` master `f1cfe9f` vs the branch `82a1eac`, light and
  dark, size 13: `~/Code/personal/ferrispad-wt/uitest-T0154/s13d/`. Read
  edge by edge: no tab changes width when its document becomes dirty (the
  branch's a–d stay at the same x in all three shots), the dot sits in the
  slot, the hover square and the `×` replace it under the pointer, nothing
  is clipped. The dot's box is x 106–111, y 48–53 against the `×`'s
  x 225–229, y 48–52 (`glyph-box.py`).
- Windows (winvm), CI's build of `6ad3001` (the branch with master
  merged): `windows/tab-dirty-dot.sh`, light and dark, exit 0;
  `T0154.saved/win-light/`, `win-dark/`. The same row; GDI+ draws the dot
  about a pixel larger (a pie's box grows by one pixel there, T0153), a
  lone circle, so nothing sticks out of a shape.
- Closing a dirty tab from its dot: the Linux scenario's last step clicks
  b.txt's dot and shoots the screen (`close-prompt`): the themed prompt
  "\"b.txt\" has unsaved changes." with Cancel, Discard and Save. Run
  again after the merge of master (`uitest-T0154/s13e`, master `f87e4c1`):
  the three tab-bar shots are identical to the pre-merge ones (AE = 0).

## Affected files

- `src/ui/tab_bar.rs`: `close_slot`, `close_mark_x`, `dirty_dot_box`,
  `draw_dirty_dot`, the `dirty_dot_size` metric; `tab_label` removed; the
  tests.
- `docs/pr/scenarios/tab-dirty-dot.sh`,
  `docs/pr/scenarios/windows/tab-dirty-dot.sh`.

## Notes

- Depends on T0153 only because both change `src/ui/tab_bar.rs`; master
  (with T0153, f87e4c1) is merged in.
