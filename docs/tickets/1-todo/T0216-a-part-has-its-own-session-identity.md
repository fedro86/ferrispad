---
id: T0216
title: A part of a file has its own identity in the session, apart from the whole file and other parts
status: todo            # todo | review | done
created: 2026-12-17
severity: minor         # severe | moderate | minor   (for audit-derived tickets)
area: robustness        # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: []          # other ticket IDs that must land first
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

- [ ] A whole file and its parts, and two different parts, are distinct
      identities in the merge and in the ownership.
- [ ] A session from before T0211 restores and merges exactly as before.
- [ ] Each red test failed before the fix, for the bug's reason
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
