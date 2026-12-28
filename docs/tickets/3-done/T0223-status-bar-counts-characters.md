---
id: T0223
title: The status bar counts characters, not bytes, in the column and the selection
status: done
created: 2026-12-20
severity: minor
area: ui
release: 1.0.0
depends-on: [T0222]
issue: 463
---

## Goal

The status bar's `Col` and its "N chars selected" count bytes of UTF-8, not
characters: at the end of the Arabic line "مرحبا بالعالم" (13 characters) it
shows `Col 26`, and a selection of one Arabic letter says "2 chars
selected" (found by the T0222 study on macOS, 2026-12-20). FLTK's buffer
positions are byte offsets, and `src/ui/status_bar.rs` subtracts them
(`col = pos - line_start + 1`, `chars = end - start`). Every non-ASCII
character is affected, not only right-to-left scripts: "café" ends at
`Col 6`, Greek, Cyrillic and Chinese are off by 2 or 3 per character.

The user's decision: this ships in 1.0.0 with the right-to-left work, in
its own PR (first planned inside the right-to-left PR, 2026-12-20).

## In scope

- `Col` counts characters from the line start (Unicode scalar values, as
  Notepad counts them; a tab counts 1; record the choice for combining
  marks and emoji, e.g. grapheme clusters, and why).
- "N chars selected" counts characters, and the multi-line count stays in
  lines.
- Counting reads only the current line (or the selection) through the
  buffer, never the whole text per update: the status bar updates on every
  loop iteration and short-circuits when nothing changed (0 % CPU idle),
  and a selection can be large (cap the count, e.g. "999,999+ chars",
  rather than read a 1 GiB selection; record the cap).
- Large-file modes (tail, chunk): the column is still per line.

## Out of scope

- Right-to-left layout itself (T0222's follow-up tickets).
- Byte offsets anywhere else (MCP, plugins' API): unchanged.

## How to test

### Regression test (red first)

A unit test on the status bar's text: a buffer with "café\n" and the
cursor at its end must say `Col 5`; "مرحبا بالعالم" at its end `Col 14`;
selecting "é" says "1 chars selected" (or the singular, if changed).
Today it says `Col 6`, `Col 26` and "2 chars selected": run it red first:

```bash
scripts/linux-container.sh -- nix develop -c cargo test status_bar
```

Then green, and `scripts/gates.sh` green. A screenshot of the status bar
on the T0222 fixture (`docs/pr/scenarios/fixtures/rtl-mixed.txt`), before
and after (new-pr compare.sh).

## Acceptance criteria

- [x] `Col` and the selection count characters on every script.
- [x] The new counting reads the line up to the cursor and the selection only;
      a huge selection's character count is capped. (`Ln` still counts the
      line breaks before the cursor, as before: see *Measurements*.)
- [x] Red test first, then gates green; before/after shots.

## Affected files

- `src/ui/status_bar.rs`
- `src/app/domain/document.rs`, `src/main.rs` (the text's version)
- `tests/zoom_wheel.rs` (the new argument)
- `tests/fltk_main_thread.rs` (five checks registered)
- `docs/pr/scenarios/status-bar-counts.sh` (the shots),
  `status-bar-typing.sh` (the page's recipe)

## Notes

- Tracking: its own issue, "Part of #446" (found while studying it).

## What was done (2026-12-27)

- `position_text(buf, pos, sel)` writes "Ln X, Col Y" and the selection's
  part, taken out of `StatusBar::update` so a test can call it on a buffer
  alone.
- `count_chars` counts the bytes that do not continue a UTF-8 character
  (`b & 0xC0 != 0x80`), read through the existing
  `text_range_bytes_no_leak` in 64 KiB pieces, so a very long line is
  never copied whole. `Col` uses it from the line's start to the cursor.
- The selection's count is capped at 999,999: past it the bar says
  "999999+ chars selected", plain digits as every other number in the bar.
  At most 4,000,000 bytes are read for it. The count of several lines
  stays in lines. "1 chars selected" keeps its wording.
- `Col` is exact, with no cap: compilers and JSON tools name a column in a
  long line, and the bar showed it before.
- **The position follows the text.** `update` recomputed the position only
  when the cursor's byte offset or the selection changed. That was enough
  for a byte count on one line; characters depend on the text. The
  document's modify callback now counts the edits next to the line endings
  (`TextFacts` in `src/app/domain/document.rs`), and the bar compares
  `Document::text_version()`, the document's id and that count: O(1), and
  one rule for another tab, typing, an undo, a reload, Reopen with Encoding
  and a plugin's rewrite. (The first version compared the buffer and its
  length: see *Review fixes*.)
- Tail and chunk modes need nothing: their buffer holds whole lines and the
  column is counted from the line's start in it.
- The segments' order and what is left out first (T0219, T0220, T0221) are
  unchanged.

### Code points, not grapheme clusters

`Col` and the selection count Unicode code points, as the ticket proposed.
A tab counts 1, a combining mark counts 1 ("cafe" + U+0301 ends at
`Col 6`), each code point of a joined emoji counts 1 (woman + joiner +
laptop is 3). Why: one rule on the bytes, with no table that changes with
each Unicode version and no dependency; it is what the ticket names as
Notepad's count; for precomposed text on every script it is what a
person counts. The cost: a cluster of several code points moves `Col` by
more than 1.

### Red tests

On the old arithmetic (run as unit tests; then moved, unchanged, to the
main-thread checks and prefixed `status_bar_`, because
`fltk_test_guard` allows no FLTK object in a unit test):

```
position_selection_counts_characters:
  left: "Ln 1, Col 6    2 chars selected"
 right: "Ln 1, Col 5    1 chars selected"
position_column_counts_characters: "café"
  left: "Ln 2, Col 6"
 right: "Ln 2, Col 5"
```

With characters counted but the old check for a change
(`status_bar_position_follows_the_text` in `tests/fltk_main_thread.rs`):

```
another tab
  left: "Ln 1, Col 6"
 right: "Ln 1, Col 5"
```

### Measurements

Median of 7, in ms, on one line of the given size with the cursor at its
end; i5-1240P, this crate at `opt-level=3`, other builds running, so only
the proportions mean something. `line_start` and `count_lines` are the
calls the bar already made at each cursor move; `count_chars` and
`selected_chars` are new.

| Line | `count_lines` | `line_start` | `count_chars` (Col) | `selected_chars` |
|---|---|---|---|---|
| 200 B, ASCII | 0.0005 | 0.010 | 0.0005 | 0.0006 |
| 1 MiB, ASCII | 2.1 | 41 | 0.72 | 0.72 |
| 10 MiB, ASCII | 13 | 400 | 6.8 | 2.5 |
| 100 MiB, ASCII | 112 | 5975 | 231 | 9.2 |
| 100 MiB, Arabic | 586 | 10555 | 480 | 14 |

The new count is under 10 % of `line_start` at every size. Nothing is
counted when nothing changed.

### How to test (as run)

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --lib --test fltk_main_thread -- status_bar' scripts/gates.sh
```

The five `status_bar_position_*` main-thread checks (11 scripts and cases
for `Col`, the selection, the cap at 999,999 and 1,000,000 characters of 1
to 4 bytes, the text changing under the same offset, nothing counted twice) and the bar's
existing unit tests pass. In the app: open
`docs/pr/scenarios/fixtures/rtl-mixed.txt`, click line 2, press End: the
bar says `Ln 2, Col 14`; press Home, Shift+Right: "1 chars selected".
Screenshots: `docs/pr/scenarios/status-bar-counts.sh` with `compare.sh`.

## Review fixes (2026-12-27, review of head 4a78031f)

1. **An undo left a stale `Col`.** "città" replaced by "cities", then
   Ctrl+Z: the two texts have the same length in bytes and the cursor the
   same offset, so comparing the buffer and its length saw no change. Red
   test, the undo case added to `status_bar_position_follows_the_text`:

   ```
   assertion `left == right` failed: an undo
     left: "Ln 1, Col 7"
    right: "Ln 1, Col 6"
   ```

   Fixed by the edit count above. The test now uses real documents and
   covers another tab, a replacement, an undo, a load (`load_text`, which
   Reload and Reopen with Encoding use) and a rewrite of the buffer, all
   between texts of 6 bytes.
2. **The page's end-to-end recipe** now starts from the start page's New
   File. It was run as written: `docs/pr/scenarios/status-bar-typing.sh`
   with `shoot.sh`, every step as expected.
3. **Nothing is counted again when nothing changed:**
   `status_bar_position_is_not_counted_again` changes the text without
   changing its version and checks that the bar keeps its position, also
   when the zoom or the path changes. With `pos_changed = true` it fails:
   `no change: left: "Ln 1, Col 6" right: "Ln 1, Col 7"`.

## Approved (2026-12-28)

The user approved the PR and its merge.
