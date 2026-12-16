---
id: T0207
title: A large file loaded in blocks keeps every character that crosses a block boundary
status: done            # todo | review | done
created: 2026-12-15
severity: severe        # severe | moderate | minor   (for audit-derived tickets)
area: robustness        # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: [T0206]     # other ticket IDs that must land first
issue: 425              # GitHub issue number, filled when work starts
---

## Goal

FerrisPad loads a large file in the background, in 1 MiB blocks
(`stream_file_chunks`, `src/ui/dialogs/large_file.rs` ~500–530; the
document is then a normal, editable, fully saved document). Each block is
decoded on its own with `String::from_utf8_lossy(&buffer[..n])`. A UTF-8
character that takes 2–4 bytes (an accented letter, `€`, an ideogram, an
emoji) and falls across a block boundary is therefore cut in two. Each half
is invalid on its own, so each becomes U+FFFD (`�`). Save writes
`EF BF BD` in its place. **Valid text in a valid UTF-8 file is changed on
disk, silently,** in any file large enough to stream that is not pure
ASCII: an Italian text, a JSON export with names, a log with emoji. The
user did not touch that line and gets no warning.

Found by ferrispad-a0 while reviewing T0206 (PR #424), by reading the
code. The first step here is to prove it with a test.

After this ticket, a streamed file holds exactly the characters of the
file, whatever the block size, and a save without edits writes it back
byte for byte.

## In scope

The bugfix loop of `.agents/rules/work-sequence.md`, in this order.
**Branch from `master` after T0206 has landed** (T0206 changes the same
loop: `DiskStream`, the BOM in the first block, the NUL placeholders).

1. **Red tests first**, on the code before the fix. They must fail because
   a character was split, not because of a fixture error:
   - a file whose block boundary falls inside a 2-byte (`è`), a 3-byte
     (`€`) and a 4-byte (an emoji) character loads with those characters
     whole, and with no U+FFFD that the file does not hold. Make the block
     size injectable, or build the fixture around the real 1 MiB, so the
     test is exact about where the boundary falls;
   - the same file, loaded and saved with no edit, is byte-identical on disk;
   - a file with a genuinely invalid byte sequence still loads (as today,
     with U+FFFD), and the test says what Save does with it. That is
     today's behaviour, unchanged: a guard, not a red test.
2. **Simplify before patching.** Read the loop first. The likely shape
   is one incremental decoder that keeps the incomplete tail of a block
   (at most 3 bytes) and puts it before the next block. Rust's
   `Utf8Chunks` / `str::from_utf8`'s `error_len() == None` tells an
   incomplete tail from an invalid sequence. Then the decoding has one
   place, and the BOM and NUL handling of T0206's `DiskStream` sit on
   whole characters. Check whether the decode can live in `DiskStream`
   itself, so the reader thread only moves bytes. Write the findings and
   the chosen shape in the ticket.
3. **Fix**, so a character is decoded only when all its bytes are there.
   An invalid sequence keeps today's behaviour. The last block flushes
   any incomplete tail as U+FFFD, as `from_utf8_lossy` would for the
   whole file.
4. **Verify**: the red tests are green, and the gates pass.

## Edge cases the tests must cover

- the boundary inside a 2-, 3- and 4-byte character, including at
  exactly the first block (where T0206's BOM handling runs) and the last
  one;
- a file ending in an incomplete sequence (truncated file): U+FFFD at the
  end, as `from_utf8_lossy` gives for the whole file;
- an invalid byte right at a boundary: not merged with the next block's
  bytes into a wrong character;
- NUL bytes and the BOM together with a split character (T0205/T0206's
  placeholders must still be chosen on whole text);
- cancel during the load: no panic, the same message as today;
- a pure-ASCII file: byte-identical behaviour and speed (the extra copy
  is at most 3 bytes per block).

## Out of scope

- Other encodings than UTF-8; the tail and chunk modes' line handling
  (T0208); the 1 MiB block size itself.

## How to test

```bash
FERRISPAD_GATES_CMD='nix develop --command cargo test --test fltk_main_thread -- split_by_a_block unedited_streamed invalid_bytes_at_a_block' scripts/gates.sh
nix develop -c cargo test --lib -- split_char large_file   # Linux host, the non-UI tests by name
scripts/gates.sh                            # all of it
```

Red tests (named for what they check, e.g.
`a_character_split_by_a_block_boundary_loads_whole`,
`an_unedited_streamed_file_saves_byte_identical`) fail on `master` after
T0206 because of the split. The ticket records the red run in
`T0207.saved/`.

Manual repro (a person at the keyboard, never an agent): build a file
over the streaming threshold whose byte 1 048 576 falls inside `è`
(`python3 -c "import sys; sys.stdout.buffer.write(b'a'*1048575 + 'è\n'.encode()*10)" > /tmp/split.txt`),
open it in a debug build with a throwaway config, check line 1's end, save
without editing, and `cmp` it with a copy. Before the fix: `�` on screen,
and `cmp` reports a difference.

## Acceptance criteria

- [x] A character crossing a block boundary loads whole, at every boundary and every character length.
- [x] An unedited streamed file saves byte for byte.
- [x] Invalid sequences keep today's behaviour (guard test).
- [x] Decoding happens in one place (or the ticket says why another shape is better); the ticket records the red run and what was simplified.
- [x] `scripts/gates.sh` passes.

## Affected files

- `src/ui/dialogs/large_file.rs`: the reader loop and `load_to_buffer_with_progress`
- `src/app/services/text_ops.rs`: T0206's `DiskStream`, if the decode moves there

## What was done

### The red run

On `master` af428b2 (T0206 landed), before any fix, through
`scripts/gates.sh` with `FERRISPAD_GATES_CMD`:
`~/Code/personal/ferrispad-wt/T0207.saved/red-run.log`. The checks load
files built around the real 1 MiB block with the real reader
(`load_to_buffer_with_progress`), and expect the whole file decoded at
once (`String::from_utf8_lossy`), without its BOM, NUL bytes as `¤`.

- `a_character_split_by_a_block_boundary_loads_whole` fails in all its 19
  cases. `è`, `€` and `😀`, cut after each of their bytes (1 of 2; 1 and 2
  of 3; 1, 2 and 3 of 4), at the first boundary, at the first boundary
  after a BOM, and at the second boundary: "'€' cut after 1 of its 3
  bytes, first block: at character 1048575: got \"aa���\", want
  \"aa€\\nn\"". A cut after 2 of 3 gives `��`: the cut lead is one U+FFFD,
  the stray byte after the boundary another. The 19th case, a file cut off
  inside a character that crosses the boundary, gives `a��`, where the
  whole file decoded at once gives one U+FFFD, `a�`. That case was first
  written as a guard; it fails today, so it moved to the red test.
- `an_unedited_streamed_file_saves_byte_identical` fails: a file with a
  BOM, a NUL byte, a `€` cut at 1 MiB and a `😀` cut at 2 MiB, saved with no
  edit, changes on disk ("at character 1048573: got \"aa���\""; read
  back, 2097160 characters where the file had 2097157).
- The guard `invalid_bytes_at_a_block_boundary_load_as_today` passes, before
  and after: a lead byte that ends a block with no continuation, a stray
  continuation byte that starts one, an incomplete 4-byte lead before a
  boundary followed by ASCII, and a file cut off inside a character within
  its last block. Each loads as the whole file decoded at once, and Save
  writes each U+FFFD as `EF BF BD`, as before.

### What was simplified

The reader thread (`read_file_in_chunks`) decoded each `read()` on its own
with `from_utf8_lossy`, and the main thread's `DiskStream` (T0205, T0206)
then took the BOM and the NUL bytes off already damaged text. The decode
had no single place, and `read()` boundaries are not even promised to be
1 MiB apart.

- **The reader thread only moves bytes**: `ChunkMessage::Chunk(Vec<u8>)`.
  The progress bar now counts the bytes read, not the decoded text's length.
- **`DiskStream` is the one decoder.** `push(block)` puts the bytes kept
  from the last block in front of the new ones, then decodes with
  `utf8_chunks`: valid text as it is, one U+FFFD for each invalid sequence,
  as `from_utf8_lossy` does, except the block's last invalid run (at most 3
  bytes), which may be a character the block's end cut off: it is kept for
  the next block, which decides. Kept bytes are never taken as valid:
  `E2 82` followed by `a` is U+FFFD and `a`. A run that is invalid on its
  own stays invalid there, and gives the same U+FFFD one block later; so
  the first version's test of `error_len() == None` (is the run cut off, or
  wrong?) was dropped: mutant M2 showed it changed nothing. `flush()` at the end of the file turns
  kept bytes into one U+FFFD, as `from_utf8_lossy` gives for the whole file.
  T0206's BOM step and T0205's NUL step (`show`, now private) run on the
  decoded text, so they see whole characters; the BOM check runs on the
  first text that is not empty, so a BOM cut across two reads still counts.
- **One message, one step**: `take_message` decodes a block into the buffer
  or ends the load. A load that is cancelled or fails appends nothing more:
  bytes kept for a cut character are dropped.

The stream's text is therefore the whole file's lossy decoding by
construction, whatever the block sizes. A pure-ASCII file gives the same
text as before; the extra work is copying at most 3 kept bytes per block.

### Tests added beyond the red ones

- `split_char_stream_matches_the_whole_file` (`text_ops.rs`): byte strings
  fed to `DiskStream` split at every byte, and byte by byte, against the
  whole-file oracle, text, BOM and NUL mark. The sample holds a BOM, a NUL,
  `è€😀`, a real U+FFFD, an incomplete lead followed by ASCII, a stray
  continuation byte, an incomplete 4-byte lead, `FF`, and ends inside a
  character. Also: an empty file, only a BOM, a BOM cut off by the file's
  end, a BOM then a character, and a U+FEFF after the start.
- `split_char_waits_for_its_next_block`: a cut character is shown with the
  block that completes it, never before; kept bytes followed by ASCII are
  U+FFFD and the ASCII; `flush` once.
- `a_load_that_stops_with_a_cut_character_appends_nothing_more`
  (`large_file.rs`): a block that ends inside a character, then a cancel,
  or a read error: nothing more is appended and nothing panics; Done
  appends one U+FFFD.

No existing test changed: T0205's and T0206's stream tests
(`nul_bytes_in_a_stream`, `bom_in_a_stream`, the streaming checks in
`fltk_main_thread`) and the T0039 reader tests pass as they were.

### Verification

- Green: `T0207.saved/green-run.log`, 33 checks (T0207's, T0206's BOM and
  T0205's NUL checks) and 15 library tests.
- Mutants, one at a time (`T0207.saved/run-mutants.py`, results in
  `mutants.out`), on the first version: 6 of 7 killed, each for its own
  reason. A cut character is never kept; the kept bytes are not put before
  the next block; `flush` drops them; `push` hands an empty text to the BOM
  step (a BOM cut across two reads is then text); Done does not flush; the
  reader decodes each block again (the defect). M2, "keep any invalid run
  at the end of a block, not only a cut-off one", survived: it gives the
  same text, as said above, so that test was removed from the code.
- `scripts/gates.sh` passes on the whole change: the pre-commit hook ran
  it on the fix's commit (fmt, clippy `-D warnings`, every test).

### Release notes

`CHANGELOG.md`, `[Unreleased]` → `### Fixed`: **Large Files with Accented
Letters or Emoji**.

## User verification

- 2026-12-16: ferrispad-a0 approved PR #426 at head 7c1fe42; the user
  verified it and approved it ("ok 426"). The ticket moves to `3-done/`.

## Notes

- Origin: ferrispad-a0's review of PR #424 (T0206), 2026-12-15, by reading
  the code. The user asked for this ticket before T0208, as the more
  serious one: it changes valid text without a word.
- The user's standing instructions for bug tickets: think through every
  edge case, red tests first, simplify instead of patching.
