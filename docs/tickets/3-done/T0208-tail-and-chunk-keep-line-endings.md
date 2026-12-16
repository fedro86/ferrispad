---
id: T0208
title: Tail and chunk modes keep the file's line endings and the range's last newline
status: done            # todo | review | done
created: 2026-12-15
severity: severe        # severe | moderate | minor   (for audit-derived tickets)
area: robustness        # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: [T0207]     # other ticket IDs that must land first
issue: 427              # GitHub issue number, filled when work starts
---

## Goal

For a file too large to edit whole, FerrisPad offers tail mode (the last N
lines) and chunk mode (lines X to Y). Saving writes the edited range back
into the file with `save_partial` (`src/app/services/file_size.rs`),
between the range's `start_byte` and `end_byte`. But the range was not
loaded as the bytes it covers:
- `read_tail` split the range with `str::lines()` and joined it with
  `"\n"`;
- `read_chunk` read line by line, stripped `\n` and `\r`, and joined with
  `'\n'`.

So the buffer held LF line endings and no final newline, whatever the
file had, and the save wrote that back over the original bytes. In a
file with Windows (CRLF) line endings, editing one character in a tail or
chunk and saving turned **every line of the range** to LF, and the range
lost its last line ending, so its last line joined the line after it.
Found by ferrispad-79 while implementing T0206, by reading the code.

While writing the red tests, two more bugs turned up in the same readers.
Both are in this ticket (orchestrator's decision, 2026-12-16):
- **Data loss.** `read_chunk` for line numbers past the file's last line
  returned `("", 0, file_size)`, because `start_byte` was set only when the
  loop reached `start_line`. The Open Lines fields accept any number, so
  opening lines 5–9 of a shorter file, typing and saving wrote the typed
  text over `[0, file_size)`: the whole file was erased.
- **Refused file.** `read_chunk` read lines with `BufRead::read_line`,
  which fails with `InvalidData` on a line that is not UTF-8. One Latin-1
  byte anywhere *before* the range made Open Lines fail ("Failed to read
  file chunk: stream did not contain valid UTF-8"), though the lines asked
  for were all UTF-8. `read_tail`'s branch for files under 1 MiB
  (`read_to_string`) failed the same way.

After this ticket, a tail or chunk range is the exact text of the bytes
it covers, and a save writes back only what the user changed.

## In scope

The bugfix loop of `.agents/rules/work-sequence.md`, in this order.
**Branch from `master` after T0207 has landed.** T0206 gives tail and
chunk their decode (`from_range`, the BOM only at byte 0), and T0207 the
block-safe decode, so this ticket builds on both.

1. **Red tests first**, on the code before the fix. They must fail because
   of the line endings:
   - a CRLF file: load a tail and a chunk range, edit one character, save,
     and the file is the original with only that character changed (CRLF
     kept, the range's last line ending kept);
   - an LF file: the range's last newline is kept (the line after the
     range does not join it);
   - a range loaded and saved with no edit is byte-identical (both
     endings).
2. **Simplify before patching.** Both readers already know the range's
   byte offsets. Decode the range's bytes `[start_byte, end_byte)` once
   instead of rebuilding the text line by line. Then there is one way to
   read a range, and `save_partial` writes back exactly what it replaces.
3. **Fix**: the buffer holds the range's real line endings and its final
   line ending, if the range has one. What the editor shows for CRLF is
   what it shows for a whole CRLF file today (check that the two agree).
4. **A chunk past the last line** is the empty range `[size, size)` at the
   end of the file (no new dialog): what is typed there is added at the
   end, and the bytes before it stay as they were.
5. **A byte that is not UTF-8** before the range no longer refuses it. A
   range whose own bytes are not UTF-8 is refused, as a whole open refuses
   such a file, and the file is not touched.
6. **Verify**: the red tests are green, and the gates pass.

## Edge cases the tests must cover

- a range that ends at end of file, with and without a final newline;
- a range of the whole file; a range of one line; an empty range;
- mixed endings in one file (CRLF and LF lines): each kept as it was;
- a lone `\r` (old Mac ending) inside the range: not taken for a line end
  by one reader and kept as text by the other;
- the range at byte 0 of a BOM file (T0206), and NUL bytes in the range
  (T0205);
- a line longer than the read buffer (the chunk's 8 KiB `BufReader`, and
  the tail's 1 MiB block);
- `start_byte` and `end_byte` still right after the change (a test that
  saves an edited range in the middle of the file and checks the bytes
  before and after it are untouched);
- the line numbers shown for a chunk (lines X–Y) stay the same;
- a chunk past the file's last line: typing in it and saving adds at the
  end, and the bytes before it are unchanged;
- a byte that is not UTF-8 before the range (it opens) and inside it (it is
  refused, and the file is unchanged on disk).

## Out of scope

- Converting line endings by choice (a menu); whole-file line-ending
  handling (unchanged); the thresholds that choose tail or chunk mode.
- Opening a range whose own bytes are not UTF-8 (refused, as a whole open
  refuses such a file), and the lossy paths that remain (see *Notes*).
- The follow-ups under *Notes*.

## How to test

```bash
FERRISPAD_GATES_CMD='nix develop --command cargo test --test fltk_main_thread -- line_endings past_the_last not_utf8 bom_tail_or_chunk nul_tail_or_chunk; nix develop --command cargo test --lib -- file_size' scripts/gates.sh
scripts/gates.sh
```

On the code before the fix these fail (see *What was done*). After it,
6 FLTK checks and 21 `file_size` tests pass.

**Manual repro** (a person at the keyboard, never an agent). It uses a
throwaway config in which every file over 1 MB is too large to edit
whole:

```bash
export XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d)
mkdir -p "$XDG_CONFIG_HOME/ferrispad"
echo '{"large_file_warning_mb":1,"max_editable_size_mb":1}' > "$XDG_CONFIG_HOME/ferrispad/settings.json"
cd "$(mktemp -d)"
for i in $(seq 1 200000); do printf 'line %06d\r\n' $i; done > crlf.txt     # 2.6 MB, CRLF
```

Then, for each step, run `nix develop -c cargo run -- <file>` from the
checkout and choose in the File Too Large dialog:

1. `crlf.txt`, **Open Tail**:
   - type `x` at the start of the tab, then Ctrl+S;
   - `tail -c 24 crlf.txt | od -c`: both lines end in `\r \n`, the last
     one included;
   - before the fix: `\n` only, and no final `\n`.
2. `crlf.txt`, **Open Lines** 10 to 12:
   - type `x`, then Ctrl+S;
   - `sed -n 10,13p crlf.txt | od -c | head`: line 10 starts with `x`,
     lines 10–13 end in `\r \n`, and line 13 is still its own line;
   - before the fix: line 12 joined line 13 (`line 000012line 000013`).
3. `crlf.txt`, **Open Lines** 900000 to 900010:
   - the tab is empty;
   - type `x`, then Ctrl+S;
   - `wc -c crlf.txt` is one byte more than before, and
     `tail -c 3 crlf.txt | od -c` shows `\r \n x`;
   - before the fix: the file was one byte long, `x`.
4. A file with a Latin-1 byte on line 1:
   - make it with `printf 'caf\xe9\r\n' > latin1.txt; cat crlf.txt >> latin1.txt`;
   - open `latin1.txt`, **Open Lines** 2 to 4: the tab shows
     `line 000001` to `line 000003`; before the fix: "Failed to read file
     chunk: stream did not contain valid UTF-8";
   - open it again, **Open Lines** 1 to 3: "Failed to read file chunk:
     the lines asked for are not valid UTF-8", and no tab opens;
     `head -c 6 latin1.txt | od -c` still shows `c a f 351 \r \n`.

## Acceptance criteria

- [x] A tail or chunk range holds exactly the text of its bytes, line endings and last newline included.
- [x] Saving an edited range changes only what the user changed; an unedited range saves byte-identical.
- [x] A chunk past the last line is the empty range at the end: typing and saving adds at the end, nothing before it changes.
- [x] A byte that is not UTF-8 before a range does not refuse it; a range whose own bytes are not UTF-8 is refused, and the file is untouched.
- [x] One way to read a range (or the ticket says why not); the ticket records the red run and what was simplified.
- [x] `scripts/gates.sh` passes.

## Affected files

- `src/app/services/file_size.rs`: `read_tail`, `read_chunk`, and their tests
- `src/app/controllers/file.rs`: tests only
- `tests/fltk_main_thread.rs`: the new checks registered
- `CHANGELOG.md`

## What was done

### Red run

The run is saved in `~/Code/personal/ferrispad-wt/T0208.saved/red-run.log`
(`e3b6c7d` plus the tests, through `scripts/gates.sh`). Each test fails
because of the bug it checks:

- `a_crlf_tail_or_chunk_keeps_its_line_endings` (FLTK): the tail does
  not show what a whole open shows. `left: "three\nfour"`,
  `right: "three\r\nfour\r\n"`.
- `file_size::tests::line_endings::every_range_is_the_text_of_its_bytes`:
  `CRLF, tail 1: not the text of its bytes`, `left: "three"`,
  `right: "three\r\n"`.
- `…::an_edited_range_saves_only_the_edit`: `CRLF, tail 1: an unedited
  range did not save byte-identical`, `left: "one\r\ntwo\r\nthree"`.
- `…::a_chunk_past_the_last_line_saves_nothing_over_the_file`: the file
  was erased. `lines 5-9 of 2: an unedited range did not save
  byte-identical`, `left: ""`, `right: "one\r\ntwo\r\n"`.
- `…::a_range_with_a_byte_that_is_not_utf8_opens`: `the tail opens: Error
  { kind: InvalidData, message: "stream did not contain valid UTF-8" }`.
  After the review it was split in two (see *Review*). Its first half,
  `a_byte_that_is_not_utf8_before_the_range_does_not_refuse_it`, fails on
  the old readers the same way (`mutant-M0.log`).

FLTK checks added after the design was approved,
`a_chunk_past_the_last_line_appends_what_is_typed` and
`a_chunk_after_a_byte_that_is_not_utf8_opens`, fail in
`T0208.saved/mutant-M0.log`, a run with the readers put back as they are
on `master` and the tests unchanged. The refusal's own red run is under
*Review*.

### Simplified, not patched

The bug's class was that both readers rebuilt the range from text lines,
and `read_chunk` even read it as UTF-8 lines. Now there is one rule: a
reader finds the range's bounds on the raw bytes, then decodes those
bytes `[start_byte, end_byte)` once.

- **`range_text(Vec<u8>) -> io::Result<String>` is the one decode of a
  range.**
  - It is `String::from_utf8`. A range whose bytes are not UTF-8 is
    refused with `InvalidData`, "the lines asked for are not valid UTF-8",
    which the open shows as "Failed to read file chunk: …" (or "file
    tail: …"). A byte before the range is never decoded, so it does not
    matter.
  - The BOM and NUL handling stays where it was, in
    `FileText::from_range`.
  - T0207's `DiskStream` is not needed here: the range is in memory
    whole, so no block boundary can cut a character.
- **`read_tail`**:
  - its branch for files under 1 MiB (`read_to_string`) is gone, since
    the backward block loop reads a small file in one block;
  - `str::lines()`, `join("\n")` and `byte_offset_after_lines` are
    replaced by `tail_start`, a backward scan for the N-th `\n` that
    ignores a `\n` ending the last line;
  - the text is `range_text` of the bytes from there.
- **`read_chunk`**:
  - it reads with `read_until(b'\n')` (bytes, no UTF-8 check) and keeps
    each line in range with its ending;
  - `start_byte` is where line X starts, or the end of the file when the
    file has fewer lines (the data-loss bug);
  - `end_byte` is the end of line Y's line ending, or the end of the file.
- **`save_partial` and the controller are unchanged.**
  - `save_partial` already wrote exactly over `[start_byte, end_byte)`:
    only the text it was given was wrong.
  - The tail and chunk opens already go through `FileText::from_range`,
    so a CRLF range now holds `\r\n` as a whole open does.
- **Chosen behaviour for a chunk past the last line** (orchestrator,
  2026-12-16): the empty range `[size, size)` at the end of the file, with
  no new dialog. What is typed there is added at the end of the file.
- **A range whose own bytes are not UTF-8 is refused** (the orchestrator's
  call, on ferrispad-a0's review of `f632ea0`; the user may still overturn
  it). See *Review*.

### Tests added

- `src/app/services/file_size.rs`, module `tests::line_endings`:
  - **`every_range_is_the_text_of_its_bytes`**, an oracle. The expected
    bounds come from an independent line-start computation, and the text
    must equal the text of `bytes[start..end]`.
    - **Fixtures (12):** CRLF and LF, each with and without a last
      newline; mixed; lone CR; BOM; NUL; a 20 000-byte line; one line;
      empty lines; accents and emoji.
    - **Ranges:** every tail N in `0..=lines+1`, and every chunk `(X, Y)`
      up to `lines+2`.
    - **Two larger files:** one over 1 MiB with mixed endings and no last
      newline (the tail's backward blocks), and one whose first line is
      longer than the tail's 1 MiB block.
  - **`an_edited_range_saves_only_the_edit`**: the same fixtures, with
    tails and chunks including one line and the whole file. An unedited
    save is byte-identical, and an edit adds only its byte at the range's
    end; the saved bytes are compared as bytes (a0's nit).
  - **`a_chunk_past_the_last_line_saves_nothing_over_the_file`**.
  - **`a_byte_that_is_not_utf8_before_the_range_does_not_refuse_it`**: a
    Latin-1 line 1; the tail and the chunk after it open, with their exact
    bounds.
  - **`a_range_with_a_byte_that_is_not_utf8_is_refused`**: tails 2 and 9
    and chunks 2–2 and 1–3 over a Latin-1 line 2 are refused with
    `InvalidData` and the message, and the file is unchanged.
- `src/app/controllers/file.rs`, run by `tests/fltk_main_thread.rs`:
  - **`a_crlf_tail_or_chunk_keeps_its_line_endings`**, for tail and chunk,
    with tabs on and off:
    - the buffer equals a whole open's text for the same bytes;
    - typing `x` and saving changes only the `x`;
    - the label stays `crlf.txt (lines 2-3)`.
  - **`a_chunk_past_the_last_line_appends_what_is_typed`**: the buffer is
    empty, the range is `(size, size)`, and the save is the file plus `x`.
  - **`a_chunk_after_a_byte_that_is_not_utf8_opens`**: line 2 after a
    Latin-1 line 1 opens as `line 2\r\n`, and typing `x` and saving
    changes only the `x`; the raw `E9` before the range stays.
  - **`a_chunk_with_a_byte_that_is_not_utf8_is_refused`**: the chunk and
    the tail over a Latin-1 line are refused with the message, and the
    file is unchanged on disk.

### Existing tests whose expected values changed

Only their expected values changed, because the old values recorded the
bug.

- **`file_size::tests::read_tail_large_file_offset_lands_on_line_boundary`**
  (the tail of a file whose lines end in `\n`):
  - old value `"01字5678\n01字5678\n01字5678"`;
  - new value the same with a last `"\n"`;
  - the old value was the tail without its last newline, which the save
    then dropped from the file.
- **`file::a_bom_tail_or_chunk_saves_with_the_bom_in_place`** (T0206; its
  fixture is CRLF):
  - chunk and tail: the buffer was `"Port: 64839\nsecond line"`, now
    `"Port: 64839\r\nsecond line\r\n"`;
  - chunk and tail: the saved bytes were `BOM + "xPort: 64839\nsecond line"`,
    now `BOM + "xPort: 64839\r\nsecond line\r\n"`;
  - late chunk and late tail: `"\u{FEFF}second line"` and
    `BOM + "Port: 64839\r\nx\u{FEFF}second line"` now both end in `\r\n`;
  - the test's comment said "line endings are not this ticket's subject":
    its old values recorded the LF and the lost last newline. The comment
    now says T0208 keeps them.

### Review (ferrispad-a0, at `f632ea0`)

a0 passed everything but one point, with the gates (1150 tests) and CI
green and 10 more mutants of its own killed. The point: the first version
opened a range whose own bytes are not UTF-8 with U+FFFD, called a "known
limit", so its save rewrote bytes nobody edited (`EF BF BD`). The
orchestrator took a0's recommendation; the user may still overturn it:
- **A range whose own bytes are not UTF-8 is refused**, as a whole open
  refuses such a file. A save must never silently rewrite bytes the user
  did not edit (the invariant of T0205–T0207); `master` refused these
  ranges anyway; and the refusal fails closed.
- The real fix of the refused-file bug stays: a byte that is not UTF-8
  *before* the range no longer matters.
- `range_text` returns `io::Result`: the `from_utf8` path, or
  `InvalidData` with "the lines asked for are not valid UTF-8".
- The test and the FLTK check were split into a byte before the range
  (opens) and a byte inside it (refused, the file unchanged).
- a0's nit: `check_save` compares the bytes, not their lossy text.

**Red run of the refusal** (`T0208.saved/red-run-refusal.log`, at
`f632ea0` plus the new tests): `a_range_with_a_byte_that_is_not_utf8_is_refused`
fails with `tail 2: a range that is not UTF-8 opened: "caf�\r\nthree\r\n"`,
and `a_chunk_with_a_byte_that_is_not_utf8_is_refused` with `the chunk
opened with a byte that is not UTF-8: "caf� 2\r\n"`. The two "before the
range" tests pass there, as they should.

### Verification

- **Green run** (`T0208.saved/green-run-refusal.log`): 6 FLTK checks pass
  (`a_nul_tail_or_chunk_saves_its_nul_bytes`,
  `a_bom_tail_or_chunk_saves_with_the_bom_in_place` and the 4 above), and
  so do 21 `file_size` tests.
- **Mutants** (`T0208.saved/run-mutants.py`, `mutants-refusal.out`,
  `mutant-*.log`; the first round is `mutants.out`): 9 of 9 killed, and M0
  (the readers before the fix) fails every new test.
  - M1: `tail_start` counts a final newline.
  - M2: `tail_start` starts at the newline.
  - M3: a chunk past the end starts at byte 0.
  - M4: a chunk drops its line endings.
  - M5: a chunk reads one line too many.
  - M6: the refusal is dropped (the range is decoded lossily).
  - M7: the tail stops reading at exactly N line ends. It survived the
    first round; the fixture with a line longer than the tail's block was
    added, and it is now killed.
  - M8: a byte before the range refuses the chunk.
  - M9: a byte before the tail refuses it.
- **`scripts/gates.sh`** passes (the commit's hook).

## User verification

- 2026-12-16: ferrispad-a0 approved PR #428 at head 1de43a4; the user
  verified it and approved it ("ok 428"), the refusal of a range that is
  not UTF-8 included. The ticket moves to `3-done/`.

## Notes

- Origin: ferrispad-79, while implementing T0206 (PR #424), 2026-12-15,
  by reading the code. The user asked for it after T0207.
- The user's standing instructions for bug tickets: think through every
  edge case, red tests first, simplify instead of patching.
- **Found, out of scope.** The orchestrator asks the user whether to file
  tickets for these:
  - **The read-only viewer's Open.** View Read-Only → Open is a third
    source of ranges.
    - It passes the page's raw bytes, so its line endings are kept.
    - But its pages start at multiples of 1 MiB. A character cut at a
      page edge reads as U+FFFD, and even an unedited save writes
      `EF BF BD` over its bytes.
    - The page can also start or end in the middle of a line.
  - **A tail saved after the file grew.** A tail is saved with
    `end_byte` set to the file's size at save time. If the file grew
    after the tail was opened (a log being written), the save truncates
    the lines that were added.
  - **The lossy paths that remain** (ferrispad-a0). The streaming load of
    a large file (T0207) and the read-only viewer's Open still show a
    byte that is not UTF-8 as U+FFFD, and a save writes `EF BF BD` in its
    place. One ticket for both: warn at the open, and refuse the save or
    ask for confirmation.
  - **A chunk past the end says nothing** (ferrispad-a0). Open Lines past
    the last line opens an empty tab labelled with the lines asked for
    (`name (lines 900000-900010)`); the label, or a notice, could say that
    the range is the end of the file.
