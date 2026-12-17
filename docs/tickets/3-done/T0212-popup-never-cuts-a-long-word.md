---
id: T0212
title: A themed popup wraps a word longer than its width, so a long file name is never cut
status: done            # todo | review | done
created: 2026-12-17
severity: minor         # severe | moderate | minor   (for audit-derived tickets)
area: ui                # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: []          # other ticket IDs that must land first
issue: 437               # GitHub issue number, filled when work starts
---

## Goal

A themed popup cuts any word wider than its message area. The message is
not wrapped by FerrisPad. The label has `Align::Wrap | Align::Clip`, so
FLTK wraps it, and FLTK breaks a line only at a space: a word with no
space is drawn on one line, and what does not fit is clipped. A long file
name is such a word. The Large File Warning for
`generated-night-shift-export-from-the-warehouse-scanner-2026-12-16-not-utf8.txt`
shows `"generated-night-shift-export-from-the-warehouse-scanner-2026`, and
the rest of the name is lost, in light and in dark (shot on master
6930223 with `shoot.sh`: `~/Code/personal/ferrispad-wt/warn-shot/out/`).
Every message built with `show_themed_choice`, `show_themed_message` or
`show_themed_input` has the same flaw, about 65 call sites. Many of them
name a file: the T0209 save refusals, the T0210 questions, the reload
prompts.

The popup's height has a related flaw. `popup_height` estimates the lines
from a count of 52 characters per line, not from the measured wrapping, so
a message of wide characters, or one that FLTK wraps earlier, can be
taller than the space it gets.

## In scope

- One rule in the themed popup: the message is wrapped by FerrisPad, with
  the existing measured `wrap_lines` (it breaks after spaces, and inside a
  word only when the word alone is too wide). It is wrapped at the message
  area's width, with the label's font and size, and before '@' is escaped
  (`popup_message_label`).
- `popup_height` counts the lines that wrapping gives, not an estimate
  from characters per line. `POPUP_MAX_LINES` still caps it.
- The rule lives in `build_themed_popup`, so every caller gets it with no
  change at the call site.

## Out of scope

- Shortening names in the middle, as the File Too Large and Loading
  dialogs do (`fit_name`): in a popup the whole name stays readable,
  wrapped.
- Where the popup opens on screen. In the shots without a window manager
  it opened partly off screen. That is not checked here, and may be how
  Xvfb places a window when no window manager runs.
- The width of the popup (420 px) and its look.

## How to test

### Regression test

```bash
scripts/gates.sh    # the check builds a real popup: UI tests run only through the gates
nix develop -c cargo test --lib ui::dialogs::tests::popup_   # the pure unit tests, no window
```

- A unit test on the label and the height. The message is the Large File
  Warning for the long name above (`large_file_warning_message`). Every
  line of the label must measure at most the message area's width
  (`label_width` at the popup's label size). Joined, the lines must hold
  the whole name, and `popup_height` must give at least that many lines.
- Before the fix it FAILS: the label is the message as written, and its
  first line measures wider than the area.
- A UI test, if one is practical in `ui_dialogs`: build the popup, then
  check that the message frame's lines fit its width.

### Manual repro

The shots use `.agents/skills/new-pr/shoot.sh`, with a scenario that opens
a file over the Large File Warning limit and with a long name (T0210's
`docs/pr/scenarios/_not-utf8-steps.sh` makes one). Move the warning
on screen (`xdotool windowmove`) and shoot the window
(`shot warning '^Large File Warning$'`).

- Before: the first line ends at `…scanner-2026`.
- After: the name continues on the next lines, whole, and nothing is cut
  at the right edge. Light and dark.

## Acceptance criteria

- [ ] The Large File Warning with the long name above shows the whole
      name, wrapped, in light and dark (before|after montage, user's OK).
- [x] No line of a themed popup's message is wider than its message area.
- [x] The popup's height fits the wrapped lines; a message over
      `POPUP_MAX_LINES` lines is still capped.
- [x] Regression test added and green; it failed before the fix.
- [x] The gates pass with zero warnings.

## Affected files

- `src/ui/dialogs/mod.rs` — `build_themed_popup`, `popup_message_label`,
  `popup_height` (and its tests), `wrap_lines` reused as it is.

## User verification

- 2026-12-17: ferrispad-a0 approved PR #439 at head 5020ab4; the user verified it and approved it ("ok 439"). The ticket moves to `3-done/`.

## Notes

- Found by ferrispad-79 while shooting T0210's long-name notice
  (2026-12-16); confirmed by the orchestrator with `shoot.sh` on master
  6930223.
- `wrap_lines` already serves `community_install.rs`,
  `plugin_permissions.rs` and `browser_confirm.rs` this way.

## What was done (2026-12-17)

Branch `ticket/T0212` from `master` 6930223, issue #437.

### The red test

`popup_wraps_a_word_longer_than_its_width`, a main-thread check in
`src/ui/dialogs/mod.rs` (`main_thread_checks`), registered in
`tests/fltk_main_thread.rs`: unit tests may not build FLTK widgets
(`fltk_test_guard`, T0113). It builds the real popup with
`build_themed_popup`, lays its Flex out, and measures the message frame's
label as FLTK draws it (`draw::wrap_measure` at the frame's inner width,
symbols on). Each case must have no line wider than the area, lines that
fit the frame's height, and the whole message drawn. The cases:

- the Large File Warning for the long name of the Goal;
- a long word with '@' in it ('@' doubled after the wrap);
- 90 CJK characters with no space;
- "Emoji " and 60 emoji with no space;
- an empty message;
- the input popup, with the long name in its prompt;
- 40 lines, over `POPUP_MAX_LINES` (24): the first 24 are shown.

On 6930223 it failed for the bug's reason (saved:
`~/Code/personal/ferrispad-wt/T0212.saved/red.txt`):

```
large file warning: a line is 501px, the message area 384px: "\"generated-night-shift-export-from-the-warehouse-scanner-2026-12-16-not-utf8.txt\" is 200.0 MB …"
'@' in a long word: a line is 1018px, the message area 384px: …
CJK, no spaces: a line is 1170px, the message area 384px: …
emoji: a line is 960px, the message area 384px: …
input prompt: a line is 501px, the message area 384px: …
input prompt: the lines need 54px, the frame has 36px
test popup_wraps_a_word_longer_than_its_width ... FAILED
```

The last line is the height flaw: the 52-characters-a-line estimate gave
the input prompt two lines, and FLTK drew three.

### The fix: one rule in `build_themed_popup`

- `popup_message_lines(message, width, measure)`: each of the message's
  own lines wrapped by the existing `wrap_lines` (after a space; inside a
  word only when the word alone is too wide). Joined, the lines give the
  message back without its '\n's. It stops at `POPUP_MAX_LINES`. A
  paragraph is cut first to what the remaining lines could hold at 1 px a
  character, so a huge message is never measured whole.
- `build_themed_popup` measures in the font and size the label is drawn
  in (Helvetica, 13), against `POPUP_MESSAGE_WIDTH` (the frame less the
  3 px FLTK leaves each side of a left-aligned inside label: 384 px). The
  label is the lines joined with '\n', then '@' doubled
  (`popup_message_label`, unchanged). `Align::Wrap` is gone: the lines
  already fit. `Align::Clip` stays.
- `popup_height(lines, has_input)` takes the number of those lines (at
  least two, at most `POPUP_MAX_LINES`).
- Removed: `wrapped_line_count` and `POPUP_CHARS_PER_LINE`, the estimate,
  and their test. No caller changed: all of `show_themed_*` /
  `build_themed_*` get the rule.
- Unit tests, with a fake measure (no window):
  `popup_message_lines_wrap_and_keep_the_text` (line breaks kept, a long
  word split, nothing lost, wide characters measured, an empty message,
  width 0) and `popup_message_lines_stop_at_the_cap` (500 lines give 24; a
  1,000,000-character word is never measured longer than 24 × 70
  characters). `popup_height_grows_with_the_lines_and_is_capped` replaces
  the old height test.

The wrap measures with the font at its drawn size, not with `label_width`
(+2 pt and 4 px a side). A first try with `label_width` broke lines about
75 px early, as the shot showed; the exact measure fills the line, and
the shots and the check confirm nothing crosses the edge.

### Limitation

`wrap_lines` breaks inside a word between characters, not grapheme
clusters. A joined emoji sequence (ZWJ) or a combining mark wider than a
whole line could be split across two lines. Nothing is lost; it only
draws as two parts. Not addressed here.

### Seen in the app

`compare.sh` with the orchestrator's scenario `warn-long-name.sh` (copied
to `T0212.saved/scen/`), master 6930223 vs the branch, light and dark.
Before, the first line ends at `…scanner-2026`, cut at x = 401 of the
420 px window. After, the name runs on: `…scanner-202` / `6-12-16-not-utf8.txt"
is 1.0 MB which may take a while to load` / `and use significant memory.`
The first line ends at x = 397, inside the frame (402). The window keeps
its size (420 × 160).
