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
- **The fix.** A page (`go_to_page`, which Prev and Next Page now use) and
  a range scroll to row 1 after their text is set. For one line, the
  viewer scrolls to the end and then asks FLTK to show the line's start:
  FLTK scrolls up to it, so it is the first in view however the lines
  before it wrap. Near the end of a page, the last windowful is shown.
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

- **Cost.** Go to Line with one line, click to drawn, went from 49 to
  152 ms (debug build, median of 7, the quieter of two runs on a busy
  machine, 1 MiB page of 90-byte lines): FLTK counts the wrapped rows to
  reach the line. A range costs about the same as before (13 and 17 ms).
- **Not highlighted.** The In scope says "highlighted as today for one
  line", but the viewer never highlighted a line. None was added.

## Notes

- Found while working on T0214 (PR #470); `master` has it too.
- In 1.0.0 by the user's decision of 2026-12-28.
