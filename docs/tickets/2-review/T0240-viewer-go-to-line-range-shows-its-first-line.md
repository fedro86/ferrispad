---
id: T0240
title: The viewer's Go to Line shows the first line of a range
status: review
created: 2026-12-28
severity: minor
area: ui
release: 1.0.0
depends-on: [T0214]
issue: 489
---

## Goal

In the read-only viewer of large files, Go to Line with a range such as
20000-20040 loads those lines but keeps the scroll position the last page had,
so the window opens at line 20018, for example. The user does not see the line
asked for.

## In scope

- After Go to Line, with one line or a range, the first line asked for is in
  view: at the top for a range, highlighted as today for one line.
- The same after Page Up and Page Down, if they keep an old position too.
  (Since the review: Prev Page shows the end of the page before.)

## Out of scope

- Selecting the lines of the range.

## How to test

### Regression test (red first)

`tests/viewer_go_to_line.rs` runs the real viewer window with its modal loop
and reads the line numbers in view. (It is an integration test, not one in
`readonly_viewer.rs`: FLTK needs its windows on one thread.)

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test viewer_go_to_line' scripts/gates.sh
```

- Before: the first line in view is not the range's first. After: it is.

### By hand

1. Open a file large enough for the viewer, scroll a little, Go to Line,
   `20000-20040`. Expect line 20000 at the top.
2. Go to Line, `20000`. Expect line 20000 at the top.
3. Scroll, then Next Page. Expect the page's first line at the top.
4. Prev Page. Expect the last lines of the page before.

## Acceptance criteria

- [x] The first line asked for is in view after every Go to Line.
- [x] The regression test failed before the fix, for the bug's reason.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/ui/dialogs/readonly_viewer.rs`
- `tests/viewer_go_to_line.rs`
- `docs/pr/scenarios/viewer-go-to-line.sh`, `viewer-pages.sh` (a comment),
  `README.md`

## What was done

- **The cause.** FLTK's text display keeps the row it was scrolled to as a
  hint, and applies it to the new text at the next draw. Nothing told it
  to go back to the top, so a page or a range opened at the old row.
- **A second cause, for one line.** `go_to_line` only loaded the page
  holding the line: it never went to the line itself.
- **The fix.** `show_text` now takes what the new text shows first
  (`View`): its start, its end, a line, or the old row (Find).
- **One line, exactly.** In a wrapped text over 16 KB FLTK only estimates
  the number of a row, and estimates it again at each draw, so a line
  cannot be reached by its row. In an unwrapped text a row is a line. So the
  viewer scrolls to the line in an unwrapped text of blank lines, puts the
  page in its place, and wraps it: FLTK keeps the first character. The
  layouts on the way are drawn on a 1x1 offscreen, never on the window.
- **Less than a windowful left** in the page after the line: the page's
  last windowful is shown, with the line in it.
- **A first version was wrong** (the review of PR #491, B1): it scrolled to
  the end and asked FLTK to show the line, which rests on the estimate. On
  300-byte log lines, Go to Line 1713 showed lines 1741-1746.
- **Prev Page shows the end of the page before**, so that reading
  backwards goes on just above (asked in the review; the ticket asked for
  the top). For the user to confirm.
- **Go to Line past the end** of a file of an exact multiple of 1 MiB did
  nothing. It now shows the last line, as in other files.
- **Find is unchanged.** It loads its page without the scroll to row 1, so
  a match already in view does not move.
- **The red run**, on the code before the fix (a window shows about 21
  lines of the fixture):

  ```
  a range: line 20000 asked for, (20020, 20040) in view
  a range after a range: line 300 asked for, (308, 328) in view
  one line: line 20000 asked for, (13445, 13465) in view
  one line: line 20003 asked for, (13445, 13465) in view
  one line: line 777 asked for, (1, 21) in view
  one line: line 39998 asked for, (26889, 26909) in view
  one line: line 40000 asked for, (26889, 26909) in view
  the next page: line 13445 asked for, (13819, 13839) in view
  the page before: line 1 asked for, (375, 396) in view
  ```

- **The second red run**, on the first version (some of its lines; "None"
  is a top row inside a line):

  ```
  300 bytes a line: line 1632 asked for, None to Some(1611) in view
  300 bytes a line, drawn again: line 1632 asked for, None to Some(1638) in view
  300 bytes a line: line 4897 asked for, None to Some(4925) in view
  300 bytes a line, Prev Page: line 6530 asked for, Some(3264) to Some(3271) in view
  1000 bytes a line: line 513 asked for, None to Some(503) in view
  after a 900 KB line: line 500 asked for, None to Some(505) in view
  after a 900 KB line: line 1 asked for, None to None in view
  past the end of whole pages: line 131072 asked for, Some(1) to Some(28) in view
  ```

- **Cost**, click to drawn, release build, in the middle of a page. The
  lowest median of 7 over 2 to 4 runs, on a busy machine (load 4 to 20), so
  rough:

  | | master | first version | now |
  |---|---|---|---|
  | Go to Line, 90-byte lines | 18 ms | 67 ms | 39 ms |
  | Go to Line, 300-byte lines | 12 ms | 53 ms | 32 ms |
  | Go to Line, 1000-byte lines | 15 ms | 55 ms | 43 ms |
  | Go to Line, 100 KB lines | 299 ms | 375 ms | 768 ms |
  | Prev Page, 90-byte lines | 14 ms | 16 ms | 40 ms |

- **Not highlighted.** The In scope says "highlighted as today for one
  line", but the viewer never highlighted a line. None was added.

## Notes

- Found while working on T0214 (PR #470); `master` has it too.
- In 1.0.0 by the user's decision of 2026-12-28.
