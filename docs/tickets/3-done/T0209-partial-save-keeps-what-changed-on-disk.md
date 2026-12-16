---
id: T0209
title: Saving a tail or a line range never overwrites what changed in the file after it was opened
status: done              # todo | review | done
created: 2026-12-16
severity: severe        # severe | moderate | minor   (for audit-derived tickets)
area: robustness        # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: [T0208]     # other ticket IDs that must land first
issue: 429
---

## Goal

For a file too large to edit whole, FerrisPad opens a part of it: the
last lines (Open Tail) or lines X to Y (Open Lines, or Open in the
read-only viewer). Saving writes the edited text back with `save_partial`
(`src/app/services/file_size.rs`), over the byte range recorded **when the
part was opened**. Nothing checks that the file is still the one those
bytes were measured on.

The typical case is a log that another program is still writing:
1. open the tail of `app.log`;
2. the program appends 500 lines;
3. fix a typo in the tail and press Ctrl+S.

The tail's save takes `end_byte` as the file's size **at save time**
(`FileController`'s save, `PartialFileInfo::Tail`), so it writes the
tail over `[start_byte, size now)` and truncates the file there. The 500
appended lines are gone, silently. The same class hits a chunk: if the
file changed before or inside the range after it was opened, the save
writes at offsets that no longer mean the same lines, and corrupts the
file.

The protections that exist for a whole file do not cover a part:
- `check_external_modifications` notices the new mtime when the window
  gets the focus. With unsaved edits it asks "Reload from disk?", but
  `reload_file` returns without doing anything for a partial document
  (`is_partial`, detected from the tab's name). With no unsaved edits it
  "reloads silently", which also does nothing. The tab keeps showing the
  old text, and the next save overwrites.
- "Keep Mine" in that dialog then leads straight to the truncating save.

Found by ferrispad-79 while implementing T0208, by reading the code.

## In scope

- A save of a part never writes over bytes that changed on disk since the
  part was opened. In particular, a tail save keeps every line appended
  after the open.
- When the file changed since the open, the user is told and decides
  (for example: reopen the part, or save anyway where it is still safe),
  and nothing is written without that decision. Whatever the dialog
  offers, no choice may lose data silently.
- The "File Changed on Disk" path for a partial document does something
  real: Reload reopens the same part (or says it cannot), and the silent
  reload of an unedited part shows the new content or leaves the tab
  marked as stale.
- **Simplify before patching.** Look first at whether one rule removes
  the class. For example, a tail could record its `end_byte` at the open
  and be saved like a chunk, with one check of the file's identity
  (size and mtime at the open, or the bytes around the range) before any
  partial write. Don't stack a special case per mode.

## Edge cases the tests must cover

- A tail, then lines appended to the file, then an edit and a save: the
  appended lines are still in the file, byte for byte.
- A tail, then the file **shortened** (log rotation: truncated to 0, or
  replaced by a new, shorter file): the save writes nothing past the
  file's end and does not fill a gap with old text; the user is told.
- A chunk, then a line inserted **before** the range: the save does not
  write at the old offsets.
- A chunk, then the range's own bytes changed on disk: same.
- A chunk, then bytes **after** the range changed, with the range's
  bytes unchanged: decide whether that save is safe, and test the
  decision.
- An unedited part, then the file changed: no save happens, and what the
  tab shows is stated (reloaded, or marked stale).
- The file deleted after the open: the save behaves as for a whole file
  (`ExternalChange::Deleted`) and writes nothing at the old offsets.
- The file changed between the focus check and the save (no focus event
  in between, e.g. Ctrl+S right after the program writes): the check
  runs at save time, not only on focus.
- The read-only viewer's Open (a chunk with page offsets) follows the
  same rule.
- The session copy of a partial document, restored after a restart, does
  not bypass the check.

## Out of scope

- How the viewer's Open cuts its page (inside a character or a line) and
  what text it decodes: T0210.
- Following a growing log live (a "tail -f" mode): FerrisPad polls
  nothing (0% CPU when idle).
- Whole-file saves: they already go through the external-change prompt.
- The session copy of a part (a tail or lines with unsaved edits, saved
  in the session and restored after a restart): T0211, which depends on
  this ticket. Its red test is kept in
  `~/Code/personal/ferrispad-wt/T0209.saved/t0211-red-test-restored-part.rs`.

## How to test

### Regression tests (red first)

```bash
FERRISPAD_GATES_CMD='nix develop --command cargo test --lib -- file_size' scripts/gates.sh
FERRISPAD_GATES_CMD='nix develop --command cargo test --test fltk_main_thread -- partial_save' scripts/gates.sh
scripts/gates.sh                     # all of it
```

- Before the fix, a test such as
  `a_tail_save_keeps_lines_appended_after_the_open` FAILS: after the save
  the file ends with the edited tail, and the appended lines are missing.
- Tests named for each edge case above. Each fails on master for the
  bug's reason, or is recorded as a guard that already passes.

### Manual repro (a person at the keyboard, never an agent)

```bash
export XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d) XDG_CACHE_HOME=$(mktemp -d)
mkdir -p $XDG_CONFIG_HOME/ferrispad
echo '{"session_restore":"Off","large_file_warning_mb":1,"max_editable_size_mb":1}' > $XDG_CONFIG_HOME/ferrispad/settings.json
D=$(mktemp -d); for i in $(seq 1 200000); do printf 'line %06d\n' $i; done > $D/app.log
nix develop -c cargo run -- $D/app.log      # File Too Large → Open Tail
```

1. Type `x` at the start of the tab, but don't save yet.
2. In another terminal: `for i in $(seq 1 5); do echo "appended $i" >> $D/app.log; done`.
3. Back in FerrisPad, Ctrl+S (answer "Keep Mine" if asked), then
   `tail -3 $D/app.log`.
4. Expect the three last lines to be `appended 3..5`, or a message that
   the file changed and nothing written. Before: the file ends at
   `line 200000`, and the appended lines are gone.

## Acceptance criteria

- [ ] No save of a part writes over bytes that changed on disk after the
      part was opened; a tail save keeps appended lines.
- [ ] A changed file is reported before any partial write, and every
      choice offered keeps the data.
- [ ] Reload for a partial document does something visible, or says why
      it can't.
- [ ] Red tests added for the edge cases, each failing on master for the
      bug's reason; green after the fix.
- [ ] `scripts/gates.sh` green, zero warnings.

## Affected files

- `src/app/services/file_size.rs` — `save_partial`, and where the range's
  identity is checked.
- `src/app/controllers/file.rs` — the save's `PartialFileInfo::Tail`
  branch (`end_byte` = size at save time), `reload_file`'s `is_partial`
  early return, `open_tail_content` / `open_chunk_content`.
- `src/app/domain/document.rs` — `PartialFileInfo` (what a part records at
  the open).
- `src/app/state.rs` — `check_and_reload_external_changes` for a partial
  document.

Actually changed: `src/app/services/file_size.rs`,
`src/app/domain/document.rs`, `src/app/controllers/file.rs`,
`src/ui/dialogs/readonly_viewer.rs`, `tests/fltk_main_thread.rs`,
`CHANGELOG.md`, and the scenarios `docs/pr/scenarios/partial-save-*.sh`
and `_partial-save-steps.sh`. `state.rs` needed no change: its focus
check calls `reload_file`, which now reloads a part.

## What was done

### Red run

The run is saved in `~/Code/personal/ferrispad-wt/T0209.saved/red-run.log`
(`6f6fd5b` plus the tests, through `scripts/gates.sh`,
`cargo test --test fltk_main_thread -- partial_save`). The fixture is
`SIX`, six lines of 7 bytes. Ten checks fail because of the bug they check:

- `partial_save_a_tail_keeps_lines_appended_after_the_open`: after "Keep
  Mine", the file ends at `line 6`: `appended 1`, `appended 2` are gone.
- `partial_save_a_tail_of_a_rotated_file_writes_nothing`: the old tail is
  written over the new file's end, `"rotated 1\nrotated 2\nrotated xline
  5\nline 6\n"`.
- `partial_save_a_tail_of_a_truncated_file_writes_nothing`: panic,
  `attempt to subtract with overflow` at `file_size.rs:191`
  (`end_byte - start_byte`, the size now minus the old start). A release
  build wraps instead, takes the tail path and writes past the file's
  end: the gap fills with zeros.
- `partial_save_a_chunk_after_a_line_inserted_before_it_writes_nothing`:
  written at the old offsets, `"line 0\nline 1\nxline 3\nline 4\nline
  4\n…"`.
- `partial_save_a_chunk_whose_own_bytes_changed_writes_nothing`: `LINE 3`,
  written by the other program, is overwritten.
- `partial_save_a_viewer_page_after_a_line_inserted_before_it_writes_nothing`
  (a page cut inside a line, as the viewer's Open cuts it):
  `"line 0\nlinxe 2\n…"`.
- `partial_save_a_part_saved_twice_keeps_its_range` (found while writing
  the tests): a chunk's end was never moved by a save, so a second save
  after a length change left a stray byte, `"xxline 2\nline 3\n\nline
  4"`.
- `partial_save_a_part_saved_as_another_file_is_that_whole_file` (found
  while writing the tests): Save As kept the tail's offset, so the next
  Ctrl+S on the copy hit the same overflow panic (a sparse file in
  release).
- `partial_save_reload_reopens_the_same_part`: Reload kept
  `"line 5\nline 6\n"`.
- The session check, `partial_save_a_restored_part_does_not_overwrite_the_file`:
  the restored tail became a whole document and its save wrote
  `"xline 5\nline 6\n"` over the whole file. It moved to T0211
  (orchestrator, 2026-12-16), not committed here.

Two guards pass before the fix and after:

- `partial_save_a_chunk_with_bytes_changed_after_it_saves_the_edit`;
- `partial_save_after_the_file_was_deleted_writes_nothing`.

`partial_save_a_changed_part_is_noticed_on_focus`, added with the fix,
fails on the old open (mutants M14, M15): a part never had a file time,
so the focus check skipped it, with no prompt and no reload.

### Simplified, not patched

One rule removes the class: **a part remembers the exact bytes it was read
from, and a save writes over them only while the file still holds them.**
That is the condition for losing nothing. Replacing bytes B with B' loses
nothing when the disk still holds B at the same place: everything before
and after is copied as it is. So:

- lines appended after the part are kept;
- a rotated or truncated file, a line inserted before the part, and a
  change inside it all change those bytes: the save is refused;
- bytes changed after the part do not matter: the save goes ahead
  (decision, orchestrator 2026-12-16; the guard above);
- the check runs at save time, whatever the focus check saw, so "Keep
  Mine" and a write just before Ctrl+S are covered too.

The changes:

- **`FilePart`** (`file_size.rs`): `start`, `end`, the SHA-256 of the
  bytes `start..end` (`sha2`, already a dependency), and `kind`, how to
  read it again: `Tail { lines }` or `Lines { first, last }`. It derives
  `Serialize`/`Deserialize` for T0211. `PartialFileInfo` is now
  `Full | Part(FilePart)`: the tail records its end at the open, so a tail
  and a range save the same way.
- **`save_partial(path, text, &FilePart) -> Result<FilePart,
  PartSaveError>`**:
  - `PartSaveError::Changed` when `end < start` (no more subtraction
    overflow), when the file is shorter than `end`, or when the SHA-256 of
    the bytes `start..end` on disk differs. The range is hashed in 1 MiB
    blocks: a part of hundreds of MB is never read into one buffer;
  - **same length:** the text is written in place;
  - **at most `IN_PLACE_SUFFIX` (8 MiB) after the part:** the text and the
    bytes after it are written from the part's start, in place, and
    `set_len` runs only when the file got shorter. It stays the same file,
    so a logger that still writes it keeps writing to it, and nothing is
    renamed over a file another program holds open (Windows);
  - **more after the part:** prefix, text and suffix go to a temp file that
    replaces the file, as before;
  - it returns the part as saved (same start, the text's end and SHA-256),
    which the controller stores.
- **The save** (`FileController::file_save`): nothing is written on a
  refusal, the document stays unsaved, and the user is told:
  - changed: "'app.log' changed on disk where these lines were read from,
    so nothing was saved. Use Save As to keep your edit in another file,
    or File > Reload to open the lines again (your edit will be lost)."
    `File > Reload` is the real menu path (`File/Reload`, `menu.rs`);
  - deleted: "'app.log' no longer exists, so nothing was saved. Use Save
    As to keep your edit in another file." A part is never written into a
    new file at its old offset (decision, orchestrator 2026-12-16).
  Both are the existing error popup (orchestrator: no choice dialog for
  now; the user decides on the montage).
- **Save As** of a part: the new file is that text, whole, so the
  document becomes `Full`.
- **One open for every part**, `open_part_content`, replaces
  `open_tail_content` and `open_chunk_content`. It takes the `FilePart`,
  names the tab from its kind (`app.log (tail)`, `app.log (lines 3-4)`),
  and records the file's mtime, which a part never had: the focus check
  now sees a part change on disk.
- **Reload** (`reload_file`): a part is read again by its kind,
  `read_tail` with the same line count or `read_chunk` with the same
  lines, and gets its new `FilePart`. The prompt's Reload and the silent
  reload of an unedited tab both go through it. The tab's name, which was
  how a part was recognised (`"(tail)"`), is no longer read.
- **The read-only viewer's Open** hands over a `FilePart` whose SHA-256 is
  of the page's raw bytes, and `Lines` from its line numbers, so its save
  follows the same rule and Reload reads those lines. How the page is cut
  and decoded stays T0210's.

### Known limits

- The check and the write are separate calls, with no file lock (none
  binds other programs portably). Bytes another program writes between
  them, a fraction of a millisecond, can be lost.
- A writer without `O_APPEND` keeps its own offset: after a save that
  changes the part's length, its next write lands where the old bytes
  were.
- The in-place write that changes the part's length is not atomic: a
  full disk (ENOSPC) or a crash in the middle can damage up to 8 MiB
  after the part. Accepted, as for `fs::write` of a whole file
  (ferrispad-a0's review).
- The temp-file path (more than 8 MiB after the part) still gives the
  file the default mode and owner of a new file. That was so before this
  ticket; a possible follow-up.
- A viewer page's `Lines { first, last }` is approximate: the page starts
  inside a line, and `last` is one past when the page ends with a `\n`.
  So its tab label can be off by one, and Reload reads the whole lines
  `first..=last`, not the page. How the viewer cuts and decodes its page
  is T0210's.
- A part whose file changed time is hashed again at the next focus (the
  settled check of C, and Reload). That is nothing for a tail, but a
  chunk of hundreds of MB can pause the window for a second or two;
  only after the file changed, and only at a focus (the orchestrator,
  at `d1eb5d3`).
- `same_file` counts a file it cannot open for reading (a write-only
  file) as the part's own, so Save As to such a file is refused with the
  own-file message. It fails closed by design; the case is rare.

### Tests added

- `src/app/controllers/file.rs`, FLTK checks (registered in
  `tests/fltk_main_thread.rs`), on a helper `OpenPart` that opens a part
  as the File Too Large dialog (or the viewer) does:
  the ten red checks above minus the session one, the two guards, and
  `partial_save_a_changed_part_is_noticed_on_focus`.
- `src/app/services/file_size.rs`, module `tests::identity`:
  - `a_changed_file_is_refused_and_left_as_it_is`: a line inserted
    before, a byte of the part changed, the file cut inside the part,
    emptied;
  - `a_reversed_range_is_refused_without_a_panic`;
  - `a_missing_file_is_not_created`;
  - `bytes_after_the_part_are_kept_and_the_saved_part_saves_again`;
  - `every_block_of_a_long_part_is_checked`: a 3 MiB part changed at its
    last byte;
  - `a_short_suffix_is_moved_in_place_and_a_long_one_rebuilt` (Unix): the
    inode stays up to `IN_PLACE_SUFFIX` bytes after the part, not one
    byte more;
  - `a_shorter_edit_leaves_nothing_behind`.
- The existing tail and chunk checks open through the new helper
  `open_kind`; their expected values are unchanged. The `save_partial`
  calls of T0208's lib tests pass a `FilePart`.

### Verification

- Green: `T0209.saved/green-run.log`, 18 FLTK checks
  (`partial_save tail_or_chunk past_the_last not_utf8`) and 28
  `file_size` lib tests.
- Mutants: `T0209.saved/run-mutants.py`, results in
  `T0209.saved/mutants.out`, each run's log in `mutant-M*.log`.
  All 16 are killed:

  | Mutant | Killed by |
  |---|---|
  | M1 no SHA-256 check | the chunk, own-bytes and viewer-page checks; `a_changed_file_is_refused…`, `every_block…` |
  | M2 no size check | `a_changed_file_is_refused_and_left_as_it_is` (cut inside the part) |
  | M3 no reversed-range check | `a_reversed_range_is_refused_without_a_panic` |
  | M4 only the first block hashed | `every_block_of_a_long_part_is_checked` |
  | M5 a shorter edit never cut | `a_shorter_edit_leaves_nothing_behind`, `bytes_after_the_part…` |
  | M6 the in-place limit exclusive | `a_short_suffix_is_moved_in_place_and_a_long_one_rebuilt` |
  | M7 always rebuilt | the same |
  | M8 in place without the suffix | the appended-lines, twice, reload and T0208 checks |
  | M9 the save returns the old part | `…saved_twice…`, `bytes_after_the_part…` |
  | M10 the saved part not stored | `partial_save_a_part_saved_twice_keeps_its_range` |
  | M11 Save As keeps the part | `partial_save_a_part_saved_as_another_file_is_that_whole_file` |
  | M12 a part not reloaded | `partial_save_reload_reopens_the_same_part` |
  | M13 the reloaded part not stored | the same (the save after the reload) |
  | M14, M15 a part opened (tabs on, off) with no mtime | `partial_save_a_changed_part_is_noticed_on_focus` |
  | M16 a tail reopened with another count | the tail checks |

  Not covered by a test: `set_len` running when the file grows too (no
  observable difference without a concurrent writer), and the viewer's
  callback itself (an FLTK modal; its request is built by the same
  `FilePart::new` as the checks' `Part::Page`).

### Review (ferrispad-a0, at `f206591`)

Changes requested; the rule itself held up. Red runs in
`T0209.saved/red-run-review.log`, each failing for the defect's reason:

- **A, blocking: Save As of a part could replace the whole file.** The
  refusal says "Use Save As", but a part's Save As suggested the file's
  own name (T0202); confirming it, `fs::write` replaced the multi-GB file
  with the part's lines.
  - `partial_save_save_as_of_a_part_suggests_a_name_of_its_own`:
    `left: "app.log"`, `right: "app (tail).log"`.
  - `partial_save_save_as_of_a_part_over_its_own_file_writes_nothing`:
    the file became `"xline 5\nline 6\n"`.
  - Fixed both ways. `Document::suggested_save_name` gives a part
    `part_save_name`: the file's stem, the part in brackets, the
    extension kept (`app (lines 2-10000).log`, `app (tail).log`,
    `Makefile (tail)`). And Save As of a part fails closed: a target that
    is the part's own file (`same_file`, any spelling and a hard link;
    see *Review, second round* for how it compares) is refused with "'app.log' is the file these lines were read
    from: saving them as 'app.log' would replace the whole file with
    them, so nothing was saved. Choose another name to keep your edit in
    another file." Nothing is written; the part stays a part, unsaved.
- **B: a failed reload repeated at every focus.** A reload of a part
  that fails (its newest lines gained a byte that is not UTF-8, which
  T0208 refuses) left the mtime, so the focus after the error popup
  reloaded and failed again. `partial_save_a_failed_reload_is_reported_once`:
  `left: [DocumentId(2)]`, `right: []`. Fixed: a part whose reload fails
  takes the file's mtime, so the error shows once per change. A whole
  file's failed reload is unchanged (it was not in this review).
- **C: an edited part of a live log was asked about at every focus.**
  `partial_save_an_edited_part_is_asked_about_only_when_its_bytes_changed`:
  `left: [DocumentId(2)]`, `right: []` after lines were appended. Fixed
  in `check_external_modifications` (now `&mut TabManager`): a dirty part
  whose own bytes are still on disk (`part_on_disk`, the same check as
  the save, `holds_part`) takes the new mtime without being reported.
  When its own bytes changed or the file got shorter than its end, it is
  still reported. An unedited part is always reported, so it reloads
  (`partial_save_an_unedited_part_of_a_grown_file_is_reported`).
- **D: tests for a0's surviving mutants.**
  `partial_save_a_reloaded_part_keeps_a_bom_only_at_byte_0` (a reload's
  `from_range(content, part.start == 0)`), and the deleted-file check now
  compares the whole message.
- **E:** a failed copy or rename in the temp-file path removes its
  `.ferrispad_save_` file; `drop`s both files before the rename (Windows
  renames no open file). The viewer-page check's comment was rewritten.
- **F:** the three limits above, under *Known limits*.

**Verification of the review.**

- Red: `T0209.saved/red-run-review.log` (A twice, B, C fail as quoted
  above, before their fixes).
- Green: `T0209.saved/green-run-review.log`, 24 FLTK checks and 33
  `file_size` and `document` lib tests; clippy `-D warnings` clean.
- Mutants: the same runner, now M1–M26, results in
  `T0209.saved/mutants-review.out`. M1–M16 are killed again after the
  review's changes, and all ten new ones are killed:

  | Mutant | Killed by |
  |---|---|
  | M17 a part's Save As suggests the file's own name | `partial_save_save_as_of_a_part_suggests_a_name_of_its_own` |
  | M18 Save As over the part's own file allowed | `partial_save_save_as_of_a_part_over_its_own_file_writes_nothing` |
  | M19 `same_file` compares paths only | the same (hard link, `./` spelling); `same_file_follows_the_file_not_the_spelling` |
  | M20 a failed reload keeps the old mtime | `partial_save_a_failed_reload_is_reported_once` |
  | M21 an edited part always asked about | `partial_save_an_edited_part_is_asked_about_only_when_its_bytes_changed` |
  | M22 an unedited part settled too | `partial_save_an_unedited_part_of_a_grown_file_is_reported`, `…a_failed_reload_is_reported_once` |
  | M23 a settled part keeps the old mtime | `partial_save_an_edited_part_is_asked_about_only_when_its_bytes_changed` |
  | M24, M25 a reloaded part always / never takes off a BOM | `partial_save_a_reloaded_part_keeps_a_bom_only_at_byte_0` |
  | M26 a deleted file gets the generic error | `partial_save_after_the_file_was_deleted_writes_nothing` |

  Not covered by a test: E's temp-file removal after a failed copy or
  rename (a rename failure cannot be caused portably in a test).

### Review, second round (ferrispad-a0 and the orchestrator, at `d1eb5d3`)

No code objection left except one, made a fix by the orchestrator: on
Windows `same_file` compared canonical paths, which miss a hard link, and
a miss fails open (Save As writes the part over the whole file).

- `same_file` now asks `same_file::is_same_file`: the device and inode on
  Unix, the volume serial and file index on Windows, one rule for both.
  The `same-file` crate (1.0.6) was already built through syntect's
  `walkdir`; it is now a direct dependency at the locked version, and
  `Cargo.lock` gains no package (only the line in FerrisPad's own
  dependency list).
- `is_same_file` opens both files for reading. So `same_file` first
  checks that both are regular files: a missing file, a FIFO or a device
  is never a part's file (`false`), and a FIFO is never opened, which
  would block the window until a writer came. An error from the compare
  other than not-found fails closed (`true`).
- The hard-link test runs on every OS now, not only Unix; two tests are
  new, `same_file_does_not_open_a_fifo` (with a 5 s timeout) and
  `same_file_fails_closed_when_it_cannot_compare` (a file with mode
  `0200`; it returns early when run as root, which reads it anyway).
- The limit on hashing at a focus, and the fail-closed one, are under
  *Known limits*.

Green: `T0209.saved/green-run-samefile.log`, 24 FLTK checks and 35 lib
tests; clippy `-D warnings` clean. Mutants, results in
`T0209.saved/mutants-samefile.out`, all killed:

| Mutant | Killed by |
|---|---|
| M18 Save As over the part's own file allowed (run again) | `partial_save_save_as_of_a_part_over_its_own_file_writes_nothing` |
| M19 `same_file` compares paths only (now: `a == b` instead of the identity check) | the same; `same_file_follows_the_file_not_the_spelling`, `same_file_fails_closed_when_it_cannot_compare` |
| M27 `same_file` fails open when it cannot compare | `same_file_fails_closed_when_it_cannot_compare` |
| M28 `same_file` opens what is not a regular file | `same_file_does_not_open_a_fifo` |

## User verification

- 2026-12-16: ferrispad-a0 approved PR #430 at head bb2f912; the user verified it and approved it ("ok 430"). The ticket moves to `3-done/`.

## Notes

- Origin: found by ferrispad-79 while implementing T0208 (listed there as
  out of scope); the user asked for this ticket on 2026-12-16.
- `is_partial` is detected from the tab's display name (`"(tail)"`,
  `"(lines "`). If the fix needs it, use `PartialFileInfo` instead.
  (Done: `reload_file` reads `PartialFileInfo`.)
- A whole file whose reload fails (it became non-UTF-8) still reloads and
  fails again at every focus: the same loop as B, outside this ticket's
  parts. A possible follow-up.
