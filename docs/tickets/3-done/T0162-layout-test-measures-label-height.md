---
id: T0162
title: The dialog layout tests catch a label whose lines run past its widget's height
status: done            # todo | review | done
created: 2026-12-10
severity: minor
area: process
release: 0.9.11
depends-on: []
issue: 332
---

## Goal

`layout_failures` (`tests/support/ui_layout.rs`) is how the dialog tests
(`settings_dialog_labels_fit` and the others) catch clipped labels before
a screenshot does. It has two blind spots:

- `label_overflows` skips every label with `ALIGN_WRAP` or `ALIGN_CLIP`;
- for the others it compares only the width: `let (text_w, _) =
  fltk::draw::measure(…)` throws the height away.

So a label that wraps onto more lines than its widget is tall, or a
`\n` label with one line too many, passes. It was found on 2026-12-10, in
T0158's review:

- the Store note with "no personal data is sent" added took a third line
  at font 18;
- that line ran past its 35 px frame onto "Large Files:";
- the test stayed green, and only the shot showed it.

## In scope

- `label_overflows` also checks the height, for every label it measures.
- It now measures wrapped labels too, at the widget's width the way FLTK
  draws them. Use fltk's wrap-aware measure, `fl_measure` with a width.
  Compare lines × line height, plus the label padding, with `w.h()`, at
  +0 and +2 pt as the width check does.
- `ALIGN_CLIP` labels stay skipped: clipping is their declared intent.
- A regression test in `tests/` builds a small window with:
  - a wrapped label that needs three lines in a two-line widget;
  - a `\n` label one line too tall.

  `layout_failures` must report both, and must report neither once the
  widgets are tall enough.
- Run the whole UI test suite. Any dialog the new check flags is a real
  clipping defect: list it in the ticket. Fix it here if it's a one-line
  height change; otherwise give it its own ticket. Never loosen the check
  to make it pass.

## Out of scope

- The settings note's text (T0158 kept the two-line version).
- Labels drawn outside their widget (`outside_label_failures` already
  covers them).

## How to test

1. **Red test first.** Write the regression test, and run it on master
   through `scripts/gates.sh` (private Xvfb).
   - Expect it to fail, because `layout_failures` reports nothing for
     either label.
   - Record the run in the ticket.
2. After the change: the regression test is green.
3. `nix develop -c cargo test --test settings_dialog_layout`, and every
   other test that uses `layout_failures`: green, or each new failure
   listed and handled as above.
4. `scripts/gates.sh` green.

## Acceptance criteria

- [x] A wrapped or multi-line label taller than its widget is reported, at
      +0 and +2 pt.
- [x] The regression test failed on master and passes now.
- [x] Every dialog test is green, with any real overflow found fixed or
      ticketed.
- [x] `scripts/gates.sh` green.

## As built

- `tests/support/ui_layout.rs`, `label_overflows`:
  - wrapped labels are no longer skipped. They are measured with
    `fltk::draw::wrap_measure` at the width FLTK wraps them at
    (`label_box`: the widget less its frame, and 6 px less when the label
    is aligned left or right, as `Fl_Widget::draw_label` does). A wrapped
    label is too wide only when one word is longer than that width;
  - the height is checked for every label it measures, at +0 and +2 pt.
    The label's lines (one `fl_height` each) must fit inside the widget's
    frame, less the blank part of the line boxes (`line_box_slack`);
  - `ALIGN_CLIP` labels stay skipped.
- **Why not the bare line boxes.** Compared line box against frame, the
  check flagged every 20 px section header at +2 pt (Settings, the plugin
  config, Themes, Preview): `fl_height` is 22 px at Noto Sans 16. Those
  labels are centred and not clipped. The 2 extra px are the font's blank
  ascent and descent, and no glyph leaves the widget. So the check measures
  the ink: every line box but the last, plus the last line's em, which is
  the text height less `fl_height - size`. A label aligned to the top or
  bottom spills on one side only and gets half that. The orchestrator
  accepted this rule on 2026-12-10. It still catches T0158's third line,
  the regression test and the four overflows below.
  The rule is exact while the glyphs stay within the em. Descenders reach
  a little further: in Noto Sans a 'g' or 'p' goes about 0.24 em below
  the baseline. So at 16 px up to about 2 px of a descender may cross a
  centred label's bottom edge unreported, and screenshots stay the check
  for that (ferrispad-3a's review note).
- `tests/ui_layout_label_height.rs`: the regression test, plus the rule's
  exact boundaries at +0 pt (review round 1). Each expected height is
  worked out in the test from `draw::height()` and the size:
  - a centred three-line label fits at its ink height and is reported
    1 px below it;
  - the same label aligned top: half the slack;
  - in a `DownBox`: the boundary moves by the frame's `dh`;
  - a left-aligned wrapped label wraps 6 px inside its widget: two words
    that would fit the widget on one line need two.

  ferrispad-3a's five surviving mutants of `label_overflows` (top slack,
  centred slack, the 6 px inset, the height boundary, the frame) are all
  killed by it (`T0162.saved/mut-M1..M5.log`).
- The regression test itself: A wrapped label
  needs three lines in a two-line frame, and a `\n` label is one line too
  tall. Both must be reported, and neither once the frames are tall
  enough.

### Overflows the new check found, all fixed here (height only)

The orchestrator decided on 2026-12-10 to fix all four in this ticket,
with no exemption list.

| Dialog | Label | Before | Needed | After |
|---|---|---|---|---|
| Community plugin install | "⚠ This plugin monitors every keystroke…" (wrapped) | 32 px | 41 px at +0, 49 at +2 | 50 px |
| Community plugin install, manual URL | "This plugin is not listed in the community index…" (wrapped) | 18 px | 26 px at +0, 31 at +2 | 32 px |
| File Too Large | the four-line message | 80 px | 82 px at +2 (Noto Sans); with DejaVu Sans its first line wraps: 5 lines, 92 px on CI, 96 px with nixpkgs' DejaVu | 96 px; the window grows 280 → 290 px |
| About | the seven-line info text | 120 px | 134 px at +2 | 136 px; the window grows 330 → 346 px and the buttons move down 16 px |

- `community_install.rs` also raises its `content_height` estimate to
  match, so the scroll area keeps its size rule.
- The community install dialog opens only after a GitHub fetch, so it
  cannot be shot offline. Its two fixes are checked by
  `new_dialog_windows_build` only: pending the user.
- `docs/pr/scenarios/about-licenses.sh` clicks the About buttons 33 px
  above the window's bottom edge, rather than at y = 297, so it works on
  both window heights.

## Verification

- Red test on master (`0b18ce9`), through the private Xvfb:
  `layout_check_reports_labels_taller_than_their_widget` panicked with
  "a wrapped label needing 3 lines in a 40px widget is not reported: []".
  Saved in `~/Code/personal/ferrispad-wt/T0162.saved/red-test-master.log`.
- After the change: `ui_layout_label_height`, `settings_dialog_layout` and
  `ui_dialogs` are green.
- **Fonts differ: CI caught one more line.** At `932f46b`, CI (Ubuntu,
  DejaVu Sans) failed `new_dialog_windows_build`: the File Too Large
  message's first line wraps there at +2 pt, so 5 lines need 92 px, more
  than the first fix's 84. The host has only Noto Sans, so the local gates
  could not see it. Reproduced locally with a fontconfig holding only
  nixpkgs' `dejavu_fonts` (96 px there), then fixed with 96 px. The four
  layout test binaries are green with both DejaVu and Noto
  (`T0162.saved/dejavu-2.log`, `noto-2.log`).
- `docs/pr/scenarios/dialogs-too-large.sh` clicks "View Read-Only" at
  y = 130, inside the button on both builds (105–135 before, 117–147
  after).

## Affected files

- `tests/support/ui_layout.rs` — `label_overflows`.
- `tests/` — the regression test.
- Possibly a dialog's height, if the new check finds a real overflow.

## Notes

- Found by ferrispad-dd and confirmed by ferrispad-3a while reviewing
  T0158 (#327). The user agreed to the ticket on 2026-12-10.

## Review

ferrispad-3a approved 85413f1, then re-reviewed and approved the head
4c9d93d after the CI font fix (File Too Large's message frame 96 px, window
290 px). The four layout binaries pass with Noto and with DejaVu only; the
same run with the old 84 px is red. CI 4/4 green on 4c9d93d.

## User verification

2026-12-10: the user verified the PR, first at 85413f1 and again at 4c9d93d
after being shown the taller File Too Large dialog ("ok 334 e 336").
