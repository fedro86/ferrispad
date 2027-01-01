---
id: T0267
title: A plugin that changes the text at a save does not damage a file open in part
status: done
created: 2026-12-31
severity: severe
area: plugins
release: 1.0.0
depends-on: [T0262]
issue: 553
---

## Goal

When a tab holds only a part of a file, a plugin's `on_document_save` can return the text
of the whole file. FerrisPad writes it in the place of the part, so the file has its other
lines twice, and nothing says so. A file of 100 lines with the last 10 open has 190 lines
after the save.

## In scope

- When a part is saved, a text returned by the hook that is not the one it was given is
  not used: the tab's own text is written, and a notice says that the plugin's change was
  left out.
- The notice fits the narrowest window, and says first that the file is saved.
- For a whole file nothing changes.
- The plugins' interface, where this repository describes it, says so.

## Out of scope

- Telling a changed part from a whole file: a hook that trims the part's own lines and
  one that returns the whole file cannot be told apart in every case.
- The texts that plugins put in a tab (T0262).

## How to test

### Regression test (red first)

A file of 100 lines, the last 10 open, a plugin whose `on_document_save` returns the
whole file as a string; Save.

- Before: 190 lines on disk, "line 001" twice. After: 100 lines, the tab's text at the
  end, one notice. A second test: the same plugin with the whole file open, as before.

### By hand

1. Put a plugin in a throwaway configuration whose `on_document_save` returns
   `api:read_file(path)`; open the end of a large file with Open Tail; change a line; save.
2. Expect the file to have your change once, no line twice, and a notice.

## Acceptance criteria

- [x] No save of a part writes a text that is not the tab's own.
- [x] The user is told when a plugin's change was left out. (Of the text that counts, the
  last string that a plugin returned: see *Known limits*.)
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/controllers/file.rs` (`save_partial` and the hook's text before it)

## Notes

- Found in the review of T0262 (PR #546). No published plugin defines this hook.
- The cost: a plugin that trims or formats at a save does nothing for a part.
- In 1.0.0 by the user's decision of 2026-12-31.

## The red test (before the fix)

`tests/plugin_text_in_part_ui.rs`, a file of 100 lines with its last 10 open, two plugins
whose `on_document_save` returns the whole file, then File > Save:

```
assertion `left == right` failed: the file has 190 lines after a save of "whole\n"
  left: 2
 right: 1
```

(`left` is how many times "line 001" is in the file.)

## What was done

- **One place:** `FileController::save_with` in `src/app/controllers/file.rs`. For a part, the
  text that the hook returns is not used. When it is not the text the hook was given, the
  notice follows the save: "Saved without a plugin's change: only a part is open".
- **Every way of saving a part goes through it:** Save, the question when a tab closes, and
  Save All at the exit. Save As of a part writes a new file and does not call the hook, before
  and after this ticket. Save with Encoding is refused for a part (T0221).
- **One notice**, also when several plugins have the hook, and none when the text comes back
  as it was or when the save fails. It comes after the lint plugin's own message, because
  there is one toast and the last one stays. It does not name the plugin: a long name would
  not fit the narrowest window.
- The hook is still called for a part, so a plugin that only looks at the text works as before.
- The preview and the lint hook get the text that was written, the tab's own.
- `src/app/plugins/hooks.rs` says what the hook gets, what it returns and what a part does.

## Known limits

- A plugin that trims or formats at a save does nothing for a part.
- With several plugins, the text that counts is the last string that one of them returned, for
  a whole file too. The notice is about that text: when the last plugin gives the part back as
  it was, an earlier plugin's change is left out without a notice.
- A tail that holds every line of the file is a part all the same.
- After Save All at the exit the window closes, so the notice is not seen. The file is right.

## Measured

- The notice needs 291 px; the narrowest window has 316 (the test measures it).
- The scenario `docs/pr/scenarios/save-hook-tail.sh`, a file of 40 lines with its last 10 open
  and one edited, after File > Save. Before: 70 lines, "line 001" twice, and the edit nowhere
  in the file. After: 40 lines, "line 001" once, the edit once.

## Approved (2027-01-01)

The user approved the PR and its merge.
