---
id: T0272
title: A plugin, a diagnostic and an MCP client can go to the last line
status: done
created: 2027-01-01
severity: minor
area: editor
release: 1.0.0
depends-on: []
issue: 563
---

## Goal

In a file whose last line has no newline at its end, a click on a diagnostic of that line,
a plugin's `goto_line` and the MCP `goto_line` put the cursor on the line before it. In
"a", "b", "c" line 3 goes to line 2. The number of lines is taken from the number of
newlines, which is one less there.

## In scope

- `ViewController::goto_line` reaches every line, with and without a newline at the end.
- A number past the end goes to the last line, as now; 0 goes to the first.

## Out of scope

- The Go To Line dialog, if it is right already (say so here).

## How to test

### Regression test (red first)

`goto_line` on "a\nb\nc" with 1, 2, 3, 4 and 0: the cursor is at 0, 2, 4, 4, 0. Before: 3
and 4 give 2. The same on "a\nb\nc\n", an empty text and a text of one line.

The cases are in `tests/tab_cursor.rs`, which has the real `AppState` and the MCP tools:

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test tab_cursor' scripts/gates.sh
```

### By hand

`--line` does not use this function and was right, so the recipe uses a diagnostic.
Linux, in bash, from the branch's worktree:

1. `export XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d); P=$XDG_CONFIG_HOME/ferrispad/plugins; mkdir -p $P; cp -r docs/pr/scenarios/plugins/tree-demo $P/; echo '{"plugins_enabled": true}' > $XDG_CONFIG_HOME/ferrispad/settings.json`
2. `nix develop -c cargo run -- docs/pr/scenarios/fixtures/last-line.txt`. If FerrisPad asks
   about the plugin, allow it. Expect four diagnostics below the text.
3. Click the one of line 3. Expect "Ln 3, Col 1" in the status bar. Before: "Ln 2, Col 1".

## Acceptance criteria

- [x] Every line of a file can be reached, with and without a newline at its end.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/controllers/view.rs` (`goto_line`), `src/app/mcp/tools.rs` (`tool_goto_line`)
- `tests/tab_cursor.rs`
- `docs/pr/scenarios/go-to-the-last-line.sh`, its fixture and its line in the README

## Notes

- Found while working on T0266 (PR #558), confirmed in its review.

## What was done

**The cause.** `goto_line` took the number of lines from the number of newlines and never
went past it. Without a newline at the end, that is one line short.

**The fix.** There is no count any more. `goto_line` walks from newline to newline, to the
line asked for or to the last one there is. The old code read the whole text once to
count it, then walked.

**Two more cases of the same function.**

- In a file with a newline at its end, the empty line after it has a number in the editor
  ("Ln 4" for "a", "b", "c"), and it could not be reached either. Now it can, as in the Go
  To Line dialog. So there a number past the end goes to this empty line, not to the line
  of text above it.
- A very large number went to the first line: from 2147483648 on it became negative. And
  the MCP tool cut a number over 4294967295 down to a small one. Both go to the last line
  now.

**Who was wrong.**

| Way | Before |
|---|---|
| a click on a diagnostic | wrong, `goto_line` |
| a plugin's `goto_line` | wrong, `goto_line` |
| the MCP tool `goto_line` | wrong, `goto_line` |
| the Go To Line dialog | right: it finds the line in the text, and refuses a number past the end |
| `--line` | right for every line of the file: it finds the line as the dialog does, and a number past the end leaves the cursor where it is |

The dialog and `--line` are not changed. No other place goes to a line by a count of the
newlines: the marks of diagnostics walk over the text as `goto_line` does now, and the
read-only viewer has its own search, which finds the last line.

With only a part of a file open, the number is still a line of the part, as before.

### The regression test

In `a_tab_keeps_its_cursor` (`tests/tab_cursor.rs`): 17 pairs of a text and a number, each
through `AppState::goto_line` and the MCP tool. A plugin's `goto_line` calls the same
function and has no case of its own. Before the fix:

```
goto_line, line 3 of "a\nb\nc": 2, not 4
MCP goto_line, line 3 of "a\nb\nc": 2, not 4
goto_line, line 4 of "a\nb\nc": 2, not 4
MCP goto_line, line 4 of "a\nb\nc": 2, not 4
goto_line, line 4294967295 of "a\nb\nc": 0, not 4
MCP goto_line, line 4294967295 of "a\nb\nc": 0, not 4
MCP goto_line, line 4294967297 of "a\nb\nc": 0, not 4
goto_line, line 4 of "a\nb\nc\n": 4, not 6
MCP goto_line, line 4 of "a\nb\nc\n": 4, not 6
goto_line, line 5 of "a\nb\nc\n": 4, not 6
MCP goto_line, line 5 of "a\nb\nc\n": 4, not 6
```

After it all pass.

### Time

To the last line of 32 MB in 1,000,001 lines, debug build, three runs: 1.32 to 1.48 s
before, 1.39 to 1.44 s after. The walk is nearly all of it, so leaving out the count does
not show.

## Approved (2027-01-01)

The user approved the PR and its merge, with the choices the page marks.
