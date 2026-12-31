---
id: T0255
title: The split view's syntax colours follow a theme change
status: done
created: 2026-12-29
severity: moderate
area: ui
release: 1.0.0
depends-on: [T0247]
issue: 526
---

## Goal

With a split view open, a switch between the light and the dark theme leaves the code in
the panes in the old theme's colours. From light to dark ordinary code is dark on dark, at a
contrast of 1.90:1. The Panel Mode button keeps its light colours too.

## In scope

- At a theme change, both panes take the new theme's syntax colours, as the editor does.
- The Panel Mode button takes the theme's colours.
- The same for a change of the syntax theme, and of the custom theme, with the view open.

## Out of scope

- New colours: the panes get those they have when the view opens in that theme.

## How to test

### Regression test (red first)

A test that opens a split view with code in the light theme, switches to dark, and
compares the panes' style colours and the button's with those of a view opened in dark.

- Before: they differ. After: they are the same.

### By hand

1. Open a split view of a Rust file in the light theme, switch to the dark theme.
2. Expect the code readable, as after closing and opening the view again.

## Acceptance criteria

- [x] Light to dark, dark to light, and a change of syntax theme.
- [x] Before and after pictures, light and dark.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/ui/split_panel.rs`, `src/app/controllers/widget.rs`, `src/dispatch.rs`
  (`retheme_panels`), `src/main.rs`
- `tests/split_view_theme_ui.rs`
- `docs/pr/scenarios/split-theme.sh`, its fixture `diff-theme.rs`, its plugin
  `plugins/diff-theme-demo` and its line in the README

## Notes

- Measured on master in the review of T0247 (PR #503).
- In 1.0.0 by the user's decision of 2026-12-29.

## What was done

**The cause.** The panes were highlighted once, when the view opened. A theme
change replaced only the backgrounds in their style table. The buttons and the
marks on the scrollbars were made when the view opened too, and kept its
colours.

**The fix.** One function, `WidgetController::color_split_view`, colours the
text of both panes. It was the second half of `show_split_view`; now the view
calls it when it opens, and `dispatch::retheme_panels`, which every theme change
goes through, calls it again.

- The code that patched the old style table at a theme change is gone.
- The view keeps the name of its syntax and its changed lines. The text is read
  from the panes, for an editable right pane that was edited (see *Limits*).
- `SplitPanel::apply_theme` makes the buttons of an open view again, with the
  function that makes them when it opens, and sets the marks' colours.

**A new highlighting pass is needed.** The style buffer cannot stay: a style
letter stands for a colour of one theme, not for a kind of token. Two kinds that
share a colour in one theme can have two colours in the next.

**What it costs**, in a release build, the best of five, for a diff of two Rust
texts:

| Lines in each pane | Opening the view | Theme change, view open | Theme change, no view |
|---|---|---|---|
| 100 | 5.7 ms | 5.7 ms | 0.4 ms |
| 1,000 | 45 ms | 46 ms | 0.4 ms |
| 10,000 | 448 ms | 444 ms | 0.4 ms |

A change costs what opening costs, only while a view is open. Closing the
Settings dialog re-themes the panels, so it costs the same, also when no theme
was changed. Nothing runs when idle.

**The red test**, `an_open_split_view_follows_the_theme` (in
`tests/split_view_theme_ui.rs`). It opens a view in the real main window, changes
the theme with the app's own messages, then opens the same view again and compares
the two pixel by pixel. Before the fix all 24 comparisons failed, among them:

```
a diff tab, light to dark: 14504 of 612000 pixels are not those of a view opened in the theme
a docked view, dark to light: 14056 of 328000 pixels are not those of a view opened in the theme
the syntax theme SolarizedDark: 17030 of 612000 pixels are not those of a view opened in the theme
a custom theme removed: 19263 of 612000 pixels are not those of a view opened in the theme
behind another tab: 14504 of 612000 pixels are not those of a view opened in the theme
```

After: no pixel differs, in any of them. They cover:

- a diff tab and a docked view, light to dark and dark to light;
- the seven built-in syntax themes, and Settings saved;
- a custom theme made, edited (background and text) and removed;
- a view behind its document's tab during the change; the second of two views;
  Panel Mode after the change; another document in front;
- an edited right pane; a file without highlighting.

The view has removed, added and modified lines, marked words, line numbers and
the plugin's buttons. The two panes have different code.

A view opened by the same code would share its faults, so the test also checks
the colours themselves, written out for the default light and dark theme. In both
panes: a keyword, a comment, the changed line, the marked word, the modified line
and their marks on the scrollbar; plain text on the left, a number on the right.
It does so for a Rust file and for a plain text file. And it clicks Reject after a theme change and checks which view
the answer is for. On the old code 34 of these checks fail too.

These faults, put into the code one at a time, each make the test fail:

| Fault | What catches it |
|---|---|
| the syntax name is not kept | keyword and comment in both panes, number |
| the changed lines are not kept | the line and word backgrounds, both panes |
| the marks' light or dark is never set | the marks, light to dark |
| the syntax of the two panes swapped | keyword and comment in both panes, number |
| the theme's background given as its text colour | the text of a plain file |
| the editor's style table cut to 8 entries | keyword and number |
| the buttons made again for the next session | the click on Reject |

**Limits.** Text typed inside a line of an editable right pane is coloured right
after a theme change. When lines were added or removed there, the diff
backgrounds stay on the request's line numbers, so they mark other lines: with
three lines inserted at the top, the green is on an unchanged line. Before this
ticket the colours were off after typing too. What typing itself does to the
colours is not part of this ticket.

**In the app** (`split-theme.sh`, X11): the whole window after light to dark is,
pixel by pixel, the one of a view opened in dark, and the other way round. A view
that is just opened is the same before and after this ticket.

## Approved (2026-12-30)

The user approved the PR, with the changed look, and its merge.
