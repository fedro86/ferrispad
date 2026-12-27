---
id: T0216
title: A part of a file has its own identity in the session, apart from the whole file and other parts
status: review            # todo | review | done
created: 2026-12-17
severity: minor         # severe | moderate | minor   (for audit-derived tickets)
area: robustness        # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: [T0213]          # other ticket IDs that must land first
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
- **The part's kind, not its bytes.** A tail that grows keeps one
  identity: the kind (`Tail { lines }`, `Lines { first, last }`) is fixed
  for a tab's life (T0209).
- **Old sessions.** An entry without `part` keeps the bare path, so a
  session written before this change merges and restores as before.

## Out of scope

- Temp file names: they already hash the document id and the instance
  (T0099), so two tabs of one path never share a temp file.
- Two tabs of the same part of the same file in one instance. Open
  already focuses the existing tab; if it does not, that is a separate
  ticket.

## How to test

### Regression tests (red first)

```bash
nix develop -c cargo test session_identity   # Linux host
```

- `session_identity_a_foreign_part_survives_our_whole_file`: the
  existing session file holds B's clean tail of `/x/app.log`. A saves
  with the whole `/x/app.log`. Before the fix, B's entry is gone from
  the merged file. After, it is kept.
- `session_identity_a_closed_adopted_part_stays_closed`: A adopts B's
  part of `/x/app.log`, opens the whole file, closes the part and saves.
  Before the fix, B's part is written back. After, it is not.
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
2. **Effect 2 (a closed copy comes back):** the ownership and the merge do
   what the ticket says, and the red test shows it. **A user does not see
   it:** `AppState::restore_session` saves the session right after the
   restore, so the entries are this instance's own before any tab can be
   closed. Checked in the app, on the base: the tail closed (Ctrl+W,
   Discard), FerrisPad quit and started again, only the whole file opened.
   It could show only if that first save failed. The test and the identity
   in `keep_identity` stay all the same: with the merge's new identity and
   the old one there, a closed part would never match its entry.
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
session_identity_a_closed_adopted_part_stays_closed
  the closed tail is back in the session
  left: ["bom.txt", "bom.txt (tail)"]   right: ["bom.txt"]
session_identity_an_unread_part_opens_next_to_the_whole_file
  left: ["bom.txt"]   right: ["bom.txt", "bom.txt (tail)"]
```

## What was done

- `session::file_identity(path, part)`: the path alone for a whole file;
  for a part the path, a NUL (which no path holds) and the kind,
  `tail <lines>` or `lines <first>-<last>`. `session_identity` uses it, so
  the merge and the ownership tell parts apart.
- The restore gives `keep_identity` the same identity.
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

## How to test (as run)

1. `FERRISPAD_GATES_CMD='nix develop -c cargo test --lib --test fltk_main_thread session_identity' scripts/gates.sh`
2. By hand: the page's end-to-end verification.

## Runs (2026-12-27, Linux x86_64)

- Screenshots (new-pr `compare.sh`, T0213's branch | this branch, light and
  dark): `session-part-other-window.sh` (font 16), `session-part-unread.sh`
  (font 18).
  The first is effect 1 in the app: "notes.log" alone in the session after
  the quit before the fix, "notes.log" and "notes.log (tail)" after it.
- `scripts/gates.sh`: green.

## Limit, on purpose

- A part of another instance that can no longer be read (its file was
  deleted) stays in the session file, as a whole file does. Before, a save
  with the whole file open dropped it.
