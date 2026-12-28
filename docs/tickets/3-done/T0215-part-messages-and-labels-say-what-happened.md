---
id: T0215
title: A part's refusals and tab name say what happened, and the size limit is tested at its edge
status: done          # todo | review | done
created: 2026-12-17
severity: minor         # severe | moderate | minor   (for audit-derived tickets)
area: ui                # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: [T0213]     # other ticket IDs that must land first
issue: 473
---

## Goal

Three small gaps in parts of a file (a tail, a line range, a viewer
page), left by T0209–T0211:

1. **A wrong reason on a refused Save As.** A part's Save As refuses a
   target that `same_file` cannot compare with the part's file.
   `same_file` returns `true` when it cannot tell, so a doubt fails
   closed; one case is a file the user can write but not read (mode
   0200). The message then says "'x' is the file these lines were read
   from". That is not known, and may be false: the user is told a wrong
   reason.
2. **Open Lines past the end** names lines that do not exist:
   - Lines 900000–900010 of a file with 1 000 lines open an empty tab
     called `app.log (lines 900000-900010)`. Its save appends at the end
     of the file, which a0 found harmless (T0208 review), but the name
     is wrong;
   - a range that goes partly past the end (9 990–10 010 of 10 000)
     says `10010` as well;
   - the viewer already shows the real last line (T0210); Open Lines
     does not.
3. **The limit is untested at exactly its size.** The session guard for
   a dirty part's recorded range (`part.end - part.start > max_bytes`,
   T0211) is tested only at `max + 1` bytes. a0's mutant R14 changed `>`
   to `>=`, and no test caught it. `read_chunk` and `read_tail` have the
   same kind of edge.

## In scope

- **`same_file` answers same, different or unknown** (an enum, or a
  `Result`). The Save As refusal on "unknown" says so, for example:
  "FerrisPad could not check whether 'x' is the file these lines were
  read from, so nothing was saved.\n\nChoose another name to keep your
  edit in another file."
- **Open Lines names the lines it read.** `read_chunk` already counts
  the lines it passed, so the last one is known. A range that is partly
  past the end is named up to the file's last line. A range that starts
  past the end is refused, with the file's line count: "'app.log' has
  1 000 lines, so lines 900000-900010 were not opened."
- **Tests at exactly the limit, with no change to the code:**
  - the session guard: a recorded range of exactly `max_bytes` comes
    back as the part, and `max_bytes + 1` comes back Untitled;
  - `read_chunk` and `read_tail`: exactly `max_bytes` is read, and
    `max_bytes + 1` is refused.

## Out of scope

- Appending to a file by opening its lines past the end. If the user
  wants that as a feature, it gets its own ticket.
- The tail's name: a tail always holds lines that exist.

## How to test

### Regression tests (red first, except the edge tests)

```bash
nix develop -c cargo test same_file          # Linux host
nix develop -c cargo test open_lines_past_the_end
nix develop -c cargo test exactly_the_limit
```

- `save_as_of_a_part_over_a_file_it_cannot_compare_says_so` (unix,
  mode 0200, skipped when root). Before the fix: the message names the
  target as the part's own file. After: it says FerrisPad could not
  check.
- `open_lines_past_the_end_is_refused_with_the_line_count`, and
  `open_lines_partly_past_the_end_names_the_last_line`. Before the fix:
  the tab is `(lines 900000-900010)`, and `(lines 9990-10010)`.
- `*_exactly_the_limit` for the session guard, `read_chunk` and
  `read_tail`. They pass on master, which is expected. Prove that each
  one catches its mutant (`>` to `>=` or `<`, one at a time), and
  record the runs here.

### Manual repro

1. On Linux, run `XDG_CONFIG_HOME=$(mktemp -d) nix develop -c cargo run`
   (a person at the keyboard), with `max_editable_size_mb` set to 1 and
   `large_file_warning_mb` set to 1 in that config.
2. Make a file of 200 000 short lines, open it, and choose Open Lines
   900000–900010.
3. Expect the refusal with the line count. Before the fix: an empty tab
   named `(lines 900000-900010)`.

## Acceptance criteria

- [x] No refusal says that a file is the part's own file unless that is
      known.
- [x] A part's tab name names only lines that exist; a range wholly past
      the end is refused with the line count.
- [x] The limit is tested at exactly its size for the session guard,
      `read_chunk` and `read_tail`, and each test kills its mutant.
- [x] Changed messages are shot with `shoot.sh` (light and dark) and
      approved by the user before review.
- [x] The gates are green.

## Affected files

- `src/app/services/file_size.rs`: `same_file`, `read_chunk`'s result
  (the last line read), and the edge tests.
- `src/app/controllers/file.rs`: the Save As refusal, and the Open Lines
  result and its message.
- `src/app/controllers/session.rs`: the edge test of the guard.

## Notes

- Origin: the reviews of T0208 (the past-the-end name), T0209 (the
  fail-closed message) and T0211 (R14).
- The refusal past the end matches the viewer, which opens nothing past
  the end. The user approved it on 2026-12-17.

## What the base did when the work started (2026-12-27, `c00196b6`)

The branch is stacked on T0213's (#469), which holds T0221 too. Both
changed whole files, not parts, so each defect of this ticket was still
there. The limit edges of `read_chunk` and of a tail read at once were
already covered through `read_part` (`a_part_over_the_cap_is_refused`); the
session guard's was not.

One more place gave a tab a wrong name: the **Reload** of lines the file no
longer has (a log rotated or cut) emptied the tab without a word and kept
its name. It goes through the same reader, so it follows the same rule.

## The red tests (on the base, before the fix)

```
open_lines_past_the_end_is_refused_with_the_line_count
  left: ([], "app.log (lines 900000-900010)", "")
  right: (["'app.log' has 1 000 lines, so lines 900000-900010 were not opened."], "Untitled", "")
open_lines_partly_past_the_end_names_the_last_line
  left: ([], "app.log (lines 9990-10010)")   right: ([], "app.log (lines 9990-10000)")
reload_of_lines_past_the_end_names_only_lines_that_exist
  left: []
  right: ["'app.log' now has 2 lines, so lines 3-6 were not reloaded: the tab keeps the lines it had."]
save_as_of_a_part_over_a_file_it_cannot_compare_says_so
  left: ["'app.log' is the file these lines were read from: saving them as 'app.log' would replace the whole file with them, so nothing was saved. ..."]
  right: ["FerrisPad could not check whether 'locked.log' is the file these lines were read from, so nothing was saved. ..."]
```

Added before the review (on `71ea70f9`; 0-5 failed the same way in the
shots, the test stops at the first range):

```
open_lines_of_no_range_is_refused
  lines 10-5
  left: ([], "app.log (lines 10-5)", "")
  right: (["Line 10 comes after line 5, so lines 10-5 of 'app.log' were not opened."], "Untitled", "")
```

Added after the review of `7291d9d3`:

```
open_lines_takes_line_numbers_only
  "199,990" "200,000": OpenChunk(1, 10000)
  "" "10000": OpenChunk(1, 10000)
  "1" "ten": OpenChunk(1, 10000)
  "199.990" "200000": OpenChunk(1, 200000)
  "+1" "2": OpenChunk(1, 2)
  ... (14 of its 16 inputs)
```

It ran with the parsing moved, unchanged, from the button's callback to
`lines_asked`. The first four ran with one change to the code, so that a
test can reach Open Lines without its dialog: the two equal arms of Open
Tail and Open Lines became `FileController::open_part`.

## What was done

- **`same_file` returns `io::Result<bool>`:** yes, no, or an error when the
  two files cannot be compared. Save As refuses on the error with the
  ticket's message, which names the chosen file. The error also covers a
  file whose folder cannot be entered, which counted as "another file"
  before. A new name is always another file, so the edit can be saved
  somewhere whatever became of the part's file.
- **`read_chunk` also returns the last line it read,** and `read_part`
  names the part with it. When every line asked for is past the end,
  `read_part` refuses (`NoSuchLines`, with the line count). Open Lines, the
  viewer's Open, the Reload and the session restore all read parts there.
- **A range that is none** (10-5, or from line 0) is refused there too:
  "Line 10 comes after line 5, so lines 10-5 of 'app.log' were not
  opened.", "Line numbers start at 1, so lines 0-5 of 'app.log' were not
  opened." Before, it opened an empty tab with that name, whose save wrote
  at the start of the file. The viewer's Go to Line refuses the same
  ranges: it shows nothing new and says nothing, as for a line past the
  end. Its test now covers both.
- **The two fields of Open Lines** take commas between groups of three
  digits, "199,990", as the messages write a count. Anything else that is
  not a number is refused, and nothing opens: "Open Lines needs two line
  numbers, such as 1 and 10,000, so no lines of 'app.log' were opened."
  Before, such a field stood for 1 or 10000, without a word. **An empty
  field is refused too:** the dialog shows its defaults as text in the
  fields, so an emptied field shows no default.
- **Reload** of a part gives the tab the name of the lines it now holds.
  Wholly past the end: "'app.log' now has 5,000 lines, so lines
  199990-200000 were not reloaded: the tab keeps the lines it had.", once
  per change (T0213's rule).
- **Session restore:** lines without unsaved edits that are now wholly past
  the end are skipped, like any part that cannot be read. Before, an empty
  tab came back. Lines with unsaved edits come back as before.
- The line count is written "200,000", as the File Too Large dialog writes
  its "10,000" (the orchestrator, 2026-12-27; this ticket's text has
  "1 000"). That dialog's number is part of a fixed label, so there was no
  helper to reuse: `grouped` in `controllers/file.rs` does it.
- Tests after the review: `a_line_count_is_grouped_by_three` (without the
  `i > 0` guard it fails with ",200" and ",200,000") and
  `the_viewers_open_of_lines_cut_meanwhile_says_so`.
- `a_chunk_past_the_last_line_appends_what_is_typed` (T0208) is gone:
  lines past the end no longer open.

## Limits, on purpose

- **A Reload partly past the end narrows the range for good.** Lines
  9990-10000 of a log cut to 9 995 lines become lines 9990-9995, in the
  tab's name and in what the next Reload reads. If the log grows back, a
  Reload still reads 9990-9995; Open Lines again gives the longer range.

## The edge tests and their mutants

`restored_part_recorded_at_exactly_the_limit_stays_the_part`,
`read_chunk_takes_exactly_the_limit` and
`read_tail_takes_exactly_the_limit` passed on the base, as expected. The
session guard's test is in `controllers/file.rs`, next to the test of the
same guard at one byte over. One mutant at a time (`>` changed, then only
these three tests run):

| Comparison | `>=` | `<` |
|---|---|---|
| the session guard | failed | failed |
| `read_chunk` | failed | failed |
| `read_tail`, before the tail's start is read | failed | failed |
| `read_tail`, once it is known | failed | failed |

## How to test (as run)

1. One test: `FERRISPAD_GATES_CMD='nix develop -c cargo test <name>'
   scripts/gates.sh`, with `open_lines_`, `reload_of_lines`,
   `cannot_compare`, `exactly_the_limit`, `grouped_by_three` and
   `cut_meanwhile`.
2. By hand, in a throwaway config (`XDG_CONFIG_HOME=$(mktemp -d)
   XDG_DATA_HOME=$(mktemp -d) nix develop -c cargo run`): the manual repro
   above; the message says "'<file>' has 200,000 lines".
3. The refused Save As: open the last lines of that file, make another
   file with `echo other > /tmp/locked.log; chmod 200 /tmp/locked.log`, and
   choose it in File > Save As. Not as root.

## Runs (2026-12-27, Linux x86_64)

- Screenshots (`compare.sh --before origin/ticket/T0213`, light and dark):
  `lines-past-end.sh`, `lines-partly-past-end.sh`,
  `lines-past-end-reload.sh`, `lines-reversed.sh`, `lines-from-zero.sh`,
  `lines-with-commas.sh`, `lines-not-numbers.sh`;
  `lines-past-end.sh` also at font 18.
- **Not shot: the refused Save As.** `shoot.sh` opens a Save As dialog only
  in the arm64 Linux container, which this x86_64 host cannot run. Its text
  is checked by the test; the popup is the same Error dialog.
- T0213's review fixes (`98e8f904`, then `e40acd87`) merged in. The
  first conflicted (two tests and two table rows side by side, all kept),
  the second did not. The screenshots are of the result.
- `scripts/gates.sh`: green (the library's 1018 tests, the 149 main-thread
  checks).

## Approved (2026-12-28)

The user approved the PR, with the new texts of the messages, and its merge.
