---
id: T0254
title: show_diff compares the same part when only a part of the file is open
status: review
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
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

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

- **The part starts at the byte it started at.** A tail goes on to the end of the file, so
  lines added to a log show as added and none of the tail's own lines is lost. A range ends
  after as many lines as before, or where as much of the file follows it as before (a line
  was added or removed inside it).
- **It is shown only when the place is certain.** Either the part's bytes are all still
  there, or at each edge that is not the file's own start or end there is an unchanged line
  that both texts hold once, with only unchanged lines between it and the edge. Had lines
  moved over the edge, that line would be further in, or there twice.
- **Else nothing is shown**, the tab stays as it was, and the answer says why. This covers
  lines added or removed before the part, a file that is shorter than where the part started,
  a file replaced by another, and also an edit of the part's first line (or of a range's last
  line, when more of the file follows): with lines of one length it looks the same as a part
  that moved. A first version accepted that edit when the sizes and the line counts agreed. A
  random test (20,000 changes of one to three lines) found 213 wrong answers in 6,319, so that
  rule was removed; the test stays and finds none now.
- **After a diff the tab holds what was compared**, with its mark: a range with a line added
  in it is now `lines 41-51`. Reload would have read other lines.
- **Nothing is written to the file.** The diff has one button, Close: like a whole file's, it
  has no Accept. The tab is loaded when the diff is shown, and Close only closes it.
- **What is read:** the part, the byte before it and what a tail grew by; for a range at most
  the editable limit from its start. In a file of 8 GiB with a two-line tail, 132 bytes
  (`part_now_reads_the_part_of_a_huge_file_only`). A part that is now over the editable limit
  is refused.
- **The answer** has a `part` object, also with "no changes" and with a refusal:
  `{"kind": "tail", "lines": 10, "start_byte": 810, "end_byte": 909}` or
  `{"kind": "lines", "first_line": 41, "last_line": 51, "start_byte": 360, "end_byte": 456}`.
  A whole file's answer has none and is what it was; the test compares it whole.
- **Lines that are not UTF-8** (a character cut at the edge too), a file that is gone, or a
  folder in its place: the error `Cannot read file: ...`, as for a whole file. The tab stays.
- **The diff's two sides say the part**: "Before (tail)", "After (lines 41-51)". A whole
  file's are "Before" and "After" as they were.

## Known limits

- Unsaved edits in the tab are compared and then replaced by the file's text, as with a whole
  file.
- With several parts of one file open and not the whole file, the first in the tab bar is
  compared, as before. The answer says which.
- A range's line numbers are the ones it was opened with. When the lines before it changed in
  number but not in bytes, the numbers are off and nothing notices: counting them would mean
  reading the file up to the part.
