---
id: T0251
title: Save As asks before it replaces another file on Linux
status: review
created: 2026-12-29
severity: severe
area: files
release: 1.0.0
depends-on: [T0236]
issue: 521
---

## Goal

On Linux, Save As onto a file that already exists replaces it and asks nothing. The
file chooser is never told to ask, and FerrisPad's own chooser, used where neither GTK nor
zenity is there, has no question either. Windows and macOS ask.

## In scope

- With each of the three choosers (GTK, zenity, FerrisPad's own), Save As onto an
  existing file asks once, and only once, before it replaces it. The default answer keeps
  the file.
- After No the user can choose another name, or cancel; nothing was written.
- Every other place that asks for a name to save to (a theme, a session, an export, if
  any) follows the same rule.

## Out of scope

- Save As onto the tab's own file changed by another program: T0236 asks there, and the
  two questions must not both come up.

## How to test

### Regression test (red first)

A test of the rule that decides whether to ask, and a UI test with FerrisPad's own
chooser: a file that exists, Save As onto it, No.

- Before: the file has the new text. After: it has the old one until the user says yes.

### By hand

1. `echo old > /tmp/a.txt`, then in FerrisPad a new document, Save As, `/tmp/a.txt`.
2. Expect a question. No: `cat /tmp/a.txt` still says `old`.

## Acceptance criteria

- [ ] One question with GTK, zenity and FerrisPad's own chooser; none for a new name.
- [ ] A name to which FerrisPad adds an extension is checked with the extension.
- [ ] The regression test failed before the fix, for the bug's reason.
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/ui/file_dialogs.rs`, `src/app/controllers/file.rs`

## Notes

- Read in the code in the review of T0236 (PR #497).
- In 1.0.0 by the user's decision of 2026-12-29.
