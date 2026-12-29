---
id: T0244
title: The read-only viewer's Find lands on the match in a file that is not UTF-8
status: review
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
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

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
  does since T0240, then on to the match when the line is longer than the
  window: FLTK counts every row of a line in view.
- **A second scroll, sometimes.** FLTK goes to a row near the text's end by
  counting back from there, and it only estimates the lines after a very long
  one. The first scroll can miss, and the next, from nearer, finds the match.
  In 48 finds in lines of 750 KB, 3 checks failed without it, none with it.
- **A row cut by the window's edge is not in view.** CI found it, with its own
  font: the first scroll left the match on the last row, cut (`Find "needle
  three": line 1 asked for, None to None in view`), and the check took that
  for in view. It now asks for the whole row. A first correction, which
  numbered the first row anew, rested on a wrong reading of the failure and is
  gone. Reproduced with CI's font, DejaVu Sans Mono, at 14 points; with the
  right check, 120 of 120 finds near the end of a long line are in view, at
  six font sizes.
- **A changed place.** A match that was out of view now has its line at the
  top of the window, as after Go to Line. Before, FLTK put it at the top or
  at the bottom, by its estimate. A match in view still does not move.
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

- **Cost**, from the match found to the window drawn, without the search.
  Release build without LTO, both codes in one binary, matches at random
  places, on a machine with other work. "Before" has the new position with
  the old scroll, so it shows the scroll alone. "Failed" counts the checks
  that the match is in view, two to four for each find:

  | Lines | finds | median before | median now | failed before | now |
  |---|---|---|---|---|---|
  | Latin-1, 24 bytes | 24 | 49 ms | 55 ms | 0 | 0 |
  | about 90 bytes | 24 | 39 ms | 42 ms | 22 | 0 |
  | 300 bytes | 24 | 41 ms | 45 ms | 25 | 0 |
  | 1000 bytes | 24 | 45 ms | 50 ms | 24 | 0 |
  | 10 KB | 24 | 117 ms | 122 ms | 45 | 0 |
  | 100 KB | 8 | 439 ms | 840 ms | 10 | 0 |
  | one line of 3 MB | 3 | 770 ms | 1188 ms | 0 | 0 |
  | one line of 750 KB, then log lines | 24 | 341 ms | 583 ms | 16 | 0 |

## Notes

- Found in the review of T0240 (PR #491), which changes the same file: start
  after it has landed.
- In 1.0.0 by the user's decision of 2026-12-28.
