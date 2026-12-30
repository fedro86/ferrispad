---
id: T0244
title: The read-only viewer's Find lands on the match in a file that is not UTF-8
status: done
created: 2026-12-28
severity: moderate
area: viewer
release: 1.0.0
depends-on: []
issue: 511
---

## Goal

In the read-only viewer, Find on a file that is not UTF-8 (Latin-1, for example)
goes to the wrong place. The match is found in the file's bytes, but the page is
shown with every invalid byte replaced by U+FFFD, three bytes long, and the
position is not corrected for that. On a page with many such bytes, a search
for the text of row 20000 stops at row 16497.

## In scope

- Find Next and Find Previous put the cursor on the match, on any page, whatever
  invalid bytes come before it on the page.
- One rule turns an offset in the file into a position in the shown text. Both
  directions use it (today each has its own copy of the sum).
- A match that begins in one page and a page that begins inside a character.
- The match is in view also on a page of long wrapped lines: Find still scrolls by
  FLTK's estimated row count, which T0240 replaced for Go to Line. Reproduce it
  first; if it is so, use T0240's way.
- Find Previous and Find Next start from the match shown last, and skip none and
  find none twice (added in the review: it is the same two functions, which each
  had their own idea of where that match is).

## Out of scope

- Detecting or converting the file's encoding.
- Searching for text that has non-ASCII letters in a file that is not UTF-8.

## How to test

### Regression test (red first)

A test of the rule (offset in the file to position in the shown text) and a test
of the viewer: a page of Latin-1 lines with an accented letter each, Find for
the number of a late row.

- Before: the cursor is on an earlier row. After: it is at the match.

The rule: `a_match_is_where_the_shown_text_has_it`, in
`src/ui/dialogs/readonly_viewer.rs`. The viewer: `tests/viewer_go_to_line.rs`,
which runs the real window.

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --lib a_match_is' scripts/gates.sh
FERRISPAD_GATES_CMD='nix develop -c cargo test --test viewer_go_to_line' scripts/gates.sh
```

### By hand

1. `python3 -c "open('/tmp/latin1.txt','wb').write(b''.join(b'caf\\xe9 row %d\\n' % i for i in range(1,40001)))"`,
   then `truncate -s 2G /tmp/latin1.txt` (a sparse file, large enough for the
   viewer).
2. Open it, choose "View Read-Only", find `row 20000`. Expect that row in view,
   with the cursor on the match. (The cursor is drawn only when the text
   has the focus.)

## Acceptance criteria

- [x] Find Next and Find Previous land on the match in Latin-1 and in UTF-8 files.
- [x] A page is not decoded more often than today.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/ui/dialogs/readonly_viewer.rs` (`search`, `search_backward`)
- `tests/viewer_go_to_line.rs`
- `docs/pr/scenarios/viewer-find-not-utf8.sh`, `README.md`

## What was done

- **One rule.** `shown_position` turns a byte of the page into a position in
  the shown text: the line-number prefixes, the valid text, and three bytes
  for each sequence that is not UTF-8, as `String::from_utf8_lossy` replaces
  it. `show_match` uses it for both directions; the two copies of the sum are
  gone.
- **The page is decoded as often as before**, once for each time it is shown.
  The rule reads the bytes before the match once and builds no text. A match
  in view on the page shown no longer loads the page again.
- **The match in view.** Reproduced first: in log lines of 300 bytes, in plain
  UTF-8, Find left the match out of view. FLTK only estimates the number of
  rows far from the window. Find now goes to the match's line as Go to Line
  does since T0240. When the match is then on a whole row in view, nothing
  more is laid out.
- **Then one rule, `show_cursor_at`**, until the match is on a row in view and
  not cut by the window's edge: out of view, FLTK scrolls to it; on the cut
  last row, one row down.
  - A line longer than the window needs the first step. It can miss: FLTK goes
    to a row near the text's end by counting back from there, by an estimate.
    From nearer, the next scroll finds it.
  - FLTK's scroll often stops with the match on the cut row, and by itself it
    can stay there: where the last whole row breaks inside a word, FLTK counts
    no row to scroll. CI's font showed the cut row first. The review found that
    asking FLTK again does not leave it: 22 of 100 finds in one-line JSON
    records of 9 KB, at 14 points, and 25 of 100 at 33 points.
  - So a find can need three scrolls (one in the test does), and the loop stops
    at four. With two, the test fails.
- **The current match** is kept as the bytes it covers. Find Next searches after
  it and Find Previous before it. Before, only one position was kept, the
  match's end after Find Next and its start after Find Previous, and Find
  Previous always took it for the end: it skipped a match just before the
  current one, and Find Next then found the current one again.
- **Finds checked**, each for the whole row, on the final code: 700 in the JSON
  records, at seven font sizes from 12 to 96, and 825 at random places in lines
  of 5 bytes to 120 KB, at eleven sizes from 13 to 96: all in view. On the code
  before the review, 8 of 375 of the same random finds were on the cut row.
- **A changed place.** A match that was out of view now has its line at the
  top of the window, as after Go to Line. Before, FLTK put it at the top or
  at the bottom, by its estimate. A match in view still does not move, and one
  on the cut last row moves up by one row.
- **The red run**, on the code before the fix (the sum moved to one function,
  not changed); some of its lines:

  ```
  Latin-1: 37, not 45
  a page from inside a character: 22, not 26
  a character cut short: 20, not 21
  bytes in no character: 21, not 33

  Find "row 20000": the cursor is on "2│ caf�" in line 18462, not in line 20000
  @< "row 60000": the cursor is on "�� caf�" in line 55385, not in line 60000
  Find "{\"id\":1713,": line 1713 asked for, None to Some(1733) in view, the end not
  @< "{\"id\":5000,": line 5000 asked for, None to Some(4996) in view, the end not
  ```

- **The red run of the review's fixes**, on the code before them:

  ```
  Find "key0030": line 1 asked for, None to None in view, the end not
  Find "key0070": line 2 asked for, None to None in view, the end not
  @< "needle": the cursor is on "needle" in line 100, not in line 300
  @> "needle": the cursor is on "needle" in line 50, not in line 300
  ```

  The long records fail with CI's font too, and when only the check for a cut
  row is taken out.
- **Cost**, from the match found to the window drawn, without the search: the
  processor instructions of the same 12 finds at random places, average for one
  find, in millions. Counted, not timed, because other builds ran on the
  machine. Release build without LTO. "Before" is master:

  | Lines | before | now | |
  |---|---|---|---|
  | about 90 bytes | 403 | 377 | -7% |
  | 300 bytes | 416 | 369 | -11% |
  | 1000 bytes | 442 | 395 | -11% |
  | 10 KB | 960 | 1070 | +11% |
  | 100 KB | 3516 | 6725 | +91% |
  | one line of 3 MB | 8090 | 11123 | +37% |

  In very long lines Find is slower: FLTK wraps the whole line again for each
  scroll, and a match beyond the first windowful of its line needs one or two
  more. In lines of 100 KB a find took about 0.5 s before and 1 s now, on the
  busy machine. Go to Line to a page's last windowful also lays the text out
  once more, because Find uses it and then looks where the match is.

## Notes

- Found in the review of T0240 (PR #491), which changes the same file: start
  after it has landed.
- In 1.0.0 by the user's decision of 2026-12-28.

## Approved (2026-12-30)

The user approved the PR and its merge, with the choices the page marks:
a match out of view has its line at the top of the window.
