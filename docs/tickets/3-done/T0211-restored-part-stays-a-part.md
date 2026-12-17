---
id: T0211
title: A tail or a line range restored from the session stays a part, and its edits are never lost or saved over the whole file
status: done            # todo | review | done
created: 2026-12-16
severity: severe        # severe | moderate | minor   (for audit-derived tickets)
area: robustness        # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: [T0209]     # other ticket IDs that must land first
issue: 440               # GitHub issue number, filled when work starts
---

## Goal

A part of a large file (Open Tail, Open Lines, the read-only viewer's
Open) is saved in the session like any document. The entry holds the
file's path and, when it has unsaved edits, a temp copy of **the part's
text**. But it does not say that the document was a part. At restore
(`SessionController::restore_data`, `src/app/controllers/session.rs`):

- If the file is still too large to edit whole, the entry is **skipped**
  ("exceeds size limit", on stderr only). The part's unsaved edits are
  silently dropped.
- If the file is now under the limit (the user raised the limit, or the
  file shrank), the file opens **whole**, and `restore_unsaved_text` puts
  the part's text in its buffer as unsaved edits. The tab looks like the
  whole file, dirty. Ctrl+S then overwrites the **whole file** with the
  part's text: everything outside the part is lost.

Found by ferrispad-79 while writing T0209's red tests (its red 10:
`a_restored_part_does_not_overwrite_the_file`: a dirty tail, the session
saved, the limit raised, restore, Ctrl+S, and the file is
`"xline 5\nline 6\n"`). Split out of T0209 by the orchestrator to keep
that ticket small (2026-12-16).

## In scope

- The session entry records that a document is a part: its range, the
  digest of the bytes it was read from and how to reopen it (T0209's
  `FilePart`), with `#[serde(default)]` so older session files still
  load.
- A part with unsaved edits is restored as a part, with its recorded
  range and digest: its save goes through T0209's check, so it writes
  only if those bytes are still on disk, and otherwise refuses with
  T0209's message.
- A clean part is reopened as T0209's Reload does, or skipped as today
  when it can't be: decide and test.
- An entry from before this ticket whose document was a part (no part
  record; the display name differs from the path's file name, e.g.
  `"app.log (tail)"`) never binds its text to the file: its unsaved text
  comes back as an untitled tab, or another safe outcome that loses
  nothing.
- A part is never skipped silently with its edits: if it can't be
  restored as a part, the edits survive somewhere the user can see.
- Added by the orchestrator, 2026-12-17: one rule for the class, "unsaved
  text that can't be bound to its file comes back as Untitled". It also
  covers whole-file entries whose file is gone, unreadable or now too
  large to edit whole (they were skipped with their edits). A toast line
  says where the text went and why.
- Added by the orchestrator, 2026-12-17: one cap for every read of a
  part. `read_part` refuses a range over the editable limit, and every
  caller goes through it: Open Tail, Open Lines, the viewer's Open,
  Reload, and the restore of a clean part (skipped). The session file is
  untrusted input, and must not trigger an unbounded read. Each caller's
  message makes sense, and every new one is shot.

## Edge cases the tests must cover

- A dirty tail, the session saved, the file unchanged, restore: a tail
  tab with the edits; Ctrl+S writes them in place.
- The same with the file now **under** the limit: still a part, never the
  whole file.
- The same with the file still **over** the limit: the edits are not
  dropped.
- A dirty part whose bytes changed on disk between sessions (lines
  appended after a tail: allowed by T0209's rule; lines inserted before
  a chunk: refused): the edits are kept and the save does what T0209
  says.
- A dirty part whose file was deleted between sessions.
- An old session file (before T0209/T0211) with a part entry, dirty and
  clean.
- A part saved with Save As before the session was written: it is a
  whole file then (T0209), and restores as one.
- Auto-save every 30 s and the quit-time save write the part's record
  (no window where the record is missing).

## Out of scope

- How a partial save checks the file: T0209.
- The lossy decode of non-UTF-8 bytes: T0210.

## How to test

### Regression tests (red first)

```bash
FERRISPAD_GATES_CMD='nix develop --command cargo test --test fltk_main_thread -- restored_part' scripts/gates.sh
FERRISPAD_GATES_CMD='nix develop --command cargo test --lib -- an_old_entry_held_a_part a_part_was_read_as session' scripts/gates.sh
scripts/gates.sh                     # all of it
```

The checks (`src/app/controllers/file.rs`, `main_thread_checks`) save a
session from real tabs with `session_documents` (what the auto-save, the
save at quit and a session switch all write), read it back from its JSON,
and restore it with `SessionController::restore_data` into new tabs, the
editable limit at 100 MB (the file could open whole) or 0 (it is too
large).

- Before the fix, `restored_part_with_edits_saves_in_place` FAILS: after
  the restore and a save, the file is the tail's text alone
  (`left: "xline 5\nline 6\n"`); over the limit the entry is skipped and
  the save of the empty tab left opens Save As.
- Before the fix, `restored_part_after_lines_appended_keeps_them`,
  `restored_part_after_a_line_inserted_before_it_writes_nothing`,
  `restored_part_of_a_deleted_file_keeps_its_edits`,
  `restored_part_from_an_old_session_is_never_bound_to_the_file` and
  `restored_part_clean_reopens_as_reload_does` FAIL (see *Red runs*).
- Before the fix, `restored_file_with_edits_it_cannot_be_bound_to_comes_back_untitled`
  FAILS: the entry is skipped, an empty `Untitled` is left.
- Without the cap, `restored_part_clean_over_the_limit_is_skipped`,
  `restored_part_reload_over_the_limit_keeps_the_tab` and
  `a_part_over_the_cap_is_refused` FAIL.

### The real app (new-pr's `compare.sh`, `origin/master` vs the branch)

```bash
for s in session-restored-part session-restored-part-over-limit session-restored-part-old \
         session-unbound-edits open-tail-over-limit open-lines-over-limit reload-over-limit; do
  .claude/skills/new-pr/compare.sh docs/pr/scenarios/$s.sh ~/Code/personal/ferrispad-wt/uitest-T0211/$s --size 1280x720
done
```

Expected after the fix:

- `session-restored-part`: the tab is `generated-app-log.txt (tail)`.
  After its Save, the run's log says the file still has 200000 lines,
  with `xline 190001` (before: 10000 lines).
- `-over-limit`: the tail with its edit (before: the start page).
- `-old`: `Untitled` with the text (before: the whole file's tab holding
  only the tail).
- `session-unbound-edits`: `Untitled` with the text and the toast "The
  unsaved edits of notes.txt are in Untitled: the file no longer exists"
  (before: the start page).
- The three refusals show their messages (before: the 1.8 MB lines
  opened).

### Manual repro (a person at the keyboard, never an agent)

```bash
export XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d) XDG_CACHE_HOME=$(mktemp -d)
mkdir -p $XDG_CONFIG_HOME/ferrispad
echo '{"session_restore":"Full","large_file_warning_mb":1,"max_editable_size_mb":1}' > $XDG_CONFIG_HOME/ferrispad/settings.json
D=$(mktemp -d); seq -f 'line %06g' 1 200000 > $D/app.log; cp $D/app.log $D/orig.log
nix develop -c cargo run -- $D/app.log      # File Too Large → Open Tail
```

1. Type `x` in the tail, don't save, quit FerrisPad.
2. Raise the limit: edit `settings.json` to `"max_editable_size_mb": 10`.
3. Start FerrisPad again (no file argument): the session restores.
4. Expect the tab to be `app.log (tail)` with the `x`, and Ctrl+S to
   change only that line: `diff $D/orig.log $D/app.log` shows one line,
   `line 190001` → `xline 190001`, and `wc -l < $D/app.log` is 200000.
   Before: the tab was `app.log`, holding only the tail's lines, and
   Ctrl+S left `app.log` with the tail's 10,000 lines.

## Acceptance criteria

- [x] A restored part is a part; its save goes through T0209's check.
- [x] No restore path drops a part's edits silently or binds a part's
      text to the whole file.
- [x] Old session files load, and their part entries lose nothing.
- [x] Unsaved text that cannot be bound to its file comes back untitled,
      and a toast says where and why.
- [x] No part is read past the editable limit, whoever asks.
- [x] Red tests added for the edge cases, failing on master for the bug's
      reason; green after the fix.
- [x] `scripts/gates.sh` green, zero warnings.

## Affected files

- `src/app/services/session.rs`: `DocumentSession.part`, written by
  `session_documents`.
- `src/app/controllers/session.rs`: `restore_data` (one rule for unsaved
  text, the notice), `restore_part`, `was_a_part`.
- `src/app/services/file_size.rs`: `read_part` (moved here, capped),
  `read_tail` / `read_chunk` (capped), `FilePart::was_read_as`.
- `src/app/controllers/file.rs`: `viewer_part`, Open Tail, Open Lines and
  `reload_file` with the cap and their messages; the checks.
- `src/app/domain/document.rs`: `Document::set_part`, `part_label`
  (moved here).
- `src/app/state.rs`, `src/dispatch.rs`, `src/app/mcp/tools.rs`: the cap
  passed to Reload; the restore's toast.
- `tests/fltk_main_thread.rs`, `tests/session_roundtrip.rs`,
  `tests/active_doc_menus.rs`; `docs/pr/scenarios/` (seven scenarios).

## What was done

### Red runs

Saved in `~/Code/personal/ferrispad-wt/T0211.saved/`:

- `red-run.log`, on `f8331ab` (master) with the first tests: 6 failed
  for the bug's reason and 2 guards passed. Under the limit, the restored
  tail's save leaves the file as the tail alone (`left: "xline 5\nline
  6\n"`), with the appended line gone too. The chunk comes back as
  `app.log`, and the deleted file's part as an empty `Untitled`. The old
  entry is bound to the file, and the clean part comes back as the whole
  file.
- `red-run-over-limit-first.log`: the same run with the over-the-limit
  cases first. The entry is skipped (`[session] Skipping … exceeds size
  limit`), and the save of the empty tab left behind reaches Save As.
- `red-run-2.log`, on `d22adca`, with the tests of the orchestrator's
  second round (below). A whole file with edits whose file is deleted or
  too large comes back as an empty `Untitled`: its edits are lost. A clean
  part whose lines grew to 2 MB under a 1 MB limit is read whole. The
  guard for clean whole files passes.
- `red-run-cap.log`: the read caps checked by putting the old uncapped
  read back for that run only. 3 tests failed: the clean part over the
  limit is restored, a part's Reload over the limit reads it (no message),
  and `a_part_over_the_cap_is_refused`.

T0209's own red test (`T0209.saved/t0211-red-test-restored-part.rs`)
still fails on master after T0210 for the same reason. It became the
first case of `restored_part_with_edits_saves_in_place`.

### Simplified, not patched

- **The record.** `DocumentSession.part: Option<FilePart>` (T0209's
  type: byte range, SHA-256, kind). It has `#[serde(default,
  skip_serializing_if = "Option::is_none")]`, so older files load and a
  whole file's entry is unchanged. It is written by `session_documents`,
  the one place that builds entries for the auto-save, the save at quit
  and a session switch (`save_session`).
- **One restore rule for unsaved text** (the orchestrator, 2026-12-17:
  "unsaved text that can't be bound to its file comes back as
  Untitled"). The loop of `restore_data` now has four arms:
  - a part comes back as that part (`restore_part`);
  - a whole file is opened as before;
  - unsaved text that cannot be bound goes to one untitled branch, with
    the reason for the notice;
  - nothing unsaved and nothing to open is skipped, as before.

  The untitled branch now takes:
  - an untitled document, as before;
  - a part's edits from a session file written before this ticket;
  - a whole file's edits whose file is gone, unreadable or now too large
    to edit whole. These were skipped before, and their edits were lost.
- **`Document::set_part`.** Opening a part and restoring one both use it:
  the tab names the part and the save is T0209's partial save.
  `part_label` moved to `domain/document.rs`, and `read_part` to
  `services/file_size.rs`, so the session controller uses them as the file
  controller does.
- **One cap for every part read** (the orchestrator, 2026-12-17).
  `read_part(path, kind, max_bytes)` refuses a range longer than the
  editable limit with `ErrorKind::FileTooLarge`, before it reads more
  than a block past it. Every caller goes through it: Open Tail, Open
  Lines, the viewer's Open (whose own check before the read moved there),
  Reload, and the restore of a clean part.
  - `read_chunk` reads at most one byte past the cap.
  - `read_tail` counts the line ends that start a line (not the one
    that ends the file) and stops as soon as the tail's start is known: the
    line before the tail is never read. While the start is not read yet,
    it refuses as soon as it holds more than the cap. (The first version
    read on to the next line end once it held exactly the tail's line
    ends, so a giant line there was read whole: a0's review.)
  - A line before a range is skipped in 1 MiB blocks, never held whole.
  - The session file, which is untrusted input, cannot make FerrisPad
    read more than it edits.
- **`reload_file` takes the cap** as an argument. Its six callers pass
  `AppState::max_editable_bytes()`.

### Decisions

- A part with unsaved edits comes back with its **recorded** range and
  digest, however large the file is now and even when the file is gone:
  the save checks the file (T0209) and says what is wrong. If the session's
  text hashes to the recorded digest (an edit undone before the session
  was saved), the part comes back with nothing unsaved.
- A clean part is read again as Reload reads it. It is skipped (stderr
  only) when it cannot be read or is now over the limit: nothing is lost.
- An entry from before this ticket "held a part" when its tab's name is
  `<file> (tail)` or `<file> (lines …)` (`was_a_part`). With unsaved text
  it comes back untitled. Clean, it opens as before: the whole file if it
  fits, skipped if not. This was ferrispad-79's call, approved by the
  orchestrator.
- A part with unsaved edits whose **recorded** range is over the limit
  comes back untitled, with its reason in the notice (a0's review, the
  orchestrator's call, 2026-12-17): the session file is untrusted, and
  bound to such a range, the save and the focus check would read all of
  it. A part opened under a larger limit, lowered since, comes back the
  same way: its text is kept, unbound.

### Messages

All are new, except the viewer's, which is unchanged (its test checks
it word for word):

- **Toast at restore, for one tab:** "The unsaved edits of `<tab>` are in
  `<Untitled n>`: `<reason>`". The reason is one of:
  - "the file no longer exists";
  - "the file is now too large to edit whole (`<size>`)";
  - "the file could not be read (`<error>`)";
  - "the session did not record which lines of the file they were";
  - "the lines they were made on are more than the `<max>` FerrisPad
    edits at once".
- **Toast at restore, for several tabs:** "The unsaved edits of `<n>`
  tabs are in Untitled tabs: their files could not take them back".
- **Open Tail and Open Lines:** "`<The last 10000 lines | Lines A-B | Line
  N>` of '`<file>`' `<hold | holds>` more than the `<max>` FerrisPad edits
  at once, so `<they were | it was>` not opened.\n\nUse Open Lines with a
  smaller range."
- **Reload:** "… now `<hold | holds>` more than the `<max>` FerrisPad
  edits at once, so `<they were | it was>` not reloaded: the tab keeps
  the lines it had."

### Known limits (follow-ups)

- The Reload of a **whole** file reads it whole, whatever its size now.
  This is unchanged: it was not part of the cap's scope (parts).
- `read_temp` reads a session temp file whole, as it always did for every
  entry.
- A part and the whole file at the same path share one session identity
  (T0101's `file_path`). Two instances that both have one of them open
  may drop the other's *clean* entry ("once in the session is enough").
  No text is lost.

### Tests added

Checks on the FLTK main thread (`tests/fltk_main_thread.rs`). They save
a session from real tabs with `session_documents`, read it back from its
JSON and restore it with `restore_data`. The limit is either 100 MB, or
1 MB with the file padded past 1 MB.

- `restored_part_with_edits_saves_in_place`: a tail, a range and a viewer
  page, under and over the limit, saved in place. They come back again
  after a second session, and keep their temp file.
- `restored_part_with_its_edit_undone_is_unedited`.
- `restored_part_after_lines_appended_keeps_them`.
- `restored_part_after_a_line_inserted_before_it_writes_nothing`.
- `restored_part_of_a_deleted_file_keeps_its_edits`.
- `restored_part_from_an_old_session_is_never_bound_to_the_file`, with its
  notice.
- `restored_part_from_an_old_session_clean_opens_whole` (guard).
- `restored_part_clean_reopens_as_reload_does`: Full and SavedFiles,
  under and over the limit.
- `restored_part_saved_as_another_file_is_that_file` (guard).
- `restored_file_with_edits_it_cannot_be_bound_to_comes_back_untitled`:
  the file deleted or grown past the limit, with its notice.
- `restored_file_without_edits_it_cannot_be_bound_to_is_skipped` (guard).
- `restored_part_clean_over_the_limit_is_skipped`.
- `restored_part_reload_over_the_limit_keeps_the_tab`, with its message.
- `restored_part_recorded_over_the_limit_is_never_bound_to_the_file`, with
  its notice (review).

An integration test, `tests/session_restore_notice.rs` (review): the real
`AppState` restores a session whose file was deleted, and sends the notice
as one Warning toast.

Lib tests:

- `a_part_over_the_cap_is_refused`;
- `a_part_was_read_as_its_own_bytes_only`;
- `an_old_entry_held_a_part_when_its_tab_had_a_parts_name`;
- `a_part_over_the_limit_is_refused_by_name`;
- `a_tail_never_reads_the_line_before_it` (review): a tail after a 64 MiB
  line, read or refused, reads at most 3 MiB (`read_tail_from`, a seam
  over any `Read + Seek`, counts the bytes).

### Mutants (on `d22adca`)

Saved in `mutants-d22adca.out`, with `m211-*.log`.

- **Killed (7):** dropping `set_part`, marking every restored part as
  edited, `was_a_part` always false, no record written (Full or
  SavedFiles), the old-entry guard, and "lines" never recognised.
- **Survived (1):** not keeping the temp file's identity. An assertion
  now checks it (`restored_temp_file`).
- **Removed:** the length check in `was_read_as`, which the SHA-256
  already covers.

### Review (a0, on `3af9b48`) and its red runs

`T0211.saved/red-run-review.log`, before the fix (`14a33d7`):
- `a_tail_never_reads_the_line_before_it`: "tail(2) of 67108864 a +
  [10, 97, 98, 10, 99, 100]: 67108870 bytes read, more than 3145728";
- `restored_part_recorded_over_the_limit_is_never_bound_to_the_file`:
  the tab was bound to `…/app.log`, where `None` was expected.

Mutants on `14a33d7`, all caught (`m441-R9/R10/R11.log`):
- R9, `read_tail`'s early refusal removed: "67108868 bytes read";
- R10, the notice never sent as a toast (`state.rs`):
  `session_restore_notice` fails;
- R11, the guard on a recorded range over the limit removed.

### Montages

In `~/Code/personal/ferrispad-wt/uitest-T0211/<scenario>/`, `origin/master`
(`f8331ab`) against the branch at `14a33d7` (the later commits are docs
only), light and dark, 1280x720; `session-unbound-edits-many` shows the
toast for several tabs. The first shots, at `d22adca` and `006cbdf`, are
in `uitest-T0211/old/`. Each was read edge by edge: no clipping, no overlap. The
Reload refusal has no "before" (master reloads without a word): its shots
are in `after/refused-*.png`.

### Verification

The pre-commit gates passed on `d22adca`, `006cbdf` and `27c6061`. The full
gates on `27c6061` (`T0211.saved/gates-final.log`): fmt and clippy
`-D warnings` clean, 1217 tests passed, 0 failed, 4 ignored as on master
(lib 945, `fltk_main_thread` 114).

The presentation: `docs/pr/1.0.0/PR-441-restored-part-stays-a-part.html`.

## User verification

- 2026-12-17: ferrispad-a0 approved PR #441 at head b7a4e6a; the user verified it and approved it ("ok 441"). The ticket moves to `3-done/`.

## Notes

- Origin: T0209's red 10, by ferrispad-79; split out by the orchestrator,
  2026-12-16. The test was written in T0209's worktree and kept in
  `T0209.saved/`, not committed.
