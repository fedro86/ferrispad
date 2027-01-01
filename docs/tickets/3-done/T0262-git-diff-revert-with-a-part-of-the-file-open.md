---
id: T0262
title: Git Diff's Revert to HEAD does not put the whole file into a part's tab
status: done
created: 2026-12-30
severity: severe
area: plugins
release: 1.0.0
depends-on: [T0254]
issue: 545
---

## Goal

When a tab holds only the end of a big file, the Git Diff plugin's "Revert to HEAD" puts
the text of the whole file at HEAD into that tab. A Save then writes the whole file in the
place of the part, so the text before the part is there twice.

## In scope

- "Revert to HEAD" in a tab that holds a part changes only that part, or is refused with a
  clear message.
- The rule is in FerrisPad if a plugin can put a wrong text into a part's tab in another
  way too; else in the plugin.
- The difference that the plugin shows for a part compares the part with the same part at
  HEAD, or the plugin says that it cannot.

## Out of scope

- The MCP `show_diff` with a part open (T0254).
- Changes of the plugin that have nothing to do with parts.

## How to test

### Regression test (red first)

A repository with a big file, its end open in a tab, and the plugin's action as the
plugin sends it; then Save.

- Before: the file on disk has the text before the part twice. After: the file on disk is
  right, or nothing was changed and a message says why.

`tests/plugin_text_in_part_ui.rs` (the published plugin, version 1.1.0, in a real git
repository) and the `part_in_text` tests in `src/app/services/file_size.rs`:

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --lib --test plugin_text_in_part_ui -- part_in_text whole_file_never' scripts/gates.sh
```

### By hand

1. Open the end of a big file of a git repository (at most 1 MiB at HEAD, the most the
   plugin compares; *Max editable file size* in the settings file makes it a big one), and
   change a line. The scenario `docs/pr/scenarios/git-diff-revert-tail.sh` does all of this
   on a private display.
2. Git Diff, then Revert to HEAD, then Save. Expect `git diff` to show nothing, or the
   refusal and your line still there.

## Acceptance criteria

- [x] No "Revert to HEAD" followed by a Save damages a file.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/services/file_size.rs` (the new `part_in_text`)
- `src/app/domain/document.rs` (`Document::text_from_plugin`, `OpenText`)
- `src/app/controllers/widget.rs`, `src/app/controllers/hook_dispatch.rs` (the two places
  that put a plugin's text in a tab)
- `src/app/plugins/` (the new `api:part_of`)
- `tests/plugin_text_in_part_ui.rs`, three scenarios in `docs/pr/scenarios/`
- The `git-diff` plugin in `fedro86/ferrispad-plugins`: only what it shows for a part.
  `src/app/state.rs` and `src/dispatch.rs` did not need a change

## Notes

- Found while working on T0254 (PR #530), by reading the code; to be confirmed by the red
  test first.
- A change of the plugin is a pull request in its own repository, and is released with a
  new signature.
- In 1.0.0 by the user's decision of 2026-12-30.

## The red test (before the fix)

`tests/plugin_text_in_part_ui.rs`: a file of 100 lines, its last 10 open, one of them
changed, then Show Git Diff, Revert to HEAD and Save:

```
assertion `left == right` failed: the file has line 001 2 times after Revert to HEAD and Save
  left: 190
 right: 100
```

The plugin gives `modified_content`, the whole file at HEAD. `handle_split_view_accept`
(`src/app/controllers/widget.rs`) put it in the tab, and Save wrote those 100 lines over the
bytes of the part.

## What was done

**The rule is in FerrisPad.** A plugin puts text in a tab in two places: the button of a
split view, and the result of any other hook (a menu action, a click in a tree). Both now ask
`Document::text_from_plugin`. In a tab with the whole file nothing changes. In a tab with a
part, the text is read as the whole file's:

- **The part's text is found exactly, or not at all.** The plugin's text must begin with what
  the file on disk has before the part, and end with what it has after it, byte for byte, and
  the file must still hold the part. What is between goes in the tab. So a Save makes the file
  exactly the text that the plugin gave: for "Revert to HEAD", the file at HEAD.
- **Else nothing changes, and a message says so:** "Not changed: only a part of the file is
  open". It is short so that the narrowest window shows it whole; the tab's name says which
  part. This is so when the rest of the file is not the same as at HEAD, and when another
  program changed the file. The plugin's own message ("Done") is then not shown, as with a
  text that is too large.
- **Byte order mark and NUL bytes:** the tab shows its text as it does when a file is opened.
  If a save would not write the same bytes back (a mark that only HEAD has), it is refused.
- **What is read:** the part, and at most as many bytes of the file as the plugin's text has.
- One Undo takes the revert back, as before.

`part_now` (T0254) could not be used for this: it finds a part in the file by where the part is
and by its unchanged lines, which is enough to show a difference. Here the text is written, so
it has to be exact.

**What the plugin shows** cannot be put right in FerrisPad: the plugin compares two texts of
its own. The plugin can now ask: `api:part_of(text)`, in a menu action, gives the open tab's
own text in `text`, a text of the whole file, and the part's name (`tail`, `lines 2-10`). For a
whole file it gives `text` itself and nil; when the part cannot be told, nil and the name.
Version 1.2.0 of the Git Diff plugin uses it: fedro86/ferrispad-plugins#2, a draft, because
merging it signs and releases the plugin. It compares the part with the same part at HEAD,
and its two sides say which part it is; when the rest of the file is not the same as at HEAD,
line ends included, it says "Not compared: only a part is open".

| Git Diff | FerrisPad | The difference it shows for a part | Revert to HEAD |
|---|---|---|---|
| 1.1.0, published | 0.9.11 | the whole file at HEAD against the part | **damages the file** |
| 1.1.0, published | with this change | the same | right, or refused |
| 1.2.0 | with this change | the part against the same part | right, or a message |
| 1.2.0 | 0.9.11 | the whole file at HEAD against the part | as 1.1.0 |

Each rule was changed in turn, and a test fails each time.

| Changed | Caught by |
|---|---|
| before the part: not looked at | `part_in_text_makes_the_file_that_text_or_is_none`, the test with the plugin |
| after the part: not looked at | both `part_in_text` tests, the test with the plugin |
| the part on disk: not looked at | `part_in_text_of_a_file_that_changed` |
| the bytes a save writes: not looked at | the test with the plugin (a byte order mark only at HEAD) |
| the text as it is in the file, with its byte order mark | the test with the plugin |
| the open text given back: refused | the test with the plugin |
| the plugin's own message shown with a refusal | the test with the plugin |
| the split view's button does not ask | the test with the plugin |
| the other hooks do not ask | the test with the plugin |
| U+FEFF at the start of a part from the middle: taken for a byte order mark | the test with the plugin |

The scenarios, the file after the save: before, 70 lines, `line 001` twice; after, 40 lines, and
`git diff` shows nothing. With the first line changed too: before, 70 lines; after, 40, with the
message.

## Known limits

- A plugin that gives back only the part, changed (a formatter of the open text in a menu
  action), is refused in a part's tab too, because FerrisPad cannot tell such a text from a
  whole file. None of the published plugins does this: Git Diff is the only one that gives
  back a text. In a tab with the whole file it works as before.
- Lines that are not UTF-8, in the file at HEAD, are not in the text that git gives to the
  plugin: refused.
- The Git Diff plugin compares at most 1 MiB for each side. With 1.1.0 a larger file at HEAD
  shows an error and no "Revert to HEAD". With 1.2.0 only the part has to be that
  small; the whole file at HEAD must still fit in the 16 MB that a plugin may use.
- A file with CRLF line ends on disk and LF at HEAD (git's `core.autocrlf`, common on
  Windows) is always refused in a part's tab, and Git Diff 1.2.0 does not compare it: the rest
  of the file is not the same bytes as at HEAD. Nothing is damaged. With the whole file open
  it works as before.

## The review of PR #546

- The first message, "Only a part of this file is open (tail), and the plugin's text does not
  fit the rest. Nothing was changed.", needed about 550 px and was cut in the narrowest window
  (316 px, the width of the menu bar), before the words that say that nothing changed. The new
  one says that first. The test with the plugin measures it against the menu bar's width; it
  failed with the old message. The scenario `git-diff-revert-tail-narrow.sh` shows it.
- The plugin's message is short for the same reason, and true when only the line ends differ.
- A test for U+FEFF at the start of a part from the middle (the last row of the table above).

## Approved (2026-12-31)

The user approved the PR and its merge, with the choices the page marks.
