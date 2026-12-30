---
id: T0254
title: show_diff compares the same part when only a part of the file is open
status: done
created: 2026-12-29
severity: moderate
area: mcp
release: 1.0.0
depends-on: [T0241]
issue: 529
---

## Goal

When a tab holds only a part of a file (its tail, or some lines), the MCP tool `show_diff`
compares that part with the whole file on disk. Everything outside the part is shown as
added.

## In scope

- With only a part open, `show_diff` compares like with like, or says why it shows
  nothing. The answer to the client says which.
- The tab still holds the same part afterwards, and its mark of what it holds is right.
- The other MCP tools that read the open text and the file together follow the same rule.

## Out of scope

- A diff view for files too large to open whole.

## How to test

### Regression test (red first)

A test: a file of 100 lines, its last 10 open in a tab, one of them changed on disk, then
`show_diff`.

- Before: 90 lines are shown as added. After: one changed line, or a clear refusal.

`tests/mcp_show_diff_ui.rs` (the tool, on the real application) and the
`part_now` tests in `src/app/services/file_size.rs` (which part is found):

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --lib --test mcp_show_diff_ui -- part_now show_diff' scripts/gates.sh
```

### By hand

1. Open the tail of a log file, change its last line with another program.
2. Call `show_diff` from an MCP client. Expect that one line. The scenario
   `docs/pr/scenarios/mcp-show-diff-tail.sh` does both on a private display;
   the PR page has the same steps for a person.

## Acceptance criteria

- [x] A part from the middle and a tail; a file that got longer or shorter meanwhile.
- [x] A whole file behaves as before.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/mcp/tools.rs` (`tool_show_diff`, the new `show_part_diff`)
- `src/app/services/file_size.rs` (the new `part_now`)
- `src/app/controllers/file.rs` (`loaded_again`, the end of a Reload, now shared)
- `tests/mcp_show_diff_ui.rs`, `docs/pr/scenarios/mcp-show-diff-tail.sh`

## Notes

- Read in the code in the review of T0241 (PR #502): reproduce it first.
- In 1.0.0 by the user's decision of 2026-12-29.

## What puts the open text next to the file

| Call | With only a part open, before | Now |
|------|-------------------------------|-----|
| MCP `show_diff` | the part against the whole file on disk; then the tab was reloaded: the same line numbers, or as many last lines, which are other lines once the file moved | the part against the same part, which the tab then holds; or a refusal, and the tab stays as it is |
| MCP `preview_edit` | does not read the open text: the whole file on disk against the same text with the edit | unchanged |
| MCP `reload_file` | compares nothing: loads the same line numbers, or as many last lines, again, as Reload does | unchanged |
| MCP `get_buffer_content`, `get_active_file`, `get_selection` | the open text only, no file on disk | unchanged |
| Plugin `api:get_text()` with `api:read_file()` | what the plugin compares is its own: the first gives the part, the second the file, and nothing tells the plugin that the tab holds a part | out of scope, reported |
| Plugin `api:diff_text(old, new)` | compares two texts the plugin gives. The Git Diff plugin gives the whole committed file and the open text, so with a part open it shows the rest as removed | out of scope, reported |

## The red test (before the fix)

`tests/mcp_show_diff_ui.rs`, a file of 100 lines, its last 10 open, the last one changed on
disk:

```
assertion `left == right` failed: 92 changed rows, answer Ok({"path": ".../app.log", "shown": true})
  left: ["-line 100", "+line 001", "+line 002", ... "+line 090", "+line 100, changed"]
 right: ["-line 100", "+line 100, changed"]
```

## What was done

`part_now` finds the part in the file as it is now, from what T0209 and T0241 already keep:
where the part was, its SHA-256, its kind, the tab's text, and the file's size when it was
read.

- **The part starts at the byte it started at**, which must still be a line start. A tail goes
  on to the end of the file, so lines added to a log show as added and none of the tail's own
  lines is lost. A range ends where it did while its bytes are all there, else where as much
  of the file follows it as before (a line was added, removed or edited inside it).
- **It is shown when its bytes are all still there, or its lines show the place**: at each edge
  that is not the file's own there is an unchanged line that both texts hold once, with only
  unchanged lines between it and the edge. Had whole lines moved over the edge, that line
  would be further in, or there twice, unless lines equal to those near the edge came or went
  too (see *Known limits*).
- **Else nothing is shown**, the tab stays as it was, and the answer says why. This covers
  lines added or removed before the part, a file that is shorter than where the part started,
  a file replaced by another, and also an edit of the part's first line (or of a range's last
  line, when more of the file follows): with lines of one length it looks the same as a part
  that moved. A first version accepted that edit when the sizes and the line counts agreed; a
  random test found 213 wrong answers in 6,319, so that rule was removed.
- **With unsaved edits in the tab**, its lines are not the part's: one typed at the edge can
  be equal to the next line outside. So the part is then found only by its own bytes, still
  there.
- **After a diff the tab holds what was compared**, with its mark: a range with a line added
  in it is now `lines 41-51`. Reload would have read other lines.
- **Nothing is written to the file.** The diff has one button, Close: like a whole file's, it
  has no Accept. The tab is loaded when the diff is shown, and Close only closes it.
- **What is read:** the part, the byte before each of its edges and what it grew by, at most
  the editable limit. In a file of 8 GiB with a two-line tail that grew by one line, 36 bytes
  (`part_now_reads_the_part_of_a_huge_file_only`). A part that is now over the editable limit
  is refused.
- **The answer** has a `part` object, also with "no changes in this part of the file" (the
  rest may have changed; a whole file's stays "no changes") and with a refusal:
  `{"kind": "tail", "lines": 10, "start_byte": 810, "end_byte": 909}` or
  `{"kind": "lines", "first_line": 41, "last_line": 51, "start_byte": 360, "end_byte": 456}`;
  `end_byte` is not in the part. The tool's description says so, and that a part can be
  refused. A refusal recommends `reload_file`; with unsaved edits in the tab it says instead
  that `reload_file` would replace them.
  A whole file's answer has none and is what it was; the test compares it whole.
- **Lines that are not UTF-8**, a file that is gone, or a
  folder in its place: the error `Cannot read file: ...`, as for a whole file. The tab stays.
- **The diff's two sides say the part**: "Before (tail)", "After (lines 41-51)". A whole
  file's are "Before" and "After" as they were.

## Known limits

- When a diff is shown, unsaved edits in the tab are compared and then replaced by the file's
  text, as with a whole file.
- The bytes do not say which of two equal lines went. When a line at the part's edge has an
  equal one just outside, removing either leaves the same file: "no changes in this part of the file" can then be the
  answer for a line removed from the part.
- For the same reason, when equal lines are near an edge and some of them are added, removed or
  moved, a line from outside the part can be shown as one of its own.
- A range that was edited inside while the rest of the file also grew or shrank is refused: the
  file's size cannot say how much of the change is the range's.
- With several parts of one file open and not the whole file, the first in the tab bar is
  compared, as before. The answer says which.
- A range's line numbers are the ones it was opened with. When the lines before it changed in
  number but not in bytes, the numbers are off and nothing notices: counting them would mean
  reading the file up to the part.

## Review of PR #530 (at 66a65c6b)

The red tests, before the changes:

```
part_now_starts_at_a_line_start (20 lines, line 11 blank, the last 10 open, line 1 removed)
  left: Some(("\nline 013\n ... line 020\n", Tail { lines: 10 }))   right: None
show_diff_compares_the_part_that_is_open (the same, by the tool)
  changed rows: ["-line 012"]
part_now_is_not_told_by_unsaved_lines
  left: Some("u\nm2\nv\n")   right: None
part_now_does_not_need_the_line_after_a_range
  Err(InvalidData, "the lines asked for are not valid UTF-8")
part_now_never_takes_a_line_from_outside (now with blank and repeated lines)
  237 wrong
```

1. The part must start at a line start; nothing checked it.
2. The random test has blank and repeated lines. It found the same defect at the other edge:
   a range's end counted by size could fall one byte short of a line's own. That is checked too.
3. Unsaved edits: counting the lines the part had is not enough (with "x" typed, equal to the
   next line outside, and a line removed on disk, the outside line was still taken). The tab's
   lines are therefore used only while they are the part as it was read, and then their number
   is the part's. See *What was done*.
4. A line after the range that is not UTF-8, or is longer than the limit, no longer hides a
   range that lost a line.
5. The rule for a part with nothing in it and the limit check now have tests.
6. The bytes read are counted without the test's own read of `/proc`: 36.
7. The words of the tool's description and of the refusal.

## Second review of PR #530 (at ccf41382)

A range was first ended after as many lines as before, and by the file's size only when that
failed. With lines 3-6 open, and a new function put in that ends like the open one, the new
`}` was taken for the old. The red tests, before the change (the random test now also puts in
copies of lines the file has):

```
part_now_has_every_line_of_a_range_that_grew
  left:  Some(("fn a() {\n  new1();\n  new2();\n}\n", Lines { first: 3, last: 6 }))
  right: Some(("fn a() {\n  new1();\n  new2();\n}\nfn b() {\n  one();\n  two();\n}\n",
               Lines { first: 3, last: 10 }))
part_now_never_takes_a_line_from_outside
  1 wrong of 4,695 found
```

Counting the lines is out; a range that changed ends by the size only. Now 0 wrong of 4,625.
With a refusal in their place, these went too: a part that begins inside a line, an empty part,
and unsaved edits in a tail that is the whole file.

The answers that changed, all from a text to "cannot be told":

| Test | Case | Why it is right |
|---|---|---|
| `part_now_is_the_same_part_or_none` | a line inside the range edited, and the file grew after it | the size cannot say how much of the growth is the range's |
| `part_now_at_a_parts_edges` | lines 2-3 of `a b c`, `c` without a line end, then `c and more` (also with a line after it), or `c` and a new line `d` | the bytes are there but now end inside a line; the tail of the same file shows it all |
| `part_now_does_not_need_the_line_after_a_range` | none | the line after a range is never read |
| `part_now_starts_at_a_line_start`, `part_now_takes_any_part` | the part begins inside a line or a character | its lines are not whole: a session file can name one so, or an edit before the part took the line end before it (`l1\nab\n\ncd\n`, the last two lines open, to `l1\nabc\ncd\n`) |
| `part_now_of_an_empty_part` | a part with nothing in it, past the file's first byte | no bytes are found anywhere |
| `part_now_is_not_told_by_unsaved_lines` | a tail that is the whole file, unsaved edits, changed on disk | the tab's lines are not the part's |

**A range that reached the end of the file**, lines 2-4 of `a b c d`, when `e` is added there:
its own lines only, still named 2-4, "no changes in this part of the file": its bytes are all there. When one of its
lines changed too, it shows what a tail would, `b C d e`, named lines 2-5. When a line was also
added before it, it is refused.

Each rule was changed in turn, and a test fails each time.

| Changed | Caught by |
|---|---|
| once: always true | `part_now_is_not_told_by_a_line_that_is_there_twice`, `part_now_never_takes_a_line_from_outside` |
| once: counts the tab's text only | `part_now_is_not_told_by_a_line_that_is_there_twice`, `part_now_never_takes_a_line_from_outside` |
| once: counts the file's text only | `part_now_is_not_told_by_a_line_that_is_there_twice`, `part_now_never_takes_a_line_from_outside` |
| start: past the end not looked at | `part_now_is_the_same_part_or_none`, `part_now_never_takes_a_line_from_outside` |
| start: no line-start check | `part_now_starts_at_a_line_start`, `part_now_takes_any_part`, `part_now_never_takes_a_line_from_outside` |
| an empty part is intact | `part_now_of_an_empty_part` |
| bytes still there: not looked at | `part_now_is_the_same_part_or_none`, `part_now_at_a_parts_edges`, `part_now_is_not_told_by_unsaved_lines` |
| a tail ends where it did | `part_now_at_a_parts_edges`, `part_now_of_an_empty_part`, `part_now_is_the_same_part_or_none`, `part_now_reads_the_part_of_a_huge_file_only`, `part_now_never_takes_a_line_from_outside` |
| a range's end is not moved | `part_now_does_not_need_the_line_after_a_range`, `part_now_has_every_line_of_a_range_that_grew`, `part_now_is_the_same_part_or_none`, `part_now_at_a_parts_edges`, `part_now_never_takes_a_line_from_outside` |
| end: outside start..size | `part_now_is_the_same_part_or_none`, `part_now_takes_any_part` |
| end: no line-end check | `part_now_at_a_parts_edges`, `part_now_starts_at_a_line_start`, `part_now_never_takes_a_line_from_outside` |
| no limit | `part_now_does_not_need_the_line_after_a_range`, `part_now_reads_the_part_of_a_huge_file_only` |
| to_end: tails only | `part_now_at_a_parts_edges` |
| to_end: always | `part_now_is_the_same_part_or_none`, `part_now_never_takes_a_line_from_outside` |
| unsaved edits not looked at | `part_now_is_not_told_by_unsaved_lines` |
| lines not looked at | `part_now_of_an_empty_part`, `part_now_is_the_same_part_or_none`, `part_now_at_a_parts_edges`, `part_now_never_takes_a_line_from_outside` |
| a range with no lines | `part_now_at_a_parts_edges` |
| a range's name stays | `part_now_has_every_line_of_a_range_that_grew`, `part_now_does_not_need_the_line_after_a_range`, `part_now_at_a_parts_edges`, `part_now_is_the_same_part_or_none` |
| same_place: top edge not looked at | `part_now_of_an_empty_part`, `part_now_is_the_same_part_or_none`, `part_now_at_a_parts_edges`, `part_now_never_takes_a_line_from_outside` |
| same_place: bottom edge not looked at | `part_now_is_the_same_part_or_none`, `part_now_never_takes_a_line_from_outside` |

## Approved (2026-12-30)

The user approved the PR and its merge, with the choices the page marks.
