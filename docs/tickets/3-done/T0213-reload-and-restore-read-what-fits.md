---
id: T0213
title: Reloading a whole file and restoring unsaved edits read only what FerrisPad can edit, and a failed reload is reported once
status: done          # todo | review | done
created: 2026-12-17
severity: moderate      # severe | moderate | minor   (for audit-derived tickets)
area: robustness        # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: []          # other ticket IDs that must land first
issue: 466
---

## Goal

Three reads of a whole file skip the checks that File > Open and the
session restore make (T0210, T0211):

1. **Reload of a whole file** (`FileController::reload_file`, the
   `PartialFileInfo::Full` branch) is a bare `fs::read_to_string`. A file
   that grew past the editable limit after it was opened is read whole
   and loaded into the tab. Past 1.9 GiB that is more than FLTK's buffer
   takes (32-bit positions). Between the warning size and the limit, it
   is read as UTF-8 only, while Open and the restore read that band
   lossily and mark it (T0210).
2. **A failed reload of a whole file is shown again at every focus.** On
   an error, only a part stores the file's new mtime (T0209). A whole
   file keeps its old one. `check_external_modifications` then finds
   it changed again at the next focus, reloads, fails, and shows the
   same error again until the file changes back. Causes: a file made
   unreadable, or one that is now not UTF-8.
3. **The unsaved text of a session** (`session::read_temp_file_in`) is a
   bare `fs::read_to_string` too:
   - it has no size limit;
   - it does not check the file type: a FIFO with a `*.tmp` name would
     block the startup;
   - when the read fails, the entry is restored without its edits. Then
     `cleanup_orphaned_temp_files` probably deletes the temp file at the
     next save, so the edits are lost without a word. **Check this with
     the red test.**

## In scope

- **One reader for a whole file** with no dialog: the size check, then
  the lossy and marked read of the Large band, or the UTF-8 read below
  the warning size. Today the session restore holds it inline
  (`controllers/session.rs`, the whole-file arm). Make it a helper, used
  by the restore and by the Reload of a whole file.
- **A whole file now over the limit is not reloaded.** The tab keeps its
  text, with a message that matches the part's T0211 message, for
  example "'app.log' is now larger than the 1.0 MB FerrisPad edits at
  once, so it was not reloaded: the tab keeps the text it had."
- **A failed reload stores the file's mtime for every tab**, whole files
  as well as parts: the error shows once per change. Remove the
  `is_part` condition and keep one rule.
- **A Save after a failed reload never silently overwrites the changed
  file.** Check what Save does today, once the stored mtime equals the
  disk's while the tab still holds the old text. If it would write
  without a question, the tab remembers that the disk was not reloaded,
  and Save asks, as "File Changed on Disk" does.
- **`read_temp_file_in`:**
  - it reads only a regular file, at most `FLTK_BUFFER_LIMIT` bytes.
    Use the hard limit, not the `max_editable_size_mb` setting: lowering
    the setting must never drop edits saved under a higher one;
  - when the temp file cannot be read, it is kept on disk and referenced
    by the session;
  - the user gets a Warning toast, like the T0211 notices, for example
    "The unsaved edits of notes.txt could not be read back: they are
    kept in the session folder".

## Out of scope

- A Normal-band (below the warning size) file that is not UTF-8. Open
  refuses it today, and the Reload refuses it the same way. Only the
  repeated error changes.
- The part's Reload and its limit: T0211 did that.
- Any new dialog at startup.

## How to test

### Regression tests (red first)

```bash
nix develop -c cargo test reload_of_a_whole_file    # Linux host
scripts/linux-container.sh -- nix develop -c cargo test reload_of_a_whole_file   # macOS host
nix develop -c cargo test read_temp
```

- `reload_of_a_whole_file_over_the_limit_keeps_the_tab`: open a 2 KiB
  file with a 1 KiB limit set after the open (or grow the file past
  `max_bytes`), then `reload_file`. Before the fix the tab holds the new
  bytes. After the fix it holds the old text, with the message.
- `reload_of_a_whole_large_file_reads_it_as_open_does`: a Large-band file
  with one 0xFF byte. Before: "Error reloading file: stream did not
  contain valid UTF-8". After: U+FFFD, and the `not_utf8` mark set.
- `a_failed_reload_of_a_whole_file_is_reported_once`: the file becomes
  not UTF-8 (Normal band). Call `check_external_modifications`, then
  `reload_file`, twice. Before: reported twice. After: once.
- `a_save_after_a_failed_reload_asks`: the shape follows what the
  investigation of Save finds. Through the `save_with` seam, never a
  real modal: T0210's tests hung on one.
- `read_temp_refuses_a_fifo` (unix, with a 5 s timeout thread like
  `same_file_does_not_open_a_fifo`), and
  `read_temp_refuses_more_than_the_buffer_limit`: use a test seam for the
  limit, and never write 1.9 GiB.
- `unreadable_unsaved_edits_are_kept_and_announced`: the temp file is
  unreadable (mode 000, skipped when root). Restore, then save the
  session: the file is still there, and a Warning toast was sent.
  Before the fix: the file is gone after the save. If it is not, say so
  in the ticket and keep only the toast.

### Manual repro

1. On Linux, run `XDG_CONFIG_HOME=$(mktemp -d) nix develop -c cargo run`
   (a person at the keyboard).
2. Open a small text file, then from a shell run
   `printf '\xff' >> file`, and switch to another window and back three
   times.
3. Expect one error. Before the fix, there is an error at every switch.

## Acceptance criteria

- [x] A whole file over the limit is never read whole at a Reload: the
      tab keeps its text and says why.
- [x] A Large-band whole file reloads as it opens: lossy and marked.
- [x] A failed reload, of a part or a whole file, is reported once per
      change of the file.
- [x] No Save writes over a changed file the tab did not reload without
      asking.
- [x] A temp file that is not a regular file, or over the hard limit, is
      never read, and its edits are kept and announced, not deleted.
- [x] Each regression test failed before the fix, for the bug's reason
      (recorded here); the gates are green.

## Affected files

- `src/app/controllers/file.rs`: `reload_file` (the whole-file read and
  the error arm).
- `src/app/controllers/session.rs`: the whole-file read, moved into the
  shared helper; the handling of a temp file that could not be read.
- `src/app/services/session.rs`: `read_temp_file_in`, and possibly
  `cleanup_orphaned_temp_files`.
- `src/app/services/file_size.rs`: the helper, if it lives there.

## Notes

- Origin: follow-ups from the reviews of T0209 (the repeated error) and
  T0211 (the uncapped reads).
- `fs::read_to_string` of the Normal band is kept on purpose: Open
  refuses those files as well.

## What master did when the work started (2026-12-27, `463c7bf`)

T0221 (#455) changed the same code after this ticket was written. Each
point was checked with its red test:

1. **Reload of a whole file.** Partly done by T0221: text over the limit is
   refused before it reaches the tab, and a Large-band file reloads as it
   opens, U+FFFD and the mark included, in the tab's encoding
   (`reload_of_a_whole_large_file_reads_it_as_open_does` passes on master
   and stays as a guard). Still wrong: the whole file was read into memory
   before the refusal.
2. **The repeated error.** T0221 fixed it for the size refusal only. Any
   other failure (no permission, a folder in its place) was still shown at
   every focus. "Now not UTF-8" is no longer a failure: such a file
   reloads, marked.
3. **The unsaved text of a session.** Nothing was done. What happened to
   the temp file depended on who wrote its entry (measured, three restarts
   with a save after each):
   - by an instance that is gone, the usual restart: the file and its
     entry **stayed**, without a word, but the file they belong to opened
     in one more tab at each restart (1, 2, 3 tabs);
   - by this same instance (another session opened, then this one again):
     the next save **deleted** the edits.
4. **Save after a failed reload.** Save never looks at the disk's mtime: it
   replaced the changed file without a question.

## The red tests (on master, before the fix)

```
read_temp_refuses_more_than_the_buffer_limit
  5 bytes were read under a limit of 4
read_temp_refuses_a_fifo
  assertion `left == right` failed: the FIFO was opened and blocked
  left: Err(Timeout)   right: Ok(true)
reload_of_a_whole_file_over_the_limit_keeps_the_tab
  the refused reload read 4194408 bytes of a 4194304-byte file
a_failed_reload_of_a_whole_file_is_reported_once
  assertion `left == right` failed: the next focus reloads and fails again
  left: [DocumentId(1)]   right: []
a_save_after_a_failed_reload_asks
  assertion `left == right` failed: Save replaced the changed file
  left: "xold\n"   right: "longer than the limit\n"
unreadable_unsaved_edits_are_kept_and_announced
  restart 1: the user is not told
  left: None   right: Some("The unsaved edits of bom.txt could not be read back: ...")
```

The two `read_temp` tests ran against master's reader with the new limit
parameter added and ignored, so that they compile.

## What was done

- `read_whole(path, max_bytes)` (`file_size.rs`): the one reader of a whole
  file with no dialog. It refuses what is not a regular file before opening
  it, a longer file by its size, and stops at the limit when the file grows
  while it is read. The Reload, the session restore of a whole file, and
  the unsaved text of a session use it. The decoding stays T0221's
  `FileText::from_bytes`, so the encoding of a tab or a session entry is
  kept.
- **Reload** (`read_again`): a whole file over the limit says "'app.log' is
  now larger than the 1.0 MB FerrisPad edits at once, so it was not
  reloaded: the tab keeps the text it had." One rule for every failed
  Reload, whole file or part: the tab takes the file's mtime, so the error
  shows once per change. A deleted file is the exception: the mtime stays,
  so the next focus still notices the deletion and marks the text unsaved.
- **Save after a failed Reload:** `Document::reload_failed` is set when a
  Reload fails and the file did change. Save and Save with Encoding then
  ask "File Changed on Disk", with Save Anyway and Cancel, Cancel being the
  default. A load or a save clears it. A part is not asked about: its save
  already checks its own bytes (T0209).
- **The unsaved text of a session:** `read_temp_file_in` says "nothing
  there" apart from "there, but not readable" (not a regular file, over the
  editor's own limit, not UTF-8, no permission). In the second case the
  toast says so, and every later save keeps the temp file and its entry,
  whoever wrote it. The file itself opens in one tab, however many restarts
  follow. When other edits came back as Untitled in the same restore, one
  toast counts both.

## Limits, on purpose

- The toast shows at every start until the temp file can be read again, or
  the tab is closed and its edits are discarded.
- When the temp file can be read again (somebody repaired it), the file
  opens in two tabs: the one with the edits, and the clean one that stood
  for the file meanwhile. Nothing is lost; closing the clean tab ends it.
  Leaving the clean entry out of the session would lose its place among the
  tabs.
- **Out of scope:** a file that is deleted and then created again by another
  program before the window gets the focus is overwritten by Save without a
  question. What Save checks before it writes is being decided separately.
- `reload_failed` is not written in the session. Edits restored after a
  restart are bound to the file as it is then, as before.

## Review fixes (2026-12-27)

The review of PR #469 at `c00196b6` asked for these. Each has its red test,
run on that commit:

```
a_folder_unreadable_for_a_moment_does_not_lose_the_file        (B1)
  a later change was not noticed      left: []   right: [DocumentId(1)]
closing_a_tab_with_unread_edits_can_discard_them               (B2)
  the question: asked 0 times instead of 1
an_entry_whose_temp_file_is_gone_restores_once                 (B3)
  tabs of bom.txt over four restarts, closed after the third
  left: 1, 2, 3, 3   right: 1, 1, 1, 0
a_save_never_opens_a_fifo                                      (N1)
  the FIFO was written
a_part_does_not_open_a_fifo                                    (N1)
  ["part_on_disk", "read_tail", "read_chunk"] opened the FIFO
```

(B2 had no code to call: its test ran against an empty `close_unread_in`.)

- **B1, a regression of this ticket.** When the folder could not be read for
  a moment, a failed Reload left the tab without an mtime, and the focus
  check skips such a tab for ever. Now the tab keeps its old mtime and
  `Document::unreachable_told` remembers that this failure was told. The
  check goes on when the file is back, and a Save that finds the file
  changed meanwhile asks. "Keep Mine" uses the same rule
  (`Document::change_told`).
- **B2.** Closing the tab that stands for unreadable edits asks "The unsaved
  edits of 'notes.txt' could not be read back. ... Discard them for good?",
  with **Keep Edits** (Enter, Escape) and **Discard Edits**. Discarding
  deletes the temp file and its entry. Kept, the tab may come back. Edits
  of an untitled tab have no file to open: an empty Untitled tab stands for
  them, so they can be discarded too.
- **B3.** An entry whose temp file is gone has no edits left: its file opens
  as one clean tab, without a toast, and the next save drops the entry
  (unless another instance has written the temp file again).
- **N1.** Save and Save As refuse a target that exists and is not a regular
  file: "'notes.txt' is not a regular file, so nothing was saved."
  `read_whole`, `read_tail`, `read_chunk` and `part_on_disk` open a file
  through one helper, `open_regular`, which refuses the same. `save_partial`
  is unchanged: Save checks before it is called.
- **N4.** Two tests for the mutants that survived:
  `read_whole_refuses_a_file_longer_than_its_size` and
  `a_save_after_a_failed_reload_asks_only_when_it_would_replace`. Each
  mutant was put back by hand and fails now: `take(max_bytes)` without the
  `+ 1`, no check for a part, a question for a file that is gone, the mtime
  dropped when the file is out of reach.

## Second review fixes (2026-12-27)

The second review, at `98e8f904`, confirmed the fixes above and found one
blocking point in the empty Untitled tab. The red tests, on that commit:

```
closed_files_leave_the_session_when_an_empty_tab_is_left       (B4)
  Draft: the entries left
  left: ["bom.txt", "other.txt", "Untitled"]   right: ["Untitled"]
an_opened_file_does_not_replace_the_tab_of_unread_edits        (N5)
  (way, unread edits): the empty tab
  left: [("whole", true), ("large", true), ("part", true)]   right: []
```

- **B4.** With only the empty tab of unreadable edits left, the save took
  the session for one with nothing in it and wrote nothing: a file saved and
  closed came back as its old draft. Now a FerrisPad that restored
  unreadable edits, or discarded some, always writes its session. One rule
  covers both: after Discard Edits, the closed files stayed too when an
  ordinary empty tab was left. Otherwise an ordinary empty Untitled tab
  leaves the session as it is, as on master.
- **N5.** One helper, `TabManager::lone_empty_untitled`, says which tab an
  opened file may replace, and leaves out the one that stands for unreadable
  edits. The three opens and the start page use it instead of four copies.
- **N6.** `unread_edits_are_discarded_only_while_they_are_unreadable` covers
  three conditions that no test needed: edits written again by another
  FerrisPad stay, edits repaired meanwhile are not asked about, and a tab
  already open for the file carries them. Each was removed by hand, and so
  was B4's condition on discarded edits: the tests fail each time.
- **N7.** The page's recipe names the one folder it writes in, and stops when
  the variables are not set.

## How to test (as run)

1. One test: `FERRISPAD_GATES_CMD='nix develop -c cargo test <name>'
   scripts/gates.sh`, with the names above, and
   `a_restore_notice_is_one_line_that_counts_both_kinds`.
2. By hand, in a throwaway config
   (`XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d) nix develop -c cargo run`):
   - open a small text file; from a shell run
     `echo more >> file; chmod 000 file`; switch to another window and back
     three times: one error (before: one at every switch);
   - `chmod 644 file`, type a character, File → Save: "File Changed on
     Disk" asks. Cancel leaves the file as it is; Save Anyway replaces it.
   - `rm file; mkfifo file`, type a character, File → Save: refused with a
     message (before: the window froze).
   (The manual repro above, with `printf '\xff'`, no longer fails: since
   T0221 the file reloads, marked.)

## Runs (2026-12-27, Linux x86_64)

- A refused Reload of a 4 MiB file under a 1 MB limit: 4 194 408 bytes read
  before; the test now fails at 2 MiB or more.
- Screenshots (new-pr `compare.sh`, light and dark):
  `reload-failed-save.sh` (fonts 16 and 18; `notes.txt` after File → Save
  and Cancel: 61 bytes before, the old text; 1 200 060 after, untouched),
  `reload-failed-once.sh` (the error at 3 of 3 focuses before, 1 of 3
  after), `session-unread-edits.sh` (font 16),
  `session-unread-edits-many.sh` (font 18).
- After the review: `session-unread-discard.sh` (light and dark, fonts 16
  and 18; the temp file stays after Enter and is gone after Discard Edits)
  and `save-to-a-fifo.sh` (light and dark).
- `scripts/gates.sh`: green (the library's 1013 tests and 1
  ignored, the 144 main-thread checks).

## Approved (2026-12-28)

The user approved the PR, with the "Keep Edits / Discard Edits" question,
and its merge.
