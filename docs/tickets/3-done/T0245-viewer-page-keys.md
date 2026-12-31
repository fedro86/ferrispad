---
id: T0245
title: Page Up, Page Down, Ctrl+Home and Ctrl+End turn the pages of the read-only viewer
status: done
created: 2026-12-28
severity: moderate
area: viewer
release: 1.0.0
depends-on: []
issue: 532
---

## Goal

The read-only viewer's buttons say "Previous page (Page Up)" and "Next page (Page
Down)", and the window has code for these keys and for Ctrl+Home and Ctrl+End.
None of them ever turns a page: the text has the focus and takes the keys first,
so they only move inside the page that is shown.

## In scope

- Page Down at the end of a page goes to the start of the next one; Page Up at
  the start of a page goes to the end of the previous one. Inside the page they
  scroll by a screen, as they do today.
- Ctrl+Home goes to the start of the file, Ctrl+End to its end.
- In the search field and the Go to Line field the keys stay the field's own.
- The tooltips say what the keys do.
- A digit typed in the text goes to the Go to Page field, with the focus
  (added after the first review: the text now has the focus at first).
- Enter in the three fields does what the field's button does, and gives the
  focus to the text (added after the second round).
- Next Page and Prev Page after a Go to Line range go on at the lines next to
  it, as Page Down and Page Up do (added after the second round).

## Out of scope

- The arrow keys at the edge of a page.
- The editor's own keys.

## How to test

### Regression test (red first)

A UI test with real key events on a file of three pages, the text focused:
Ctrl+End, Ctrl+Home, and Page Down until the page changes.

- Before: the page number never changes. After: it does.

The test is in `tests/viewer_go_to_line.rs`, which runs the real window
(`page_keys`, `page_keys_from_a_range`, `page_up_before_a_range`,
`page_buttons_from_a_range`, `enter_in_the_fields`, `held_keys`,
`keys_inside_a_page`, `a_digit_in_the_text`, `page_keys_in_the_fields`):

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test viewer_go_to_line' scripts/gates.sh
```

### By hand

1. Open a file of more than 1.9 GiB and choose "View Read-Only".
2. Press Page Down until the end of the page, then once more: expect the next
   page. Ctrl+End: the last line of the file. Ctrl+Home: the first.
   (Go to Line with a line near the page's end saves the many presses: a page
   is 1 MiB.)
3. Right after opening, type `2`: it is in the Go to Page field, which has the
   focus. Press Enter: page 2, and Page Down scrolls it.
4. Go to Line `100-200`, then Next Page: line 201 is at the top. The same
   range, then Prev Page: line 99 is on the last row.
5. Click in the search field, type a few letters, press Ctrl+Home and Page
   Down: expect only the field's cursor to move.

## Acceptance criteria

- [x] The four keys work with the focus on the text, as the tooltips say.
- [x] No line is skipped when a key turns the page.
- [x] Typing in the search field is unchanged.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/ui/dialogs/readonly_viewer.rs` (`window.handle`, the display's handler)
- `tests/viewer_go_to_line.rs`
- `docs/pr/scenarios/viewer-page-keys.sh`, `README.md`

## What was done

- **The cause.** FLTK gives a key to the widget with the focus first. The text's
  scrollbar takes Page Up, Page Down, Home and End, with Ctrl or without, so
  the window's handler never saw them. With the focus on a button it did, and
  then it turned the page from any place in it, over the lines not yet read.
- **The fix.** One rule, `page_key`, runs before FLTK's own handler of the text:
  - Page Down with the page's end in view shows the start of the next page,
    and Page Up with the page's start in view shows the end of the one before.
    In all other places FLTK scrolls by a screen, as before.
  - Ctrl+Home shows the first page's start and Ctrl+End the last page's end.
    Ctrl+End in the old code went to the last page's start.
- **After Go to Line with a range**, which shows only those lines, Page Down
  at their end goes on at the line after them, and Page Up at their start shows
  the line before them on the last row, with those above it. The next page would
  have skipped lines.
- **One press, one turn.** A key that the text had and did not use went up to
  the window, which gave it to the text again. The window now takes the keys
  only when the text does not have the focus.
- **A held key does its work once.** FLTK handles all the presses that have
  arrived before it draws. Ctrl+Home, Ctrl+End, Page Up at the file's start and
  Page Down at its end first look whether there is anything left to do, and
  then load and lay out nothing.
- **A key right after a new page, or after a scroll not drawn yet**: FLTK's rows
  and scrollbar are still the old ones, and the key could skip rows or a whole
  page, after a click on a button too. The first key after a page is loaded
  lays it out, unless it was drawn meanwhile. A page turns only when its edge
  is in view after the scroll that waits.
- **The focus.** The viewer now opens with the focus on the text. It was in the
  field of Go to Page, where Page Down did nothing. With the focus on a button,
  which a click on it gives, the window hands the four keys to the text. In the
  three fields they are the field's own, as before.
- **A digit typed in the text** goes to the Go to Page field and moves the focus
  there, so a page number can still be typed right after opening. It replaces
  what the field held. With Ctrl, Alt or Meta it does nothing. Decided
  after the first review.
- **Enter in a field** did not do what the button does. It now clicks it: Go to
  Page, Go to Line, or Find from the start of the file. The focus then goes to
  the text, so the page keys work at once.
- **The buttons after a range.** Next Page went to the page after the one where
  the range starts, over the lines between, and Prev Page to the page before it,
  or nowhere from page 1. They now take the way of Page Down and Page Up. From a
  whole page they do what they did.
  The red run of the tests for these two, on the code before:

  ```
  Next Page after 20000-20040: Page 2/3, not Page 1/3
  Next Page after 65530-65550: line 65551 asked for, Some(65537) to Some(65564) in view, the end not
  Prev Page before 20000: Lines 20000-20020, not Page 1/3
  Prev Page before 65540: Page 1/3, not Page 2/3
  2, Enter: Page 1/3, not Page 2/3
  Go to Line, Enter: line 5000 asked for, Some(1) to Some(7) in view, the end not
  Find, Enter: line 700 asked for, Some(1) to Some(7) in view, the end not
  ```

- **Page Up reaches the end of a page of very long lines too.** The Prev Page
  button opens a page with a line over 16 KB at its start, because its end was
  slow to find (T0240). A key that did so would skip the page, so it goes to the
  end by the cursor, as Find does (T0244). The button is unchanged.
- **The tooltips**: "Previous page (Page Up at the start of a page)", "Ctrl+Home:
  start of the file", and the same for the next page and the end.
- **The red run**, the final test on the code before the fix, in part:

  ```
  short lines: Ctrl+End: Page 1/3, not Page 3/3
  short lines: Page Down in Page 1/3: from (1637700, 1638409) to (1637700, 1638409)
  short lines: Page Down: Page 1/3, not Page 2/3
  Ctrl+End, nothing clicked: Page 1/3, not Page 3/3
  Page Down from a range: Lines 20000-20040, not Page 1/3
  Page Up from a range: Lines 20000-20040, not Page 1/3
  Page Down from a button: Page 2/3, not Page 1/3
  Page Up, 60 KB a line: Page 2/2, not Page 1/2
  ```

  The check of the fields was green before the fix too: nothing changes there.
- **No line skipped**: the test reads on with Page Down over the page's edge and
  back, and checks that each view begins where the one before ended or
  above, in lines of 16 bytes, 300 bytes and 10 KB.
- **The test waits for the first draw.** One gates run on a very busy machine
  (load near 30) failed in a Find step of T0244: the test's steps had begun
  before the window was drawn for the first time. When the
  steps begin at once it fails the same way on the code before this ticket
  too. `drive` now waits for that draw, however long it takes (it fails after 5
  minutes without one). A panic in the steps closes the window and fails the
  test at once: before, FLTK's callback swallowed it and the test hung. With a
  panic put in on purpose it failed in 0.65 s, with that panic's message.
- **The red run of the review's fixes**, on the code before them:

  ```
  Page Up in a short page, the text: Page 2/3, not Page 3/3
  Page Up in a short page: line 131073 asked for, Some(131045) to Some(131072) in view, the end too
  Ctrl+End (changes, layouts): (1, 3) for a press, (20, 22) for 20, (20, 21) for 20 already there
  Page Down at the file's end: (0, 21) for 20
  Ctrl+Home (changes, layouts): (1, 2) for a press, (20, 21) for 20, (20, 21) for 20 already there
  Page Up at the file's start: (0, 21) for 20
  2: "" in the field, its focus false
  ```

  In the review's own count, 60 presses of Ctrl+End in lines of 100 KB took
  47.6 s (debug build).
- **What the tests catch.** 18 faults were put in the code one at a time. The
  test fails for 15 of them: Home or End taken without Ctrl, a cut last row taken for
  one in view, no layout after a page is loaded, the first line before or after
  a range off by one, no check at the file's start or end, and others. A panic in
  a callback, which fltk-rs catches, now fails the test too. The other three
  change nothing a user can see:
  - the window also gives plain Home and End to the text. FLTK already offers a
    key that no widget used to the text's scrollbar;
  - the window gives the text a key it had already seen. This was the defect
    above. Now `page_key` never changes the page and leaves the key unused, so
    a second call does nothing. The check stays: one press, one call;
  - the text is laid out at each page's edge, also when no scroll waits. It is
    one layout more, with the same result.
- **Cost** of a page turn, from the key or the click to the window drawn: the
  median of 3 (one run for the 3 MB line), in ms, with about 30 ms of the test's
  own waiting in each. Release build without LTO, on a busy machine (load about
  10), so rough. The buttons' own code did not change:

  | Lines | Next Page button | Page Down | Prev Page button | Page Up | 60 × Ctrl+End | 60 × Ctrl+Home |
  |---|---|---|---|---|---|---|
  | 90 bytes | 46 | 45 | 65 | 66 | 57 | 56 |
  | 300 bytes | 40 | 32 | 64 | 57 | 47 | 43 |
  | 1000 bytes | 44 | 36 | 60 | 64 | 57 | 52 |
  | 10 KB | 93 | 52 | 122 | 135 | 138 | 106 |
  | 100 KB | 398 | 332 | 417 (start) | 873 | 956 | 630 |
  | one line of 3 MB | 876 | 858 | 915 (start) | 5885 | 2701 | 972 |

  "Start" is a page that the button opens at its start. The last two columns are
  60 presses at once, from another page: one page load, and nothing for the
  presses after it. In a file of one line of several MB, Page Up still takes
  seconds, because FLTK wraps the line again for each layout.

## Notes

- Found in the review of T0240 (PR #491), which changes the same file: start
  after it has landed.
- In 1.0.0 by the user's decision of 2026-12-28.

## Approved (2026-12-31)

The user approved the PR and its merge, with the choices the page marks.
