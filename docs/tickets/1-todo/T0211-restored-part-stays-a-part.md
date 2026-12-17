---
id: T0211
title: A tail or a line range restored from the session stays a part, and its edits are never lost or saved over the whole file
status: todo            # todo | review | done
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
  `restored_part_clean_reopens_as_reload_does` FAIL (see *Red run*).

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

- [ ] A restored part is a part; its save goes through T0209's check.
- [ ] No restore path drops a part's edits silently or binds a part's
      text to the whole file.
- [ ] Old session files load, and their part entries lose nothing.
- [ ] Red tests added for the edge cases, failing on master for the bug's
      reason; green after the fix.
- [ ] `scripts/gates.sh` green, zero warnings.

## Affected files

- `src/app/services/session.rs` — `DocumentSession`: the part record.
- `src/app/controllers/session.rs` — `restore_data`: the too-large skip
  and the whole-file restore for a part; writing the record.
- `src/app/domain/document.rs` — `PartialFileInfo` / `FilePart` (T0209).

## Notes

- Origin: T0209's red 10, by ferrispad-79; split out by the orchestrator,
  2026-12-16. The test was written in T0209's worktree and kept in
  `T0209.saved/`, not committed.
