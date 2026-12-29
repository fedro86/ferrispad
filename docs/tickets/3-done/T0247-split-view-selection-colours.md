---
id: T0247
title: Selected text in the split view is readable in the light theme
status: done
created: 2026-12-28
severity: moderate
area: ui
release: 1.0.0
depends-on: [T0238]
issue: 501
---

## Goal

In the split view with a light theme, selected text is dark grey on dark blue and
can hardly be read. The panes set their background and their text colour from the
theme but no selection colour, so FLTK's default is used.

## In scope

- Both panes take the selection colour of the editor's theme, as the editor does,
  when the view opens and when the theme changes while it is open.
- The colours of added and removed lines stay readable when they are selected.
- A test compares the contrast in every built-in theme, as for the editor.

## Out of scope

- The colours of the panes without a selection.

## How to test

### Regression test (red first)

A test that opens a split view in the light theme and checks both panes'
selection colour against `editor_selection_color` and the contrast rule.

- Before: FLTK's default colour. After: the theme's.

### By hand

1. In the light theme, open a split view, select some lines in each pane.
2. Expect the same selection colour as in the editor, and readable text.
3. Switch to the dark theme with the view open: the same.

## Acceptance criteria

- [x] Selected text in both panes passes the contrast rule in every theme.
- [x] Before and after pictures, light and dark, approved by the user.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/ui/split_panel.rs`, `src/ui/contrast.rs`
- `tests/fltk_main_thread.rs`
- `docs/pr/scenarios/split-selection.sh`, its fixture plugin
  `plugins/diff-lines-demo` and its line in the README

## Notes

- Found in the review of T0238 (PR #492).
- In 1.0.0 by the user's decision of 2026-12-28.

## What was done

**Two causes.**

1. The panes never set a selection colour, so they had FLTK's: (0, 0, 128).
   The contrast rule asks for 4.5:1 only on the colours it knows as a
   selection, and that one is not among them.
2. In a pane without the keyboard FLTK draws the selection as 40 % of the
   line's own background and 60 % of the selection colour. The rule knew that
   mix for the editor's background only, not for the five colours of added,
   removed and modified lines. With cause 1 alone fixed, the test still
   failed, at 1.34:1 to 1.40:1.

**The fix.** `SplitPanel::apply_theme`, which runs when the view opens and at
every theme change, takes the colour from `contrast::register_split_view`:

- it is the colour the editor has, so a custom theme's own selection colour
  counts too, not only `editor_selection_color`;
- the mix on each of the six line backgrounds is recorded for the contrast
  rule.

The line backgrounds were written out twice in `split_panel.rs`. They are now
in one function, `diff_backgrounds`, with the same values.

**The red test**, `split_view_selection_reads_on_every_theme` (in
`tests/fltk_main_thread.rs`). It opens the view in the seven built-in themes
and in one custom theme, then changes the theme through all eight with the
view open. For each line colour it asks FLTK which colour it draws 256 greys
and the text colour in, with and without the keyboard in the pane. Before the
fix:

```
InspiredGitHub, opened: the left pane selects in (0, 0, 128), the editor in (0, 120, 215)
InspiredGitHub, opened: left pane, 1629 unreadable pairs, worst 1.16:1, (19, 19, 19) on (0, 0, 128) (style 0, focused)
```

and the same for every theme and both panes. After: no pair below 4.5:1.

**The same mistake elsewhere.** The other text views are the dialogs', which
set the selection colour in their shared constructors (T0097).

## Approved (2026-12-29)

The user approved the PR and its merge.
