---
id: T0261
title: An MCP client's show_diff and reload_file keep unsaved edits
status: done
created: 2026-12-30
severity: severe
area: mcp
release: 1.0.0
depends-on: [T0249, T0254]
issue: 541
---

## Goal

The MCP tools `show_diff` and `reload_file` load the file from disk into its tab, also
when the tab has unsaved edits. The edits are lost without a question, and Undo is empty,
so they do not come back. `reload_file` also answers `"reloaded": true` when the reload
failed.

## In scope

- A tab with unsaved edits is never replaced without the user's yes. The simplest rule:
  the tool leaves the tab as it is and says so in its answer; `show_diff` still shows the
  difference.
- A tab without unsaved edits reloads as today.
- The answer says what happened: reloaded, not open, not reloaded because of unsaved
  edits, or failed and why.
- The descriptions of both tools say this.

## Out of scope

- Undo after a reload of a document without unsaved edits.
- The other MCP tools.

## How to test

### Regression test (red first)

A document with an unsaved edit, the file changed on disk, then each of the two tools.

- Before: the edit is gone. After: it is there, and the answer says that nothing was
  reloaded. A file that was deleted: the answer says that the reload failed.

`tests/mcp_unsaved_edits_ui.rs`, on the real application:

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test mcp_unsaved_edits_ui --test mcp_show_diff_ui' scripts/gates.sh
```

### By hand

1. Open a file, type a letter, and change the file in another program.
2. Call `show_diff` through `FerrisPad --mcp-server`. Expect the letter still there.

The scenarios `docs/pr/scenarios/mcp-show-diff-unsaved.sh` and `mcp-reload-file-gone.sh` do
it on a private display; the PR page has the steps for a person.

## Acceptance criteria

- [x] No MCP call throws unsaved edits away.
- [x] No answer says that a reload happened when it did not.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform (at `23708635`).

## Affected files

- `src/app/mcp/tools.rs` (`show_diff`, `reload_file`), `src/dispatch.rs` (a review closes)
- `src/app/controllers/file.rs` (the focus check: a file that is back), `src/ui/toast.rs` (the
  line to measure)
- `tests/mcp_unsaved_edits_ui.rs`, `tests/mcp_show_diff_ui.rs` (the answers)
- `docs/pr/scenarios/`: `mcp-show-diff-unsaved.sh`, `mcp-reload-file-gone.sh`,
  `mcp-reload-file-gone-min.sh`, `mcp-reload-file-gone-rtl.sh`, `_mcp-call.sh`

## Notes

- Found while working on T0254 (PR #530), by reading the code; to be confirmed by the red
  test first.
- In 1.0.0 by the user's decision of 2026-12-30.

## The red test (before the fix)

`mcp_tools_keep_unsaved_edits`: a tab with "one, two, three" and the unsaved line "mine", the
second line changed on disk. From its output:

```
reload_file, unsaved edits: the tab
  got  ("one\ntwo, changed\nthree\n", false)
  want ("one\ntwo\nthree\nmine\n", true)
reload_file, unsaved edits: the answer is {"path":".../notes.txt","reloaded":true}
the diff closed: the tab                     (the same loss, by show_diff)
show_diff, a tail: the tab                   (the same loss, a part open)
reload_file answered only after a message box closed
reload_file, no file: the answer is {"path":".../notes.txt","reloaded":true}
a preview closed: the change is noticed
  got  false
  want true
a diff closed: the later change is noticed
  got  false
  want true
```

## What was done

- **One rule for both tools**, `load_unless_edited`: a tab with unsaved edits is left as it is,
  a whole file or a part. Only a tab without edits is loaded.
- **`show_diff` still shows the difference.** With unsaved edits its two sides are named
  "Unsaved edits" and "On disk", because the tab keeps the left one; "Before" and "After"
  stay for a tab that was loaded.
- **The answer** has `reloaded`, true or false, whenever a diff is shown and always for
  `reload_file`; when it is false, `reason` says why: "file not open", unsaved edits, or the
  reload's own error. Both descriptions say so.
- **A reload that fails** is told to the user in a notice over the editor. It was a message
  box, which held the client's answer back until the user closed it; after 10 seconds the
  client got "Request timed out". File > Reload and the check at the window's focus keep the
  box.
- **`reload_file` closes an open review of the file** only when it has loaded the tab.
- **Closing a review no longer marks the tab as up to date with the disk.** After a
  `show_diff` that loaded the tab this did nothing useful, the load sets the mark. After a
  `preview_edit` without a FIFO, or when the file was written again while the diff was open,
  it hid the change: a tab without edits kept the old text without a word. Now the next focus
  of the window notices: it reloads a tab without edits, and asks "Reload" or "Keep Mine" for
  one with edits.

## Known limits

- A tab whose edits were undone by hand still counts as edited: it is then not reloaded,
  and the answer says so.
- The user is asked about the file at the next focus of the window, as for any change on
  disk, not when the diff closes.
- A file that is deleted and comes back with the same text: its tab stays marked as unsaved
  since the deletion, as before, so the tools do not reload it. The user is not asked: the
  texts are the same.
- For a part of a file, "Keep Mine" does not cover a file that goes away and comes back with
  the text the user chose to keep theirs over: the user is asked again.

## Review of PR #542 (at 0d572557)

The red test, before the changes:

```
show_diff, too large: the two sides
  got  ["Before", "After"]      want ["In the tab", "On disk"]
the notice is 2517 px wide, the window 316: Not reloaded from disk, the tab keeps ... WWW
the notice is 917 px wide, the window 316: Not reloaded from disk, the tab keeps ... iii
back again, another text true: noticed
  got  false                    want true
```

1. **The notice was cut at the window's edge** for a long file name in the smallest window. It
   is now "Not reloaded: NAME", the name shortened in its middle until the line fits the
   width the menu bar needs, which is the narrowest window. It is measured, not counted: 40
   characters, as in the notice of an open, do not fit there. The test measures the real toast
   with a name of 200 wide and of 200 narrow letters.
2. **A file that is deleted and comes back with another text** was never noticed: the focus
   check marks the tab of a deleted file as unsaved and forgets the file's time, and then
   skipped a tab without a time. It now looks at the file again once it is back. The user is
   asked once, as for any change on disk. `src/app/state.rs` is unchanged.
3. **Tests for three rules that nothing checked**: `reload_file` closes the open review of the
   file it loaded; the left name of a part with unsaved edits; the edits of the file's own tab
   count, not those of the active one. Each rule was changed in turn, and the test failed.
4. **The names of the two sides** are chosen after the load: when the load of a tab without
   edits fails, they are "In the tab" and "On disk".

## Second look at PR #542 (at 4fc49772)

- The notice first had the name in front, "NAME was not reloaded". A name that starts with
  right-to-left letters turned the whole line round. The words are now first. Red before:

```
the notice: ملاحظاتملاحظا…اتملاحظات.txt was not reloaded
```

- A test for a tab that knows no file (`FerrisPad new.txt`, no such file yet): when the file
  is there later, the focus check does not report it, as before. A save asks (T0236).

## Approved (2026-12-31)

The user approved the PR and its merge, with the choices the page marks.
