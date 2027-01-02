---
id: T0277
title: The status bar says how many characters are selected, in a short form
status: done
created: 2027-01-02
severity: minor
area: ui
release: 1.0.0
depends-on: [T0220, T0223]
issue: 571
---

## Goal

The user wants to see at a glance how many characters are selected, in a few letters, as in
Windows Notepad. Today the status bar says "39 chars selected" for a selection inside one
line, and only "3 lines selected", with no count of characters, for a longer one. One
character reads "1 chars selected".

## In scope

- Inside one line: `Ln 1, Col 40    39 chars`, and `1 char` for one.
- Over several lines, the characters come first and the lines stay:
  `Ln 3, Col 6    1234 chars, 3 lines`.
- Characters are counted as today (Unicode code points, T0223), a line ending as what it is
  in the document, and never more than `MAX_COUNTED_CHARS` (`999999+ chars`).
- A selection as large as the file, in a file near the size limit, costs no more than it
  does now, apart from the bounded count; the number is measured and recorded.
- In a narrow window the position and the count are still the last ones to be cut.

## Out of scope

- The count of the whole document ("39 of 1200 characters" in Notepad): it would have to
  read a file of up to 1.9 GB.
- The rest of the status bar.

## How to test

### Tests

The tests of `position_text` in `src/ui/status_bar.rs`: one character, several, accented
letters and emoji, a selection over several lines with LF and with CRLF, one over the
maximum. `tests/random_actions.rs` (`counted`) follows the new form.

### By hand

1. Select one letter, then a word, then three lines: `1 char`, `5 chars`, `N chars, 3 lines`.
2. Edit → Select All in a large file: the count shows at once, and FerrisPad stays fluid.
3. Make the window as narrow as it goes, with a selection: nothing overlaps or is cut.

## Acceptance criteria

- [x] The status bar shows the characters of every selection, also over several lines.
- [x] `1 char` in the singular; `999999+ chars` over the maximum.
- [x] Nothing overlaps or is cut at the smallest window size, light and dark, with shots.
- [x] The cost of a selection of a whole large file is measured before and after.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform (the checks of PR #573).

## Affected files

- `src/ui/status_bar.rs` (`selected_chars`, `position_text`)
- `tests/random_actions.rs` (`counted`)
- `docs/pr/scenarios/status-bar-selection.sh`, its line in the README, and the old words in the
  comments of `status-bar-counts.sh` and `status-bar-typing.sh`

## Notes

- Asked for by the user on 2027-01-02: "very compact, like xxx Char.", or as in Windows
  Notepad.

## What was done

`position_text` counts the characters of every selection with `selected_chars`, as it was
used for one line, and adds the lines when there are several: `39 chars`, `1 char`,
`1234 chars, 3 lines`, `999999+ chars, 20001 lines`. The order in which a narrow window
leaves things out did not change: the reading order, the encoding, the line ending and the
zoom go before the position and the count.

A line ending counts as its bytes in the document: 1 character for LF, 2 for CRLF. So the same
text counts more characters in a file with CRLF.

The text is made again only when the text, the cursor or the selection changes (T0223,
`status_bar_position_is_not_counted_again`). A large selection is counted once and not at
every event. After the review that test has a selection too. Without `self.last_selection = sel`
in `update` it fails:

```
assertion `left == right` failed: the same selection
  left: "Ln 1, Col 6    5 chars"
 right: "Ln 1, Col 7    6 chars"
```

The lines and the characters are counted in two passes. The characters stop after 4 MB, and
the lines need the whole selection, so one pass for both would not save anything worth it.

### The narrow window

Seen in the real app with `docs/pr/scenarios/status-bar-selection.sh`, light and dark, with the
editor's font at 16 and at 18: three lines selected at 1100, 700 and 500 px, and a whole file of
20,000 lines at 364 x 271, the smallest window. Nothing overlaps or is cut. The longest text seen
there is `Ln 2000001, Col 1    999999+ chars, 2000001 lines`, 49 characters, which ends at 345 px.
At 7 px for each character about 51 fit. Past that, the end of the line count is cut first.

With a whole large file selected, the smallest window has no room for the zoom any more:
`20001 lines selected` left room for `100%`, `999999+ chars, 20001 lines` does not.

### The cost

One count of a whole file selected, lines of 79 characters, in a release build without LTO.
Median of 7 runs for 100 MB and of 3 runs for 1900 MB, on the Linux host with other work going
on:

| File | Before | After | The characters alone |
|------|--------|-------|----------------------|
| 100 MB | 153 ms (150 to 158) | 142 ms (134 to 151) | 2.0 ms |
| 1900 MB | 2353 ms (2230 to 2377) | 2445 ms (2295 to 2725) | 2.0 ms |

The difference between before and after is noise: the characters cost 2 ms at most, whatever
the size of the file. The rest is the count of the lines, which was there before.

### The expected texts, before the change

`fltk_main_thread` and `random_actions`, with the new texts and the old code:

```
test status_bar_position_selection_counts_characters ... FAILED
  left: "Ln 1, Col 2    1 chars selected"
 right: "Ln 1, Col 2    1 char"
test status_bar_position_huge_selection_is_capped_and_the_column_is_exact ... FAILED
  left: "Ln 1, Col 1000000    999999 chars selected"
 right: "Ln 1, Col 1000000    999999 chars"
STATUS, seed 1: after action 10: "  run1/b.rs              Ln 2, Col 10    2 lines selected    100%    Unix (LF)    UTF-8    ", not "Ln 2, Col 10    20 chars, 2 lines"
```

## Approved (2027-01-02)

The user approved the PR and its merge.
