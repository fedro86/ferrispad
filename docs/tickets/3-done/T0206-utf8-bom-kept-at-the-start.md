---
id: T0206
title: A UTF-8 file with a byte order mark keeps it at the start, through every edit, save, session and crash
status: done            # todo | review | done
created: 2026-12-15
severity: moderate      # severe | moderate | minor   (for audit-derived tickets)
area: robustness        # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: [T0205]     # other ticket IDs that must land first
issue: 423              # GitHub issue number, filled when work starts
---

## Goal

Many Windows tools write UTF-8 with a byte order mark (BOM, the three bytes
`EF BB BF` at the start of the file): Windows PowerShell 5.1's
`-Encoding UTF8`, Notepad's "UTF-8 with BOM", Visual Studio, Excel's CSV
export. FerrisPad has no BOM handling at all (`grep -i 'feff\|bom' src/`
finds only the plugin security scanner). `fs::read_to_string` keeps the BOM
as an invisible U+FEFF character at the start of the buffer, and the save
writes the buffer back as it is.

Observed on Windows 11 in winvm (2026-12-15, while testing T0205 with the
file of issue #420, which PowerShell wrote with a BOM): Ctrl+Home puts the
caret **before** the invisible U+FEFF, a typed `x` lands there, and the
file on disk becomes `78 EF BB BF 50 6F…`. The BOM is no longer a BOM but
a zero-width character inside the text, and tools that check the first
bytes no longer see UTF-8 with a BOM. Windows Notepad, on the same file,
writes `EF BB BF 78 50…`. The same invisible character also goes into
copies to the clipboard, into Find (a regex `^Port` does not match line 1),
and into what plugins and MCP agents read.

After this ticket, the BOM is a property of the file, not a character of
its text: it is never in the buffer, it is written back at the start
exactly when the file had one, and that holds through every way text goes
to disk and comes back, including the session's copies of unsaved edits
and a crash.

## In scope

This is a defect: the bugfix loop of `.agents/rules/work-sequence.md`
applies, in this order. It builds on T0205 (NUL bytes, PR #422), which
already gives FerrisPad one way in for a file's text
(`FileText::from_file` → `Document::load_text`) and one way out
(`Document::text_for_disk`), and makes the session copy of unsaved edits
go through that way out. **Branch from `master` after T0205 has landed.**

1. **Red tests first** (see *How to test*). Run them on the code before
   the fix and record the failing run. They must fail **because of the
   BOM** (it is in the buffer, it is written after the typed text, it is
   lost or doubled), not because of a setup error. Tests for cases that
   already hold today are guards: say which ones they are.
2. **Simplify before patching.** The likely shape: T0205's NUL mark
   becomes part of one "how this text sits on disk" value (for example a
   `DiskFormat { bom, nul }`), produced by **one** decode function from
   the file's bytes and consumed by **one** encode function, and every
   read and every write of a document's text goes through that pair. A
   BOM check added in each caller is patch-on-patch. Read the code first
   and write in the ticket what you found and why the chosen shape closes
   the class. The paths to cover (list any others you find):
   - reads: open (tabs on and off), the CLI open, reload from disk, the
     streaming load of large files (the first chunk), tail and chunk
     modes (`services/file_size.rs`: only a range that starts at byte 0
     holds the BOM), session restore of the file **and** of its temp copy,
     MCP's reads of the file on disk (`mcp/tools.rs`, `mcp/mod.rs`);
   - writes: Save, Save As, close/quit Save and Save All, the partial
     tail/chunk saves (their byte offsets must stay right with 3 bytes
     outside the buffer), the session temp copy written every 30 s and on
     quit.
3. **Fix, to this behaviour:**
   - a file that starts with `EF BB BF` opens without it in the buffer;
     the caret, Ctrl+Home, copies, Find, plugins and MCP see the text
     after it;
   - Save writes `EF BB BF` first, then the text, exactly when the file
     had one; a file without one never gets one;
   - Save As keeps the document's BOM in the new file (as Notepad keeps
     "UTF-8 with BOM"); a new Untitled document has none;
   - only the first three bytes count: a second `EF BB BF` right after
     the first, or a U+FEFF anywhere else in the text, is ordinary text
     and round-trips unchanged;
   - the BOM and T0205's NUL placeholders work together (the file of
     #420 has both).
4. **Verify**: the red tests are green, and the gates pass.

## Edge cases the tests must cover (the user asked for all of them)

Sessions, auto-save and crashes. The session is auto-saved at most every
30 s, only when something changed (`SessionController::auto_save_if_needed`),
and once more on quit (`force_save`). A crash keeps the last auto-save.

- **Close with unsaved edits, session restore on**: the quit writes the
  temp copy. The next start restores the edits. The BOM is still there,
  exactly once, when that document is saved.
- **Crash after an auto-save**: the restore comes from the temp copy of
  the last auto-save, and the BOM is kept as above.
- **Crash within the first 30 s, before any auto-save**: there is no
  temp copy. The restore comes from the file itself, and the BOM comes
  from the file.
- **Edits after the last auto-save, then a crash**: those edits are lost
  (as today, not this ticket's subject). The BOM is still right.
- **The BOM travels with the copy, not with today's file.** If the file
  on disk changes between sessions (BOM added or removed by another
  program), a restored copy of unsaved edits is written with the BOM of
  the text it was copied from. The simplest proof is a temp copy written
  in the file's own disk format and decoded by the same decode function
  on restore. (This also closes, for the BOM, the gap T0205 recorded for
  NUL bytes under "Not changed": the mark was taken from the file, not
  from the copy.)
- **Temp copies written by the previous version** hold the BOM as a
  U+FEFF character at the start: on restore they must come back as a BOM,
  not doubled. A copy where the user had already typed before the U+FEFF
  (the bug itself) keeps that U+FEFF as text: say so, nothing is guessed.
- **Session restore off**: nothing changes there; the close asks as today.

Files and editing:
- a file that is only `EF BB BF` (an empty buffer, saved back as 3 bytes);
- an empty file (no BOM, saved back as 0 bytes);
- `EF BB BF EF BB BF …` (the second one stays as text);
- U+FEFF in the middle of a line (untouched);
- reload after another program added or removed the BOM;
- the reporter's file of #420: BOM, a NUL, CRLF;
- a large file streamed in chunks, and tail/chunk modes, saved with the
  right offsets;
- MCP show-changes on an unedited BOM file: no diff;
- a file starting with `FF FE` or `FE FF` (UTF-16) is not taken for UTF-8
  with a BOM: it keeps today's behaviour (an error on open), which is a
  separate matter.

## Out of scope

- Other encodings (UTF-16, Latin-1, …) and an encoding menu or status-bar
  indicator; adding or removing a BOM by choice.
- Losing edits typed after the last auto-save in a crash (the 30 s
  interval itself).
- Line endings.

## How to test

### Regression tests

```bash
scripts/gates.sh                                                   # all of it, UI tests on a private display
FERRISPAD_GATES_CMD='nix develop --command cargo test --test fltk_main_thread -- bom' scripts/gates.sh
nix develop -c cargo test --lib bom                                # Linux host, the non-UI tests by name
```

Red tests first. On `master` with T0205 they must fail because of the BOM:

- `a_bom_file_opens_without_the_bom_in_the_buffer`: the buffer does not
  start with U+FEFF. Today: it does.
- `typing_at_the_start_of_a_bom_file_saves_after_the_bom`: insert `x` at
  buffer position 0, save, and the bytes are `EF BB BF 78 …`. Today they
  are `78 EF BB BF …`.
- `a_restored_bom_file_saves_its_bom_once`: edit, write the session,
  restore it, save, and the BOM is at the start exactly once. Also with a
  temp copy in the previous version's form (a leading U+FEFF).
- `save_as_keeps_the_bom` and `a_new_document_has_no_bom`.
- the edge cases above, each named for what it checks.

The ticket says which tests are red and which are guards.

### Windows check

The user wants the round trip seen on Windows. Use the winvm skill, with
the user's OK for each boot. Create the file with the reporter's
PowerShell line (issue #420). Then open it, press Ctrl+Home and type a
character, save, and read the bytes with `Format-Hex`: they must start
`EF BB BF` and then the character. Compare with Windows Notepad on a copy
of the file.

### Manual repro

1. `printf '\xef\xbb\xbfPort: 64839\r\nsecond line\r\n' > /tmp/bom.txt`
2. Start a debug build with a throwaway config (a person at the
   keyboard, never an agent):
   `XDG_CONFIG_HOME=$(mktemp -d) nix develop -c cargo run -- /tmp/bom.txt`.
3. Ctrl+Home, type `x`, Ctrl+S, then `od -c /tmp/bom.txt | head -2`.
   Expect `357 273 277   x   P   o   r   t`. Before the fix:
   `x 357 273 277   P   o   r   t`.

## Acceptance criteria

- [x] The BOM is never in the buffer, and is written at the start exactly when the file had one.
- [x] Every read and write of a document's text goes through one decode and one encode function (or the ticket says why another shape closes the class better).
- [x] The session cases (quit with unsaved edits, crash after and before an auto-save, the old copy format, a file changed between sessions) are tested.
- [x] Files without a BOM behave exactly as before.
- [x] Red tests added and green; they failed before the fix for the BOM. The ticket records the red run and what was simplified.
- [x] `scripts/gates.sh` passes (fmt, clippy with `-D warnings`, tests).
- [x] The Windows check is done, with the bytes in the ticket.

## Affected files

- `src/app/services/text_ops.rs`: T0205's NUL helpers, next to the decode and encode pair
- `src/app/domain/document.rs`: `load_text`, `text_for_disk`, the disk format on the document
- `src/app/controllers/file.rs`: the reads and the writes (full, Save As, partial)
- `src/app/controllers/session.rs`, `src/app/services/session.rs`: the temp copy and its restore
- `src/app/services/file_size.rs`, the streaming load: ranges and offsets
- `src/app/mcp/tools.rs`, `src/app/mcp/mod.rs`: reads of the file on disk

## What was done

### The red run

On `master` d99b77c (T0205 landed), before any fix, through
`scripts/gates.sh` with `FERRISPAD_GATES_CMD`:
`~/Code/personal/ferrispad-wt/T0206.saved/red-run.log`. 12 of the 14 BOM
checks and the MCP test fail because of the BOM:

- `a_bom_file_opens_without_the_bom_in_the_buffer`: "open, tabs true: the
  BOM is in the buffer" (`"\u{feff}Port: 64839\r\n…"`);
- `typing_at_the_start_of_a_bom_file_saves_after_the_bom` and
  `save_as_keeps_the_bom`: the saved text is `x\u{feff}Port…`, expected
  `\u{feff}xPort…`;
- `bom_edge_files_round_trip`: "only a BOM: the buffer" (`"\u{feff}"`);
- `reloading_a_bom_file_follows_the_disk`: "BOM added on disk: the reload
  put it in the buffer";
- `the_reporters_bom_nul_file_round_trips`: the buffer starts with U+FEFF
  before `Port: 64839�`;
- `a_bom_tail_or_chunk_saves_with_the_bom_in_place`: "chunk, tabs true: the
  buffer" starts with U+FEFF;
- `a_large_bom_file_streams_without_the_bom`: the streamed buffer starts
  with `EF BB BF`;
- `a_restored_bom_file_saves_its_bom_once`: the restored text is
  `x EF BB BF Port…` (the x typed before the BOM, then copied);
- `a_bom_file_restored_without_a_copy_takes_the_bom_from_the_file`,
  `an_old_bom_temp_copy_restores_as_a_bom` ("a copy with a leading U+FEFF:
  the buffer") and `the_bom_travels_with_the_copy_when_the_file_changed`
  ("BOM removed between sessions: the BOM is in the buffer");
- `mcp_reads_a_bom_file_without_the_bom` (`mcp/tools.rs`): "MCP read the BOM
  as text".

Guards, which hold today and must keep holding: `a_new_document_has_no_bom`
and `a_utf16_bom_file_is_not_taken_for_utf8` (a UTF-16 file is not UTF-8,
so the open fails with a message, as before). Inside the failing checks,
these cases are guards too: an empty file, a U+FEFF inside a line, a file
without a BOM saved without one, a tail that does not start at byte 0, and
a restored copy without a BOM over a file that gained one (it must keep
holding once the BOM comes from the copy).

The first red run (`red-run-first.log`) had a wrong expectation in the
chunk case, not a BOM failure: see *Line endings in tail and chunk mode*
below.

### What was simplified

T0205 left one way in for a file's text (`FileText::from_file` →
`Document::load_text`) and one way out (`Document::text_for_disk`), with
the NUL mark carried between them. The BOM is the same kind of thing: a
property of how the text sits on disk, not a character of the text. So
the NUL mark became part of one value, and no caller tests for a BOM:

- **`text_ops::DiskFormat { bom, nul }`**, with **one decode**,
  `DiskFormat::decode(raw, at_file_start)`: it takes a leading U+FEFF off
  (only when the text starts at the file's byte 0), then shows the NUL
  bytes as T0205 did. And **one encode**, `DiskFormat::encode(text)`: it
  writes the NUL bytes back, then puts the BOM first. `read_to_string`
  gives the BOM as a leading U+FEFF, so the pair works on the `String`
  every path already reads: no read had to change to bytes.
- **`FileText { text, format }`**: `from_file` for a whole file (or the
  session's copy of one), `from_range(raw, at_file_start)` for a tail or a
  chunk. `Document` keeps the `DiskFormat`; `text_for_disk` encodes with it,
  so Save, Save As, close/quit Save, Save All and the partial tail/chunk
  saves all write the BOM back. A tail or chunk that starts at byte 0
  holds the BOM and gets it back on save, so `save_partial`'s byte offsets
  stay right; one that starts later never strips a U+FEFF.
- **The streaming load**: T0205's `NulStream` became `DiskStream`. Only its
  first chunk can hold the BOM; `finish` gives the `DiskFormat`, carried in
  `StreamLoadResult::Success { buffer, format }` to `new_from_buffer`.
- **The session's copy travels with its format.** The copy is written with
  `Document::text_for_session_copy` (the encode, so it holds the BOM and
  the NUL bytes) and read back with the same decode as the file. A restore
  takes the copy's format (`Document::restore_unsaved_text`), whatever the
  file on disk holds today, and the "is the copy different?" test now
  compares the whole `FileText` (text and format), so a copy that differs
  from the file only by its BOM is restored too. A copy written by the
  previous version held the BOM as a leading U+FEFF: those are the same
  bytes, so it decodes as a BOM, not doubled. A copy where the user had
  typed before that U+FEFF keeps it as text: nothing is guessed. A copy of
  a text whose NUL bytes cannot be written keeps its placeholders, with the
  BOM in front (`DiskFormat::with_bom`), and the restored document stays
  refused (T0205's guard).
- **The other readers of a file on disk** go through the same decode: MCP's
  show-changes and preview-edit (`mcp/tools.rs`, `read_disk_text`), and the
  plugin hooks given no content (`plugins/hook_dispatch.rs`, `disk_text`).
  Show-changes on an unedited BOM file now finds no change, and the same
  holds for a file with NUL bytes, which T0205 recorded as always showing a
  diff.

The five pieces were: the pair and the document; the reads and writes in
`file.rs`, `file_size.rs` (tail, chunk) and the streaming load; the session
copy and its restore; the MCP and plugin readers; the tests.

### Tests added beyond the red ones

- `an_unsafe_bom_file_keeps_its_bom_across_a_restart`: a file with a BOM
  whose NUL bytes have no safe placeholder (T0205): its session copy keeps
  the BOM, and the restored document keeps both the BOM and the refusal.
- The tail and chunk check also opens a tail and a chunk that start after
  byte 0 and whose first line starts with a U+FEFF: it stays in the buffer
  as text, and is saved where it was.
- `hook_reads_a_bom_file_without_the_bom` (`plugins/hook_dispatch.rs`).
- Pure tests in `text_ops.rs`: `bom_decode_and_encode_round_trip` (every
  case of the ticket, decoded and encoded back to the same text) and
  `bom_in_a_stream` (only the first chunk holds the BOM).

### Verification

- The checks are green through `scripts/gates.sh` (`FERRISPAD_GATES_CMD`):
  `T0206.saved/green-run.log`, 29 passed (the 15 BOM checks and T0205's
  NUL checks), and the library tests `bom` and `nul_bytes`, 8 passed.
- `scripts/gates.sh` passes on the whole change: `T0206.saved/gates.log`,
  1136 passed, 0 failed.
- Mutants, applied one at a time (`T0206.saved/mutate3.py`,
  `run-mutants3.py`, results in `mutants.out`): all 16 are killed, each
  for its own reason. Decode never sees a BOM, or ignores where the range
  starts; encode drops the BOM; the stream keeps the BOM, or strips it in
  every chunk; the tail or the chunk ignores where its range starts; the
  session copy is the buffer's text; the copy of an unsafe text loses the
  BOM; the restore takes the file's BOM instead of the copy's, or compares
  only the text; MCP or a hook reads the raw file; `load_text` or the
  streamed document drops the format; the restore drops T0205's `Unsafe`
  guard.
- Screenshots (`docs/pr/scenarios/bom.sh`, `compare.sh`, master d99b77c
  against fa8a521): the text looks the same, but the status bar's column at
  the end of line 1 is `Col 16` on master and `Col 13` on the branch (it
  counts bytes; the BOM is three). After an `x`, Save and Reload: `Col 17`
  against `Col 14`. Shown on PR #424's page.
- **Windows** (run by the orchestrator in winvm, 2026-12-15): the CI build
  `FerrisPad-windows-x64-81cf6a8` (run 49663505087) on Windows 11
  10.0.26200, with files written by Windows PowerShell 5.1.26100.7920
  (`Set-Content -Encoding UTF8`, which writes a BOM). All pass. Logs, with
  the `Format-Hex` output: `T0206.saved/windows-81cf6a8/`.
  1. The file before: `EF BB BF 50 6F 72 74 … 0D 0A`.
  2. Ctrl+Home, `x`, Ctrl+S: `EF BB BF 78 50 6F 72 74 3A 20 36 34 38 33 39
     0D 0A …`. Windows Notepad, the same steps on a copy:
     `EF BB BF 78 50 6F 72 74 …`, the same bytes.
  3. Save As to a new name: `EF BB BF 50 6F 72 74 …`, the BOM kept.
  4. The file of #420 (BOM and a NUL), Ctrl+Home, `x`, Ctrl+S:
     `EF BB BF 78 50 6F 72 74 3A 20 36 34 38 33 39 00 20 5B …`, the BOM
     first and the `00` in place.
  5. The caret at the end of line 1 of the unedited file: `Ln 1, Col 13`
     (`col-end-of-line1.png`).

### Review of 81cf6a8 (ferrispad-a0)

ferrispad-a0 asked for changes: the rest held (gates, the red run, every
read and write through the pair, the session cases).

- **A and B: after a save, the Markdown preview and the lint hook got the
  BOM.** `file_save` and `save_as_with` passed the text as written to the
  file to `UpdatePreviewFile` and to `OnDocumentLint`. pulldown-cmark has no
  BOM handling, so the refreshed preview turned `# Title` into a paragraph,
  and the lint hook's line-1 columns were one off against the buffer. Red
  first: `the_preview_and_lint_after_a_save_get_no_bom` (a test plugin whose
  lint hook reports how its text starts) failed with
  `("\u{feff}# Title\n\ntext\n", Some("bom"))`, expected
  `("# Title\n\ntext\n", Some("text"))`:
  `~/Code/personal/ferrispad-wt/T0206.saved/review-red-run.log`.
  Fix: both get `DiskFormat::without_bom(text)`, the inverse of
  `with_bom`. It takes off only the BOM the encode put in front (so a tail
  or chunk that starts later keeps a leading U+FEFF of its own), keeps any
  save-hook change, and leaves NUL bytes as written. ferrispad-a0
  suggested `FileText::from_file(text).text`; that would also turn NUL bytes
  back into placeholders, which changes T0205's recorded contract (the lint
  hook gets NUL bytes as on disk), and would strip a late tail's U+FEFF.
- **C7: a session copy equal to the file.** `temp_content != content` →
  `true` survived. `the_bom_travels_with_the_copy_when_the_file_changed`
  now has a fourth case: nothing changed between sessions, and the restored
  document must be clean. It also checks the other three cases are dirty.
- Green: `T0206.saved/review-green-run.log`, 30 checks and 8 library
  tests. Mutants, one at a time (`T0206.saved/run-mutants-review.py`,
  results in `mutants-review.out`): all 5 killed. Save, or Save As, gives
  the preview and the lint hook the written text; `without_bom` never
  strips, or strips any leading U+FEFF (a late tail's own); the restore
  always takes the copy (C7).

### Release notes

`CHANGELOG.md`, `[Unreleased]` → `### Fixed`: **UTF-8 Byte Order Mark**,
after T0205's NUL entry.

### Not changed

- The plugin save hook (`OnDocumentSave`) receives the text as it goes to
  the file, as in T0205: the BOM first, as a U+FEFF, and NUL bytes.
- Files in UTF-16 or other encodings still fail to open with a message
  (out of scope).
- Losing edits made after the last auto-save in a crash, as before.
- From ferrispad-a0's review, recorded with no fix: the call sites of the
  MCP and plugin readers (MCP's show-changes and preview-edit, the
  `OnDocumentOpen` and `OnWidgetAction` fallbacks) are not tested one by
  one; their helpers `read_disk_text` and `disk_text` are. Testing each
  site would need an `AppState` or a plugin.
- From the same review, rare: an untitled document restored from an old
  session copy whose text began with U+FEFF has `bom` set; emptied, its
  session content is `"\u{FEFF}"`, so the rule that skips empty untitled
  documents does not skip it.
- From the same review, not for this ticket: the streaming load decodes
  each block lossily on its own, so a multi-byte character split by a block
  boundary becomes U+FFFD. The orchestrator raises it as a ticket of its
  own.

### Line endings in tail and chunk mode (found, not changed)

`read_tail` and `read_chunk` (`services/file_size.rs`) split the range into
lines and join them with LF, without the last line ending, and a tail or
chunk save writes the buffer back that way. So in those modes a CRLF
file's range comes back with LF, and without its final line ending, even
when nothing was edited. That is not about the BOM and is out of scope
here (line endings): the tail and chunk checks assert today's line
handling, with a comment, and the finding went to the orchestrator for a
ticket of its own.

## User verification

- 2026-12-16: the user read the PR #424 page at head 7fa34fa and approved it
  ("ok 424"), including the status bar's column change. The ticket moves to `3-done/`.

## Notes

- Origin: the Windows check of T0205 (PR #422), 2026-12-15. The file of
  issue #420 came from `Set-Content -Encoding UTF8` in Windows PowerShell,
  which writes a BOM. Notepad keeps the BOM at the start, and FerrisPad did
  not.
- The user's instruction for this ticket: think through every edge case
  (a crash, a close without saving followed by the automatic restore,
  less than 30 s before the first auto-save), red tests first, and
  simplify the code instead of patching it.
