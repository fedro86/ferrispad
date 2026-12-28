---
id: T0214
title: A viewer page and a popup cost what they show, not the size of the file or message
status: done          # todo | review | done
created: 2026-12-17
severity: minor         # severe | moderate | minor   (for audit-derived tickets)
area: robustness        # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: []          # other ticket IDs that must land first
issue: 465              # GitHub issue number, filled when work starts
---

## Goal

Two places do work in proportion to the whole input, though they show
only a small part of it.

1. **The read-only viewer** (`src/ui/dialogs/readonly_viewer.rs`):
   - `page_lines` counts every `\n` before the page, one byte at a time
     (`iter().filter`). It does this at every page turn, so page N of a
     10 GiB file scans up to 10 GiB.
   - In a file with few or no newlines, the backward search
     (`rposition`) and the forward search (`position`) for the page's
     whole lines can each scan the whole file.
   - `find_line_offset` (Go to line, Open Lines' range) also scans byte
     by byte.
2. **The themed popup** (`popup_message_lines`, `wrap_lines` in
   `src/ui/dialogs/mod.rs`):
   - it shows at most `POPUP_MAX_LINES` lines;
   - but it cuts the message at `left × width` characters, as if every
     character were 1 px wide. A real character is 7 to 14 px wide, so
     `wrap_lines` builds about 170 lines to keep 24;
   - `wrap_lines` rebuilds the line (`format!`) and measures it again for
     every word, so a long line costs its length squared;
   - ferrispad-a0 measured 373 ms for 4 paragraphs of 10 k characters,
     and 861 ms for 1 MB of CJK text (T0212 review). Such messages come
     only from FerrisPad's own errors, but they freeze the UI.

## In scope

- **The viewer's line searches use `memchr`** (`memchr_iter` to count,
  `memrchr` / `memchr` to find the line ends). The crate is already in
  `Cargo.lock` through other dependencies. Add it as a direct dependency
  at the locked version, and check that `Cargo.lock` gains no package.
- **Pure functions over `&[u8]`.** Move `page_lines` and
  `find_line_offset` out of the dialog, so a test can check them without
  a window.
- **Count from the page before.** If one page turn still costs a scan
  from byte 0 after `memchr`, keep the line number of the current page,
  and count from there when the next page is next to it. Do this only
  if the measurement below shows it is needed.
- **`wrap_lines` takes a line limit**, and `popup_message_lines` passes
  the lines left. It stops as soon as it has them, so the `room` cut
  goes away or becomes only a guard.
- **Measure a growing line incrementally**, if the limit alone does not
  bring the 1 MB case under 20 ms. Example: keep the width measured so
  far, and measure only the new word.

## Out of scope

- The look of the popup, or its wrapping rules: T0212's tests stay as
  they are.
- An index of line offsets kept between viewer sessions. That would be
  a cache on disk, against the 0% CPU idle and memory constraints.

## How to test

### Regression tests

```bash
nix develop -c cargo test popup_message_lines   # Linux host
nix develop -c cargo test viewer_lines
```

- `popup_message_lines_measures_only_what_it_shows` (red first): count
  the `measure` calls with a `Cell<usize>` on a 1 MB message of one
  paragraph. Before the fix: thousands of calls. After: a bound that
  follows `POPUP_MAX_LINES`, written in the test with its reason.
- `viewer_lines_match_the_byte_by_byte_count`: the new functions give
  the same results as the old byte-by-byte code (kept in the test as the
  reference). Run it on:
  - files with no newline, only newlines, CRLF;
  - a page boundary on a `\n`;
  - the last byte;
  - an empty file.
- T0210's viewer tests and T0212's popup tests stay green unchanged.

### Measurement (recorded in the ticket, before and after)

1. `head -c 4G /dev/zero | tr '\0' 'a' > /tmp/one-line.txt` (no
   newline), and a 4 GiB file of short lines.
2. Run a release build with a throwaway config (a person at the
   keyboard). Open each file and choose View read-only. Then:
   - press End, which jumps to the last page;
   - press Page Up a few times.
3. Time each page turn, before and after. The target: a page turn
   anywhere in the file stays under 100 ms.

## Acceptance criteria

- [x] A popup with a 1 MB message opens in well under 100 ms; the
      `measure` count test passes, and it failed before.
- [ ] A viewer page turn on a 4 GiB file is under 100 ms at any page,
      with and without newlines (timings recorded here). **Met with
      newlines (about 30 ms, drawn); not met without:** the search is gone,
      but FLTK takes 0.7 to 0.9 s to wrap a page that is one line of 1 MiB.
      A jump to a far page still counts the lines up to it (0.5 s for
      4 GiB). See *What was done*.
- [x] The viewer's lines, spans and labels are unchanged
      (`viewer_lines_match_the_byte_by_byte_count`).
- [x] `Cargo.lock` gains no new package.
- [x] The gates are green (1317 passed, 0 failed, 5 ignored, at 4c64f18).

## Affected files

- `src/ui/dialogs/readonly_viewer.rs`: `page_lines`, `find_line_offset`,
  `select_lines`.
- `src/ui/dialogs/mod.rs`: `wrap_lines`, `popup_message_lines`.
- `Cargo.toml`: `memchr`, as a direct dependency.

## Notes

- Origin: ferrispad-a0's reviews of T0210 (the `page_lines` scan) and
  T0212 (nit 1, the wrap cost).
- Nothing here runs when idle: both are user actions.

## What was done (2026-12-27)

Branch `ticket/T0214` from `master` 463c7bff, issue #465.

### The viewer

- `src/app/services/viewer_lines.rs`, new: pure functions over `&[u8]`
  with `memchr`: `line_at`, `last_line`, `whole_lines` (the old
  `page_lines`, in its three parts) and `line_offset` (the old
  `find_line_offset`). A module of its own, so `file_size.rs`, which other
  tickets edit now, is not touched.
- **Counted from the page before.** With `memchr` alone, a scan of 4 GiB
  still takes about 0.3 s, so `line_at` counts from the page shown (or
  from the file's start when that is nearer). No new state: the first byte
  shown and its line number were already kept.
- **The whole lines are searched at Open, not at every page.** Only Open
  needs them, and in a file without newlines that search is the whole
  file.
- **Go to Line** with a range searches its last line from its first one,
  not from the file's start again. The arithmetic saturates: a range up to
  the largest number overflowed before, and panicked (see
  *Review*).
- **The text is replaced unwrapped, then wrapped once** (`show_text`).
  This is not in the scope list: the measurement showed it. With the
  search gone, a page turn still took 250 to 400 ms, because FLTK wraps
  the old and the new page to count their lines whenever a wrapped text is
  replaced. The page functions now take the display, not its buffer. The
  text, the wrap, the scroll position and the scrollbar stay as they were.

### The popup

- `wrap_first_lines(text, width, max_lines, measure)` stops at
  `max_lines`; `popup_message_lines` passes the lines left. `wrap_lines`
  is the same without a limit, so its callers and tests do not change.
- `fitting_prefix` measures 64 characters first and doubles them while
  they fit, then bisects: a long word is never measured whole.
- The `room` cut stays, as a guard only: text that takes no width, or a
  run of spaces, has no line to stop at.
- The incremental width was not needed: a line's length is bounded by the
  popup's width.

### The red test

`popup_message_lines_measures_only_what_it_shows`, run on master's code:

```
words: 3687 measures, at most 1296 expected
```

The bound is one measure for each character the popup can show: 24 lines x
54 characters.

`viewer_lines_match_the_byte_by_byte_count` compares the new functions
with the old code, kept in the test, over every range of nine samples (no
newline, only newlines, CRLF, an empty file, not UTF-8), counting from
every byte. It is a guard: the old results were right, only slow. T0210's
and T0212's tests pass with their bodies unchanged; the viewer's tests got
a small `page_lines` helper built from the new functions.

### Measurements

Release build, i5-1240P (16 threads), 31 GiB of RAM, on a private Xvfb.
Other builds ran on the machine at the same time: load average 9 to 14
before, 9 to 12 after, so the numbers are rough. A temporary check (not
committed) built the real viewer window and called what the buttons and
keys call; each file was in the page cache. "Drawn" includes the redraw.

| 4 GiB of 32-byte lines | before, drawn | after, drawn |
|---|---|---|
| Open on page 1 | 387 ms | 56 ms |
| Page Down, page 2 | 361 ms | 42 ms |
| Page Up near the end | 2135 to 2522 ms | 32 to 35 ms |
| Page Down in the middle | 1479 ms | 29 ms |
| Go to Page, middle | 1415 ms | 204 ms |
| Ctrl+End from page 2 | 2827 ms | 488 ms |
| Go to Line 100000000 | 7078 ms | 917 ms |

| 4 GiB without a newline | before, drawn | after, search and text | after, drawn |
|---|---|---|---|
| Open on page 1 | 6167 ms | 227 ms | 477 ms |
| Page Down, page 2 | 5084 ms | 218 ms | 673 ms |
| Page Up near the end | 7910 to 13458 ms | 219 to 250 ms | 682 to 871 ms |
| Ctrl+End from page 2 | 12434 ms | 594 ms | 1031 ms |
| The Open button's search | 0 ms (at every page) | 293 ms | |

What is left without newlines is FLTK's own: it wraps a line of 1 MiB
again at each layout. A 64 MiB file of one line costs the same.

| Popup (best of 3) | before | after |
|---|---|---|
| Large File Warning, long name | 2.0 ms | 0.7 ms |
| 4 paragraphs of 10 k characters | 95 ms | 11 ms |
| 1 MB of words | 99 ms | 11 ms |
| 1 MB of one-letter words | 238 ms | 26 ms |
| 1 MB of CJK | 1792 ms | 3 ms |
| 1 MB, one Latin word | 684 ms | 4 ms |

### The look

The label's text was compared before and after for 15 messages, with the
real font: the same for 13. The two that differ are 1 MB of Arabic and
1 MB of joined emoji, each without a single space. There a letter's width
depends on the next one, so where a break falls depends on which lengths
the bisection tries. Every line still fits. A word of up to 64 characters
is measured at the same lengths as before.

Shots, master 463c7bff and fa2c31e, light and dark
(`docs/pr/scenarios/viewer-pages.sh`, `popup-long-name.sh`): every popup is
identical pixel by pixel. So is the viewer, except three light shots, which
differ by at most 76 faint pixels (10 levels of 255) inside the Prev Page
and Next Page buttons just clicked; two runs of the same build differ there
too.

### Limits

- A page of one 1 MiB line takes 0.7 to 0.9 s to draw (above).
- A jump counts the lines between the page shown, or the file's start, and
  the target.
- If another program rewrites the file while the viewer shows it, the line
  numbers follow the count so far, not a new count from the start.

### Review of #470, at a6188b36 (2026-12-27)

The code was found correct; tests were missing. Added:

- **The overflow in Go to Line** (blocking).
  `the_viewers_lines_up_to_the_largest_number_end_at_the_last_line`:
  `select_lines(first, usize::MAX)` from lines 1, 2 and 3 of a 3-line file
  returns line 3 and a span that ends at the file's end. On master, Go to
  Line `2-18446744073709551615` panicked. The test's red run on master's
  viewer:

  ```
  debug:   readonly_viewer.rs:219:48: attempt to add with overflow
  release: left: Some(1), right: Some(3)
  ```

  Line 1 is needed: from line 2 on, a plain `+ 2` does not overflow
  (`usize::MAX - 2 + 2`), so only the case from line 1 catches it.
- **The line numbers of a page turn.**
  `the_viewers_pages_count_their_lines_from_any_page` turns the pages of a
  real `ViewerState`, forward, back, far and after a range, and compares
  the lines with a count from the file's start. For this, the part of
  `load_current_page` without widgets is now `select_current_page`; what it
  does is the same.
- **The test helper `viewer_at`** calls `select_current_page` too, so it
  holds the bare page as the buttons do.
  `the_viewers_open_refuses_lines_longer_than_the_editor_takes` also checks
  the size its message names: the whole line's, not the page's.
- **The wrap around 64 characters.**
  `wrap_lines_fills_a_line_around_the_first_probe`: lines that hold 63, 64
  and 65 characters, for words just under, at and over them.

Each was checked with a mutant, which failed the test named:

| Mutant | Fails |
|---|---|
| `current_end_line` as the known line | `the_viewers_pages_count_their_lines_from_any_page` |
| Open without `whole_lines` | `the_viewers_open_refuses_lines_longer_than_the_editor_takes` |
| a plain `+ 2` in `select_lines`, debug and release | `the_viewers_lines_up_to_the_largest_number_end_at_the_last_line` |
| `fitting_prefix`'s upper bound one lower, or its lower bound one higher | `wrap_lines_fills_a_line_around_the_first_probe` |

## Approved (2026-12-28)

The user approved the PR and its merge, with the one criterion that is met
only in part (a page that is one line of 1 MiB).
