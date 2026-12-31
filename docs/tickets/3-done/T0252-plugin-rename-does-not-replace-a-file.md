---
id: T0252
title: Rename and move in the file explorer do not replace an existing file
status: done
created: 2026-12-29
severity: severe
area: plugins
release: 1.0.0
depends-on: []
issue: 516
---

## Goal

Renaming or moving a file in the file explorer to a name that is taken replaces the file
that was there. Nothing asks, and the old file is gone.

## In scope

- The plugin function `rename` refuses when the destination exists, and says so; the
  file explorer shows the message.
- A change of upper and lower case only (`readme` to `README`) still works on file systems
  that do not tell them apart.
- Nothing is lost if the destination appears between the check and the rename, as far as
  the system offers a way without a race.
- The plugin documentation says it.

## Out of scope

- A question "Replace?" in the file explorer.
- `write_file`, which is documented to create or replace.

## How to test

### Regression test (red first)

A test of `rename` with two files.

- Before: it returns true and the second file has the first one's text. After: it returns
  false with a message, and both files are as they were.

### By hand

1. Two files `a.txt` and `b.txt` in a folder open in the file explorer.
2. Rename `a.txt` to `b.txt`. Expect a message, and both files still there.

## Acceptance criteria

- [x] Files, folders and links as destination; a new name still works.
- [x] A case-only rename works on macOS and Windows.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/plugins/api/filesystem.rs` (`rename`), the plugin documentation; the file
  explorer plugin in its own repository if its message needs it

## Notes

- Read in the code in the review of T0236 (PR #497).
- In 1.0.0 by the user's decision of 2026-12-29.

## What was done

**`rename`** (`src/app/plugins/api/filesystem.rs`) no longer replaces anything. When
the new name is taken it returns `false` and `'<name>' already exists`. The policy
checks before it are as they were.

- **One step, by the system:** `renameat2` with `RENAME_NOREPLACE` on Linux,
  `renamex_np` with `RENAME_EXCL` on macOS, `MoveFileExW` with no flag on Windows. A
  file that appears at the last moment is kept.
- **The cost of that:** two `unsafe` blocks of one call each, for macOS and Windows.
  Linux has none: the `nix` crate wraps the call, and its feature `fs` was already on
  through `portable-pty`. No new crate, and `Cargo.lock` does not change. The shorter
  way, a check and then `std::fs::rename`, is needed anyway as the fallback, but alone
  it leaves the moment in between that the ticket asks to close.
- **A file system or a kernel that does not know the flag** answers "invalid argument"
  or "not supported": then a check and a plain rename.
- **The same name** (the dialog confirmed without a change) still succeeds and changes
  nothing.
- **Only the case:** when the new name is taken, but no entry is stored under exactly
  that name, and the two names in the same folder differ only in case, it is the file
  itself: a plain rename. On macOS and Windows FerrisPad passed on the resolved path,
  which has the stored case, so by reading the code such a rename changed nothing
  there; now the name as typed is used.

| The new name is | Before | Now |
|---|---|---|
| a file | replaced, its text lost | refused |
| an empty folder, for a folder | replaced | refused |
| an empty folder, for a file; a folder with files | the system's error | refused, "already exists" |
| a link to a file in the project | that file replaced | refused |
| a dangling link | refused by the path check | the same |
| a hard link of the same file | "renamed", nothing changed | refused |
| on another file system | the system's error | the same |

**The file explorer** needs no change: version 0.7.2, installed and published, shows
"Failed to rename: " or "Failed to move: " and the message.

**The plugin documentation** of `rename` is its doc comment; neither this repository,
nor the plugins' one, nor the wiki describes the function elsewhere.

**CI:** the Windows job now runs the `plugin_rename` tests too.

## Checks

The regression tests on the code before the fix:

```
plugin_rename_keeps_an_existing_file:
  assertion `left == right` failed: b.txt is lost
  left: Some("text of a")
 right: Some("text of b")
plugin_rename_keeps_an_existing_folder: src replaced empty
plugin_rename_keeps_an_existing_link: a.txt replaced hard
```

- The six `plugin_rename` tests pass, on this machine's temp folder, on a `tmpfs`, and
  on a `bindfs` (FUSE) mount, which answers "Invalid argument" to the flag: there the
  fallback did the work.
- A new name and a taken one on another file system, tried by hand with the same call:
  "Invalid cross-device link" for both.
- `scripts/gates.sh`, with master at `695e7cce`: 1487 tests passed, 0 failed, 8 ignored,
  zero warnings.
- The first CI run was red on Windows, in the tests only: the temp folder there is in
  `AppData`, where no plugin may write. The tests now give the plugin a user whose home
  is elsewhere.
- CI on `9d5c0b4e` is green on Linux (x64, arm64), Windows and macOS. The rename tests,
  the case-only one among them, ran on all three systems.
- After the review: `readme` renamed to `README` in a folder that holds both is refused,
  and both keep their text. That test fails ("readme replaced README") when
  `is_other_case` does not look for the exact name in the folder. On macOS the fallback
  now goes by the error's number, `ENOTSUP`, and not by the Rust version's name for it.
  No file system without the flag was at hand on macOS, so that path has not run there.
- Draft PR #517.
- `docs/pr/scenarios/plugin-rename-taken.sh`, light and dark, before and after.

## Not checked

- **A Linux folder that ignores case** (`tmpfs` with `casefold`): a case-only rename
  returns `true` and the stored name stays as it was. The kernel's own rename does
  that for two names of one file, so it was so before this ticket too. The two tests
  that look at the stored name fail there; no other one does.
- An executable file on macOS: a case-only rename is refused by the check before the
  rename, which does not let a plugin write onto an executable. Read in the code.

## Approved (2026-12-30)

The user approved the PR and its merge.
