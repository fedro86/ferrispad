---
id: T0164
title: The File Too Large and Loading File dialogs shorten a long file name to fit
status: done            # todo | review | done
created: 2026-12-10
severity: minor
area: ui
release: 0.9.11
depends-on: []
issue: 337
---

## Goal

The "File Too Large" dialog puts the file name inside its message:
`"<name>" is 2.1 GB which exceeds the maximum…`. The message sits in a frame
of fixed height (96 px since T0162, room for five lines). A file name can be
up to 255 bytes long, so a long one wraps onto more lines than the frame holds.
The end of the message ("Choose an option:") then runs over the buttons or
is cut off. The "Loading File" progress dialog has the same weakness: its
status line `Loading "<name>"...` is one fixed 25 px line in a 380 px wide
frame, so a long name runs past both edges.

T0162 made the layout test measure label height, but its fake file name is
`huge.log`, so the test never sees this case.

## In scope

- One shared helper that shortens a string in the middle with "…", keeping
  the head and the tail (the tail holds the extension). It counts characters,
  never bytes, so it can never split a multi-byte character. Put it in
  `src/app/services/text_ops.rs`, next to `floor_char_boundary`.
- Reuse it in place of the two copies of the same code that exist today:
  `elide` in `src/app/services/recent_files.rs:187` and the `middle` closure
  in `fit_row_label` (`src/ui/start_page.rs:856`). Their behaviour and their
  tests stay as they are.
- File Too Large (`build_file_too_large_dialog`,
  `src/ui/dialogs/large_file.rs`): shorten the name before it goes into the
  message, so the message always fits the 96 px frame. That must hold at the
  +2 pt bump of the layout test and with both Noto Sans and DejaVu Sans,
  since T0162's CI found DejaVu wider. Pick a character limit that passes
  those checks, and give the reason in a comment.
- Loading File (`load_to_buffer_with_progress`, the "Loading File" window in
  the same file): shorten the name in `Loading "<name>"...` the same way, so
  the line fits 380 px.
- Layout tests: in `tests/ui_dialogs.rs` (`app_data_dialogs`), add the File
  Too Large dialog built with a 255-character name, once without spaces and
  once with spaces, next to the existing `huge.log` entry. If the Loading
  dialog has no builder the test can reach, split one out the way
  `build_file_too_large_dialog` was (a builder that returns the window
  without showing it), and add the same two long names for it.

## Out of scope

- The "Large File Warning" choice (`show_large_file_warning`). It goes
  through `show_themed_choice`, which already makes its window taller to fit
  the wrapped message (`wrapped_line_count`). Shortening the name there is
  optional, and only if it comes for free from the shared helper.
- Showing the full path or the full name anywhere else, such as a tooltip.
  The tab title and the status bar already show the file.
- Any change to the dialogs' sizes, buttons or wording for ordinary names.
  `huge.log` must look exactly as it does on master. *Amended during the
  work, approved by the user on 2026-12-10:* the File Too Large message
  frame grows from 96 to 104 px (see *As built*).

## How to test

### Regression test

```bash
scripts/gates.sh
# or just the dialog layout tests, on the private display:
#   flatpak-spawn --host bash -lc "$PWD/scripts/gates.sh $PWD"  (whole gate)
```

The new `app_data_dialogs` entries ("file too large, long name", "file too large, long
name with spaces", and the same for Loading File if it gets a builder) are
checked by the existing layout tests in `tests/ui_dialogs.rs`
(`label_overflows` with the +2 pt bump, sibling overlaps).

- Before the fix: the long-name entries FAIL. `label_overflows` reports the
  File Too Large message frame as taller than 96 px. Record the exact
  failure lines in this ticket.
- After the fix: they pass, the `huge.log` entry is unchanged, and the gates
  are green.
- Unit tests for the helper in `text_ops.rs`:
  - a string at or under the limit is returned unchanged;
  - a longer one comes back exactly at the limit, with "…" in the middle and
    the extension kept;
  - a name made of multi-byte characters (for example 300 × "é") doesn't
    panic and comes out at the limit in characters.

### Manual check (screenshots, via new-pr)

With the new-pr skill's `compare.sh`, shoot a scenario that opens a fixture
over the editable limit with a long name, next to `dialogs-too-large.sh`.
The fixture's size comes from the scenario's settings, as in that one. The
montage (master | branch, light and dark) must show:
- before: the message running over the buttons or cut off;
- after: the name shortened with "…", and the full message and all four
  buttons visible.

## Acceptance criteria

- [x] File Too Large keeps the whole message in its frame for a
      255-character name, with and without spaces, at +2 pt, with both Noto
      and DejaVu.
- [x] Loading File keeps `Loading "<name>"...` within its width for the
      same names.
- [x] The same holds for a name of capitals and for a CJK name, which are
      wider per character (review, ferrispad-3a).
- [x] One shared middle-shortening helper. `recent_files.rs` and
      `start_page.rs` use it instead of their own copies, and their existing
      tests still pass.
- [x] The new long-name layout tests failed before the fix and pass after it.
- [x] huge.log: the same message and buttons as on master; the window is
      8 px taller (104 px frame), approved by the user on 2026-12-10.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/app/services/text_ops.rs`: the shared helper and its unit tests.
- `src/app/services/recent_files.rs:187`: `elide` uses the helper.
- `src/ui/start_page.rs:856`: `fit_row_label`'s `middle` uses the helper.
- `src/ui/dialogs/large_file.rs`: the name is shortened in File Too Large and
  in Loading File; possibly a builder split out for Loading File.
- `tests/ui_dialogs.rs`: the long-name entries in `app_data_dialogs`.
- `docs/pr/scenarios/`: a long-name scenario and its fixture.

## As built

- `text_ops.rs`: `shorten_middle(s, max_chars)` returns `s` unchanged when
  it has at most `max_chars` characters. Otherwise it returns exactly
  `max_chars` characters: the head, "…", and the tail, which gets the odd
  character so the extension survives. It is built on
  `elide_keeping(s, keep)`, which keeps `keep` characters around the "…".
  `fit_row_label` needs that form: it shortens one character at a time
  until the label fits its pixel width. Both count characters, never bytes.
  Unit tests: a short string is kept, a long one is cut to the limit with
  the extension kept, 300 × "é" is cut by characters, and `elide_keeping`
  at 0.
- `recent_files.rs`: `elide` is `shorten_middle(s, MAX_LABEL_CHARS)`.
  `start_page.rs`: `fit_row_label` uses `elide_keeping`. Both behave as
  before, and their tests are unchanged.
- `text_ops.rs` also has `shorten_middle_to_fit(s, fits)`. It returns `s`
  when `fits` accepts it. Otherwise it returns the longest
  `elide_keeping(s, keep)` that `fits` accepts, or "…" alone. Its unit
  test uses a fake width in which "W" is three times as wide: a short name
  is kept, wide characters are cut further, the longest fit is found, and
  multi-byte input is cut by characters.
- `large_file.rs`:
  - The name is shortened **by measured width, not by character count**.
    `fit_name` uses `shorten_middle_to_fit` with `label_width`, the measure
    the layout check uses: 2 pt larger, plus a margin on each side.
  - File Too Large: the quoted `"<name>"` must fit the 420 px message width
    on a line of its own, and the rest of the sentence wraps after it.
  - Loading File: the whole `Loading "<name>"...` line must fit 380 px.
  - The Loading File window has its own builder, `build_loading_dialog`,
    which returns the window without showing it.
    `load_to_buffer_with_progress` uses it.
  - *Review fix (ferrispad-3a):* the first version used character limits
    (40 and 28). A name of capitals or CJK characters still ran past both
    dialogs at those limits. See *Red run 2*.
- **The File Too Large message frame: 96 → 104 px** (window 450×290 →
  450×298, `main_flex` 420×260 → 420×268).
  - With the limit alone, the long-name entries still failed with Noto at
    +2 pt: `label's 5 line(s) need 104px at +2pt, widget has 96px inside
    its frame`.
  - A probe showed that the 96 px frame already overflowed for **ordinary**
    names. With Noto at +2 pt, 12, 18 and 25 character names
    (`server-1.log`, `access-2026-12.log`, …) all fail the same way.
    Example: `"\"server-1.log\" is 200.0 MB which exceeds the
    maximum\neditable…": label's 5 line(s) need 104px at +2pt, widget has
    96px inside its frame`.
  - Only a name short enough to keep the first sentence on one line (about
    6–8 characters, like `huge.log`) gives 4 lines. T0162's 96 px covered
    that case only.
  - The user approved the taller frame on 2026-12-10, through the
    orchestrator. With `huge.log` the message, the wording and the buttons
    are unchanged. The window is 8 px taller, with the extra space under
    the message.
- `dialogs-too-large.sh`: the comment on the View Read-Only click gives the
  button's new y range (125–155). The click at y 130 still hits it, as the
  montage's read-only viewer shot shows.
- New scenario `docs/pr/scenarios/dialogs-too-large-long-name.sh`. Its
  generated fixture has a 245-character name without spaces, over the
  editable limit.

### Red run (before the fix: the builder split and the test entries, no shortening)

`--test ui_dialogs`, `new_dialog_windows_build`. The light theme's lines,
with the names left out:

- Noto Sans:
  - `file too large, long name`:
    - label needs 1835px at +0pt, widget is 420px;
    - 2056px at +2pt;
    - label's 5 line(s) need 104px at +2pt, widget has 96px inside its
      frame.
  - `file too large, long name with spaces`: label's 9 line(s) need 174px
    at +0pt / 192px at +2pt, widget has 96px inside its frame.
  - `loading, long name`: label needs 1905px at +0pt / 2133px at +2pt,
    widget is 380px.
  - `loading, long name with spaces`: 1871px / 2099px, widget is 380px.
- DejaVu Sans:
  - `file too large, long name`: 1912px at +0pt / 2161px at +2pt, widget is
    420px.
  - `… with spaces`: 9 line(s) need 150px at +0pt, 10 line(s) need 187px at
    +2pt, widget has 96px.
  - `loading, long name`: 1985px / 2244px.
  - `loading, long name with spaces`: 1956px / 2215px.
- The `huge.log` entries passed in both runs.

### Red run 2 (review: wide names under the character limits)

New entries `file too large, wide name` / `CJK name` and `loading, wide
name` / `CJK name`. The names are `"W" × 251 + ".log"` and `"漢" × 80 +
".log"`. They ran against the 40/28 character limits, at commit b99021a,
light theme:

- Noto Sans:
  - File Too Large: wide 509px at +0pt / 586px at +2pt, CJK 546 / 623,
    widget is 420px.
  - Loading: wide 423 / 483, CJK 448 / 508, widget is 380px.
- DejaVu Sans:
  - File Too Large: wide 548 / 625, CJK 655 / 662.
  - Loading: wide 453 / 516, CJK 524 / 541.
- Only these entries failed.

Mutation check on the width fit: allowing 40 px more (`<= width + 40`)
fails the long, wide and CJK entries of both dialogs, in both fonts.

### Verification

- The full `cargo test --no-fail-fast` on a private Xvfb passes with Noto
  Sans and with the DejaVu-only fontconfig.
- `compare.sh --font 18`, origin/master vs branch, light and dark:
  - `dialogs-too-large-long-name.sh`: on master the name runs past the
    right edge. On the branch it is shortened with "…", the extension is
    kept, and the whole message and the four buttons are visible.
  - `dialogs-too-large.sh`: the same message and buttons, and the window
    8 px taller. The read-only viewer is identical.

## Notes

- Found by ferrispad-3a while reviewing T0162 (#334), 2026-12-10. The bug was
  already on master before T0162; T0162 only made the test able to see it.
- File names on Linux are at most 255 bytes (NAME_MAX). On Windows a name can
  be up to 255 UTF-16 units, so a 255-character name covers both.

## Review

ferrispad-3a requested changes at b99021a: a character limit did not bound
the width, so "W…W" and CJK names still overflowed both dialogs. Fixed in
a0f0c0b (the name is shortened until its measured width fits). 3a approved
the head bf81d2f: gates 973 passed, 5/5 mutants killed in both Noto and
DejaVu, CI 4/4 green.

## User verification

2026-12-10: the user approved the 104 px message frame (+8 px for ordinary
names) and verified the PR ("ok 338").
