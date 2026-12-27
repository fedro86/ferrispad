---
id: T0226
title: Lay out mixed right-to-left lines correctly: cursor, clicks, selection, one baseline
status: review
created: 2026-12-27
severity: ~
area: ui
release: 1.0.0
depends-on: [T0225]
issue: 471
---

## Goal

On a line with Arabic, Hebrew or Persian text, FerrisPad today draws the
cursor in the wrong place, a click lands on the wrong letter, and a
selection repeats or hides text (T0222 §1). The text itself is safe: only
its drawing is wrong. After this ticket, the cursor, clicks and selections
match the letters on screen, with each line in its own direction (from its
first strong letter), which is the user's choice for the default mode.

## In scope

- The spike's hook, made ready for production:
  `src/app/services/bidi.rs` with `unicode-bidi`, installed at startup. The
  bidi levels are resolved on the whole logical line, then each wrapped
  visual line is reordered (the spike resolved each visual line alone).
- One baseline for all the pieces of a line, and the spacing between them
  as one layout gives it (in the spike they sit at different heights).
- Each piece drawn inside an explicit override (RLO or LRO … PDF) instead
  of behind a mark, so text that holds override characters shows in the
  Unicode algorithm's order, and the cursor and selection match it.
- The C++ side treats the hook's runs as untrusted: they must be
  increasing, disjoint and inside the line, or the line falls back to
  FLTK's own drawing.
- A temporary byte limit above which a line keeps FLTK's own drawing, so
  that `master` never freezes on a huge line before T0227 removes the need.

## Out of scope

- Speed on long lines: T0227. Right-aligned paragraphs and their shortcut:
  T0231. Left/Right by screen order: T0229.
- Checking how it looks on Windows (T0232) and macOS (T0233).
- Arabic letters cut at the bottom on Linux: T0234.

## How to test

### Regression test (red first)

A UI test from the spike's `tests/rtl_layout_ui.rs`, on the real main
window. In "مرحبا بالعالم" the cursor after the 3rd letter must be left of
the cursor at the line's start, and a click between two letters must land
between them:

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test rtl_layout_ui' scripts/gates.sh
```

- Before: it fails, the cursor moves right from the left margin. After: it
  passes.
- Unit tests of the runs in `bidi.rs`: Arabic, Hebrew, mixed, digits, a
  tab, brackets, RLO and LRO, a wrapped line whose neutral characters fall
  at the wrap point.
- Tests of the C++ layout through the C API, with bad runs (overlapping,
  out of range, unordered): the line falls back and nothing crashes.

### Shots

`compare.sh` against `master`, light and dark: `rtl-today.sh`,
`rtl-today-sans-arabic.sh`, and a new fixture line "left <RLO>WXYZ<PDF>
right". Look at the baseline of every mixed line, edge by edge. The changed
look needs the user's OK.

### By hand (a person at the keyboard)

1. `XDG_CONFIG_HOME=$(mktemp -d) nix develop -c cargo run -- docs/pr/scenarios/fixtures/rtl-mixed.txt`
2. Click between two letters of the Arabic word on line 2, type `x`:
   expect it exactly there.
3. Select across `FerrisPad` on line 3: expect no repeated word.
4. Once in a Wayland session, once in X11.

## Acceptance criteria

- [ ] Cursor, clicks and selection match the letters on every line of
      `rtl-mixed.txt`.
- [ ] All pieces of a line share one baseline.
- [ ] Overrides show as the algorithm says ("left ZYXW right"), and the
      selection highlights the letters it holds.
- [ ] Bad runs from the hook never crash or write out of bounds.
- [ ] A left-to-right file draws pixel-identically to `master`
      (`ltr-unchanged.sh`, `AE 0`), and no slower beyond noise
      (`tests/draw_timing.rs`, numbers in the ticket).
- [ ] The red test failed before the fix.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- The fork: `Fl_Text_Display.cxx`, `Fl_Text_Display.H`, the cfltk bindings
- `src/app/services/bidi.rs` (new), `src/app/services/mod.rs`, `src/main.rs`
- `Cargo.toml` (`unicode-bidi`, the rev), `THIRD-PARTY-NOTICES.md`
- `tests/rtl_layout_ui.rs`, `docs/pr/scenarios/`

## Notes

- Size: L (S up to a day, M 2–4 days, L 1–2 weeks).
- This is the first of three parts of T0224's ticket 2: T0226 (correct),
  T0227 (fast), T0228 (visible control characters).
- The override defect was only in the spike, never in a release; the user
  confirmed on 2026-12-27 that it is a normal bug.
- FLTK is changed in the public fork `fedro86/fltk-sys-ferrispad`, by the
  recipe T0225 wrote in `docs/guides/BUILD_GUIDE.md`: a branch there, then a
  new tagged rev pinned in `Cargo.toml`.
- Background: `docs/tickets/3-done/T0224-rtl-option-c-spike.md` (the
  spike: how it works, measurements, what does not work, the user's
  decisions) and `docs/tickets/3-done/T0222-rtl-reading-order-study.md`.
  The spike's code is branch `spike/T0224-rtl-code` (`82eb485b`, no PR).
- Issue #446: this ticket's own issue says "Part of #446" and never closes
  or comments on #446.
