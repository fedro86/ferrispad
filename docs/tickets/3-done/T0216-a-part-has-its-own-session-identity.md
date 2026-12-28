---
id: T0216
title: A part of a file has its own identity in the session, apart from the whole file and other parts
status: done            # todo | review | done
created: 2026-12-17
severity: minor         # severe | moderate | minor   (for audit-derived tickets)
area: robustness        # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: [T0213, T0215]          # other ticket IDs that must land first
issue: 472
---

## Goal

A session entry's identity (`session::session_identity`, T0099/T0101)
is its file path, or the temp file of an untitled document. T0211 gave
an entry a `part`, but the identity still ignores it. So the tail of
`app.log`, the lines 1–100 of `app.log` and the whole `app.log` are
one identity in the session merge and in the ownership of copies. Two
effects follow from the code. Each must be shown by a red test before
it is fixed:

1. **The merge drops a part of another instance.** `merge_and_persist`
   keeps a clean entry of another instance only if this instance has no
   entry with its identity (`(Some(_), None) => !our_ids.contains(&id)`).
   Say instance B has a clean tail of `app.log`, and instance A has the
   whole `app.log` or another range of it. A's save then drops B's
   tail, and B's tab does not come back at the next restore.
2. **A closed copy comes back.** `SessionOwnership` marks an adopted
   copy `(identity, owner)` as closed when its identity is no longer
   among this instance's documents. Close an adopted part of `app.log`
   while a tab of the whole `app.log` stays open: the identity is
   still there, so the copy is never marked closed. The merge writes it
   back, and the closed tab returns at the next start: the class of bug
   T0101 fixed.

## In scope

- **The identity names the part**: the path for a whole file, and the
  path plus the part's kind for a part. For example `app.log` and
  `app.log#tail` / `app.log#lines 1-100`, in a form that no path can
  produce. Every caller of `session_identity` takes it from there: the
  ownership, the merge, and the restore's `keep_identity`.
- **A restored tab replaces its entry**, with unsaved edits or without
  (added after the review of #475, accepted by the coordinator). The
  restore remembered an entry of an instance that is gone only when its
  tab came back with edits. An entry whose tab came back clean, or under
  another identity, was then replaced and closed by nobody, and its tab
  came back once more at every start. The reason to do it here: it is the
  same record this ticket changes, it decides whether effect 2 is fixed,
  and T0215 renames line ranges at the restore. It holds for whole
  files too, where `master` has the same defect. An entry of an instance
  that is still running is not taken.
- **A restored tab saves its edits to a temp file of its own** (added after
  the second review of #475). Two FerrisPads started within about 0.3 s
  restore the same entry, and both kept its temp file's name: the last one
  to save wrote over the other's unsaved edits. `master` does this too. It
  is fixed here because the name was kept only so that the merge would
  recognise the entry, and the record of restored entries above now does
  that.
- **The part's kind, not its bytes.** A tail that grows keeps one
  identity: the kind (`Tail { lines }`, `Lines { first, last }`) counts,
  not the text. The kind is set when the tab opens (T0209); T0215 may
  shorten a range that goes past the end of the file.
- **Old sessions.** An entry without `part` keeps the bare path, so a
  session written before this change merges and restores as before.

## Out of scope

- Temp file names: they already hash the document id and the instance
  (T0099), so two tabs of one path never share a temp file.
- Two tabs of the same part of the same file in one instance. Open Tail
  and Open Lines always add a tab, also when the same part is already open
  (`open_part_content`), and this ticket does not change that. Focusing
  the open one would be a separate ticket.

## How to test

### Regression tests (red first)

```bash
nix develop -c cargo test session_identity   # Linux host
```

- `session_identity_a_foreign_part_survives_our_whole_file`: the
  existing session file holds B's clean tail of `/x/app.log`. A saves
  with the whole `/x/app.log`. Before the fix, B's entry is gone from
  the merged file. After, it is kept.
- `session_identity_a_closed_part_stays_closed`: the whole file and its
  tail are open. A letter is typed in the tail and undone; quit without
  saving; start; close the tail; quit; start. Before the fix, the tail is
  back. After, it is not.
- If effect 2 does not reproduce as described, record why, and keep
  only effect 1's test and fix.
- `session_identity_old_session_upgrades_cleanly` (T0099) stays green,
  and a new case adds an entry without `part`.

## Acceptance criteria

- [x] A whole file and its parts, and two different parts, are distinct
      identities in the merge and in the ownership.
- [x] A session from before T0211 restores and merges exactly as before.
- [x] Each red test failed before the fix, for the bug's reason
      (recorded here); the gates are green.

## Affected files

- `src/app/services/session.rs`: `session_identity`, the merge, and
  `SessionOwnership`'s callers.
- `src/app/controllers/session.rs`: the identities passed to
  `keep_identity` (`path` today, for a part too).
- Since the third review: `src/app/infrastructure/atomic_file.rs`
  (`write_atomic`, from `src/app/domain/settings.rs`).

## Notes

- Origin: a follow-up from T0211. The identity rule is T0099/T0101's;
  the part arrived later.
- Two instances with parts of the same file are rare, which is why the
  severity is minor; but the effect is a lost or returning tab, which
  T0101 treated as a bug.

## What the base did when the work started (2026-12-27, T0213 at `c00196b`)

Each point was checked with its red test:

1. **Effect 1 (the merge drops another instance's part):** still there,
   as described.
2. **Effect 2 (a closed copy comes back):** still there, and a user sees
   it. Open the whole file and its tail, type a letter in the tail, undo
   it, quit without saving, start, close the tail, quit and start: the tail
   is back. The undone edit leaves an entry with a temp file, and its tab
   comes back clean. (An earlier version of this ticket said that a user
   does not see it, because the session is saved right after the restore.
   That is true only of a tail without such an entry.)
3. **New since the ticket was written:** T0213 lets one tab stand for a
   file whose unsaved edits cannot be read back. It looked for that tab by
   path, so with the whole file open, a tail with unreadable edits did not
   open.
4. T0221 (encodings) changed nothing here: an entry's `encoding` is not
   part of its identity.

## The red tests (before the fix)

```
session_identity_a_foreign_part_survives_our_whole_file
  assertion `left == right` failed: A's save 1: B's tab left the session
  left: [None]   right: [None, Some(Tail { lines: 100 })]
session_identity_a_closed_part_stays_closed
  left: ["bom.txt", "bom.txt (tail)"]   right: ["bom.txt"]
session_identity_an_unread_part_opens_next_to_the_whole_file
  left: ["bom.txt"]   right: ["bom.txt", "bom.txt (tail)"]
```

## What was done

- `session::file_identity(path, part)`: the path alone for a whole file;
  for a part the path, a NUL (which no path holds) and the kind,
  `tail <lines>` or `lines <first>-<last>`. `session_identity` uses it, so
  the merge and the ownership tell parts apart.
- The restore records every entry it takes over (see *The review of #475*
  below), so `keep_identity` is gone.
- Edits that are not restored (T0213: unreadable, or their temp file is
  gone): the tab that stands for them is one on the same part, no longer any
  tab with the same path. After the merge of `98e8f904` this is one call,
  `find_same_file`, in the one place where T0213 looks the tab up.
- The identity is only in memory. The session file's format is unchanged.

## The merge of T0213's review fixes (2026-12-27, `98e8f904`)

T0213 now also lets one tab stand for an entry whose temp file is gone, and
asks, when a tab closes, whether to discard the unreadable edits it stands
for. Both found the tab by path. Resolved with T0213's restore loop and this
ticket's lookup in it. `merge_and_persist` needed nothing by hand: T0213
drops such an entry by its temp file, which a part and its file never share.

Three tests cover the whole file and its tail with the edits on either one,
in either order in the session. Red with the lookup by path:

```
session_identity_an_unread_part_opens_next_to_the_whole_file
  left: [("bom.txt", 1)]   right: [("bom.txt", 0), ("bom.txt (tail)", 1)]
session_identity_a_part_whose_edits_are_gone_keeps_its_tab
  left: [("bom.txt", 0)]   right: [("bom.txt", 0), ("bom.txt (tail)", 0)]
session_identity_discarding_a_parts_edits_keeps_the_whole_file
  closing bom.txt asked: The unsaved edits of 'bom.txt (tail)' could not be
  read back. ...
```

(The number is how many unreadable edits a tab stands for.) The first two
also restart three times, with a save after each.

## The review of #475 (2026-12-27, at `3f3ff71f`)

One rule answers its points 1 and 6: **the restore records every entry whose
tab it brings back, with edits or without, and each save drops the recorded
entries.** The open tab is what the save writes; a closed one is not
written.

- An entry is recorded by its temp file, or by its identity when it has
  none (`session::entry_key`), together with its owner, as they were in the
  session: the tab's own identity can change and still replace it.
- Not recorded: an entry of an instance that is still running, and one whose
  unsaved edits were not restored (unreadable, or the "saved files" mode,
  where the save would delete the edits).
- The record of closed copies (`Ownership::update`, `owned`, `closed`) is
  removed: an entry of our own is replaced at every save anyway, and a
  recorded one is dropped whether its tab is open or closed.

Red before the fix, on the merge of T0213 at `e40acd87`:

```
session_identity_an_undone_edit_does_not_multiply_its_tab
  entries after each start
  left: [3, 4, 5]   right: [2, 2, 2]
session_identity_a_renamed_part_replaces_its_entry
  tabs at each start, closed after the third
  left: [2, 3, 4, 4]   right: [2, 2, 2, 1]
```

The second one names the range in the session after the lines it holds, as
T0215 does at the restore (since its merge, the test runs on T0215's own
renaming).

Three tests were green before the fix too, and guard its limits. Each was
seen failing with the code it guards changed:

- `session_identity_differs_for_each_part_and_path` (point 4): two tail
  sizes; lines 1-5, 1-10 and 6-10; paths that look like a part. It fails
  without the tail's size, without the first or the last line, and with `#`
  in place of the NUL.
- `session_identity_a_running_instances_part_is_not_taken`: fails when the
  owner is not checked.
- `session_identity_edits_not_restored_are_not_taken`: fails when an entry
  whose edits were left is recorded, or when entries are recorded by their
  identity alone.

## The merge of T0215 (2026-12-27, `7291d9d3`)

No conflict. One case failed only with both branches together: a line range
past the end of the file whose unsaved edits cannot be read back. Their
entry has to stay and still says lines 1-100, while the tab, and its clean
entry, are on lines 1-4. `find_same_file` compared the names only, so the
range opened once more at every start:

```
session_identity_an_unread_long_range_opens_once
  whole file true, edited false, restart 2
  left:  [("bom.txt", 0), ("bom.txt (lines 1-4)", 0), ("bom.txt (lines 1-4)", 1)]
  right: [("bom.txt", 0), ("bom.txt (lines 1-4)", 1)]
```

`find_same_file` now looks for the part as the session names it, then for
the part as it opens now. Keeping the entry's own part on the tab would not
be enough: from the second start on, the tab comes from its clean entry,
which already says 1-4. The test covers the whole file open or not, and a
tab still named lines 1-100 for its own unsaved edits, which fails without
the first of the two lookups.

In the app, five starts of a session with lines 1-100 of a file of four
lines, each with and without the whole file open: the range clean, with
unsaved edits, and with edits that cannot be read. One tab for the range at
every start, and the edits' file still there.

## The second review of #475 (2026-12-27, at `1a0f7ed7`)

**Two FerrisPads started together.** Both read the session before either has
saved, both find its owner gone, and both wrote to the restored temp file.
Red before the fix, for a whole file, its tail and an untitled document:

```
session_identity_two_started_together_keep_both_edits
  left: ["SECOND edited\n"]   right: ["FIRST edited\n", "SECOND edited\n"]
```

Now each document's temp file has a name of its own, whether it was restored
or not, and the record of restored entries drops the old entry. The cost, in
this rare case only: the edits come back in two tabs, one from each window.

When the old temp file goes:

- A save writes the new temp files, then `session.json`, and only then
  deletes. When a write is refused, the session on disk and its temp file are
  as they were (`session_identity_a_failed_save_keeps_the_restored_edits`,
  red before: the restored temp file itself was written over). One save later
  there is one temp file, the new one. A write cut short half way was still
  a loss here: see the third review.
- With names of their own, two windows that save at the same moment could
  each delete the file the other has just written, whose entry is not in the
  session yet. The clean-up now deletes a file that no session listed only
  when it is over a minute old
  (`session_identity_clean_up_spares_a_temp_file_just_written`, red before:
  left `[false, true, false, false]`, right `[false, true, true, false]`).
  A file the session listed until this save goes at once, so a normal start
  and save leaves no file behind.

Removed, with nothing left to use them: `Document::restored_temp_file`, the
restored name in `temp_file_name`, the check for our own temp file in the
merge, and the tests `session_identity_restored_doc_keeps_its_temp_file` and
`session_identity_restored_name_must_be_plain` (a name from the session is no
longer written to; that only a plain name is read has its own test).
`reuse_restored_temp` is now `can_take_over`. The tests over several runs and
on an old session follow the new names.

In the app, two windows started 0, 0.1, 0.2 and 3 s apart on a tail with an
unsaved edit, a word typed in each, both quit without saving. Before, at 0 s
only the second word was left; now both are, at every distance.

## The third review of #475 (2026-12-27, at `7e0834a4`)

**A write cut short lost the session on disk.** `fs::write` empties the file
first, so a full disk left a cut `session.json`, or a cut temp file, in place
of the good one. This ticket and the page said the opposite. `master` does
this too. Red before the fix, with the size of a file limited (`RLIMIT_FSIZE`)
in a child process of its own, so no other test sees the limit:

```
session_identity_a_save_cut_short_keeps_the_session
  left:  [Err("EOF while parsing an object at line 12 column 13"), Ok(["even mor"])]
  right: [Ok(["edited\n"]), Ok(["more edited\n"])]
```

(First the session cut, then the unsaved text.) Both files now go through
`write_atomic`, which writes next to the file and renames. It moved from the
settings to `infrastructure/atomic_file.rs`, and each caller says whether the
file is flushed to disk (`Flush`):

- `session.json`: at every save, as the settings are.
- A document's temp file: only when its name is new. At the first save after a
  start, the file the tab was restored from is deleted once `session.json` is
  written, so the new one has to be on the disk by then
  (`write_atomic_flushes_a_new_name_only`). Later saves write the same name
  again and are not flushed, because the save runs on the UI thread. The
  auto-save runs at most every 30 seconds; a save also runs right after the
  restore, at quit, and when the session is switched or saved under a new name.

Time of one save with the final code: median of 12, the slowest in brackets;
release build, 10 kB of unsaved text in each tab, btrfs on a Samsung 970 EVO
Plus, other builds running. "Before" is the same code with `fs::write`.

| Edited tabs | First save, before | First save, now | Later save, before | Later save, now |
|---|---|---|---|---|
| 1 | 0.7 ms (0.8) | 14 ms (15) | 0.8 ms (1.0) | 7 ms (11) |
| 20 | 3 ms (4) | 148 ms (159) | 5 ms (66) | 12 ms (17) |
| 100 | 19 ms (26) | 757 ms (953) | 35 ms (84) | 39 ms (48) |

Over 100 first saves with 20 tabs: median 158 ms, 2 of them over 0.3 s, the
slowest 0.84 s. A hard disk was not measured.

What is true now:

- A failed write, a full disk or a crash of FerrisPad loses nothing that was
  saved.
- A power cut or a system crash just after a later save can still lose the
  newest text of a document, as on `master`. At the first save after a start
  the restored edits are on the disk under the new name before the old file is
  deleted. No power cut was tried.

Also checked:

- A failed write leaves no file of its own
  (`write_atomic_failed_leaves_nothing_behind`, and the cut-short test). What
  a crash in the middle leaves, `.<name>.<pid>.tmp`, goes with the first
  clean-up over a minute later.
- Permissions: a replaced file keeps its own, a new one has those `fs::write`
  gives (`write_atomic_permissions_are_not_looser`).
- The cut-short test fails when the clean-up runs before `session.json` is
  written. `session_identity_clean_up_spares_a_temp_file_just_written` now has
  a file dated in the future too, which stays, and fails when it counts as old.

## 0.9.11 and this version

- `session_identity_sessions_go_both_ways_with_0_9_11` checks both
  directions with session files: an entry without `part` keeps the bare
  path and merges as before; a file written here reads with 0.9.11's own
  fields, no entry lost.
- Run in the app too: a session with `notes.log`, its tail with unsaved
  edits and its lines 3-4 opened in a build of the tag 0.9.11 as three
  tabs; the session 0.9.11 then wrote at its quit opened here as three
  tabs. As before this ticket, 0.9.11 ignores `part` and opens each entry
  as the whole file.
- Run again after the review's fix and the merge of T0215, on one session
  opened in turn by this version, 0.9.11, this version, 0.9.11 and this
  version: three tabs at every start, the unsaved edits still there.

## How to test (as run)

1. `FERRISPAD_GATES_CMD='nix develop -c cargo test --lib --test fltk_main_thread session_identity' scripts/gates.sh`
2. By hand: the page's end-to-end verification.

## Runs (2026-12-27, Linux x86_64)

- Screenshots (new-pr `compare.sh`, T0213's branch | this branch, light and
  dark): `session-part-other-window.sh` (font 16), `session-part-unread.sh`
  (font 18), `session-part-undone-edit.sh` (font 16).
  The first is effect 1 in the app: "notes.log" alone in the session after
  the quit before the fix, "notes.log" and "notes.log (tail)" after it.
- `scripts/gates.sh`: green.

## Limit, on purpose

- A part of another instance that can no longer be read (its file was
  deleted) stays in the session file, as a whole file does. Before, a save
  with the whole file open dropped it.
- A line range past the end of the file, with unsaved edits that cannot be
  read, in a file that gains lines between two starts: lines 1-4 and lines
  1-5 are then two parts, and the range opens once more at every start after
  which the file has grown: 1, 2, 3, 4, 5 tabs over five starts of a log that
  grows each time. The same with edits that can be read, when session restore
  is on "Saved Files", which does not restore them. No edits are lost. It
  stops when the edits are discarded or the file has all the lines.
- Two windows that save at the same instant: the one that writes last puts
  back the other's entries as they were when it read `session.json`. Edits
  that an earlier save already listed are safe, since the temp file keeps its
  name. Edits listed for the first time by the lost save have a temp file but
  no entry: with no later save by that window they do not come back, and the
  first save over a minute later deletes the file. It is very unlikely: the
  gap is between reading and writing `session.json`, and what is left is one
  window's quit meeting another's 30-second auto-save. `master` has it, and
  deletes the unlisted file at once. The cure is a lock around read, merge
  and write, on three platforms: a ticket of its own.

## Approved (2026-12-28)

The user approved the PR and its merge.
