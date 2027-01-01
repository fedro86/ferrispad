---
id: T0271
title: Several plugins that change the text at a save all count
status: done
created: 2027-01-01
severity: moderate
area: plugins
release: 1.0.0
depends-on: [T0267]
issue: 561
---

## Goal

A plugin can change a document's text when it is saved (`on_document_save`). With two such
plugins each gets the text of the tab, and only the last string counts: the change of the
first is lost without a word. With a plugin that removes spaces at line ends and another
that adds a last newline, the spaces stay.

When such a hook fails with an error, or returns a string that is not UTF-8, the file is
saved without the plugin's change and the user is not told: only stderr has it. Other hooks
show "Plugin '...' failed".

## In scope

- Each enabled plugin gets the text as the plugin before it left it, in the order in which
  the hooks are called now. The last text is saved.
- A plugin that fails changes nothing; the next ones go on with the text before it. The
  user sees the message that other hooks show; the file is saved.
- A tab with a part of a file (T0267): its own text is saved, and the notice shows when any
  plugin changed the text.
- Added in the review, because a failure is now shown where it was silent:
  - the panel's list is that of its own tab: closing a tab with Save does not give its
    failure, or what a lint found in it, to another tab or to the start page;
  - nor to another text in the same tab: File > Reload, a change of session, and with tabs off
    New and every kind of open;
  - the next good save of the tab takes the failure away, without "All checks passed" and
    without touching what a lint or Run All Checks found;
  - the reason names the plugin's file and line, not a file of FerrisPad's source.

## Out of scope

- An order of the plugins that the user can choose.
- The other hooks.

## How to test

### Regression test (red first)

In a test with two plugins that each append a line with their name: after a save the file
has both lines. Before: only the second's. A third plugin whose hook calls `error()`: both
lines are there and the message is shown. Before: no message.

### By hand

Put the two plugins of the PR's page in the plugins folder, save a file, open it again:
both lines are there.

## Acceptance criteria

- [x] The saved text has the change of every plugin that did not fail.
- [x] A hook that fails at a save is shown to the user, and the file is saved.
- [x] With one plugin, or none, a save is as before.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/plugins/hook_dispatch.rs` (`call_hook`), `src/app/controllers/file.rs`
  (`save_with`)
- From the review: `src/app/domain/document.rs`, `src/app/state.rs`, `src/dispatch.rs`,
  `src/app/controllers/hook_dispatch.rs`, `src/app/plugins/runtime.rs`

## Notes

- Found while working on T0267 (PR #557), and run on master in its review. A comment in
  `call_hook` already says that the changes chain.

## The red test (before the fix)

`every_save_hook_counts` in `tests/plugin_text_in_part_ui.rs`, run with
`FERRISPAD_GATES_CMD='nix develop -c cargo test --test plugin_text_in_part_ui' scripts/gates.sh`.
Two plugins, `demo` and `demo-two`, that each add a line with their name:

```
assertion `left == right` failed
  left: "sign\ndemo-two\n"
 right: "sign\ndemo\ndemo-two\n"
```

With only the chain in place, the plugin between them that fails is still not shown:

```
assertion `left == right` failed
  left: ["Plugin: Linted"]
 right: ["Plugin: Linted", "Plugin: Plugin 'demo-broken' failed"]
```

The review's points, `tests/failed_save_panel_ui.rs` on the first version of this branch, some
of its wrong states:

```
another tab, in front: true:
  shown: ["✘ Line 1: src/app/plugins/runtime.rs:394:4: no luck [demo-broken]"]
  right: []
the start page, after "fail":
  shown: ["✘ Line 1: src/app/plugins/runtime.rs:394:4: no luck [demo-broken]"]
  right: []
the start page, "found" saved before:
  shown: ["⚠ Line 1: unused [lint]"]
  right: []
saves of ["fail", "good"]:
  shown: ["✘ Line 1: src/app/plugins/runtime.rs:394:4: no luck [demo-broken]"]
  right: []
saves of ["found", "fail"]:
  shown: ["✘ Line 1: src/app/plugins/runtime.rs:394:4: no luck [demo-broken]"]
  right: ["Line 1: broken/init.lua:4: no luck [demo-broken]", "Line 1: unused [lint]"]
```

The last one is a loss that the review did not name: the failure took the place of what a lint
had found before.

The second review's point, the same test on 1d2a280b: after "a reload", "another session", and
with tabs off after "New", "a file", "a large file" and "a part of a file", each time:

```
  shown: ["✘ Line 1: broken/init.lua:4: no luck [demo-broken]", "⚠ Line 1: unused [lint]"]
  right: []
```

## What was done

- **The chain** (`call_hook` in `src/app/plugins/hook_dispatch.rs`): at a save, the text that a
  plugin returns takes the place of the hook's text, so the next plugin gets it, both as
  `content` and from `api:get_text()`. The last text is the result. It is moved, not copied: a
  save makes no more copies of the text than before, whether a plugin changes it or not. The
  other hooks are as they were.
- **The order** is that of the plugins' folder names, as `discover_plugins` sorts them.
- **A plugin that fails**, or returns a string that is not UTF-8, leaves the text as it was for
  the next one. After the save the user sees "Plugin: Plugin '...' failed", and the diagnostics
  panel has the reason, before what a lint found.
- **The failures are a list of their own** in the document (`save_failures`), next to the lint's.
  Each save replaces it, and only it. So a good save takes the failure away and the findings
  stay. When nothing is left the panel is hidden. Save As calls no save hook, and empties it too.
- **The panel shows the active document's lists.** What a hook found is stored in the document
  when the hook has run, not when the message is handled, because its tab can be closed by
  then. `DiagnosticsUpdate` carries no list any more: it says to show what the active document
  has. This is in place of a document's id in the message, which the review proposed: it is
  less code, and a list cannot arrive late. The start page hides the panel.
- **Another text in the same tab** empties the lists, and the panel is told: in `loaded_again`
  for the active tab, in the tabs-off lists of New and of the three opens, and in
  `switch_session`. Not in `bind_active_buffer`, as the review proposed: a change of theme, font
  or zoom calls it too, and would bring back a green bar whose time was over.
- The clears in Save As and in `load_text` have a check each, which fails without them.
- **A plugin's script is named** `<folder>/init.lua` for Lua, so the reason of every hook's error
  starts with the file and its line: "2-broken/init.lua:5: no formatter found".
- **Once per save**, in every way of saving that calls the hook, because all go through
  `save_with`: Save, Save All and the question of a closing tab.
- **A part of a file:** the tab's own text is saved, and the notice of T0267 shows when the text
  at the end of the chain is not the tab's. An earlier plugin's change now counts, also when
  the last plugin gives back what it got.
- **One plugin changes a part and the next changes it back:** no notice. The file has what
  the plugins together made of the text, so nothing was left out.
- There is one notice at a time and the last one stays. The order is: the lint plugin's, the
  failure, the part's. The failure is in the panel too, so it is not lost under the part's.

## Known limits

- After Save All at the exit the window closes, so the message is not seen (as in T0267). The
  files are right.
- When the save itself fails, the error box is shown, and not the plugin's failure.
- A file over about 16 MB (found in the review) is over the memory that Lua may use, so each save
  of it says that the plugin failed. The file is saved right, with the changes of the plugins
  that did not fail.
- With two failures at one save the notice names the last plugin. The panel has both.
- Save As does not call the hook, before and after this ticket.

## Measured

- `docs/pr/scenarios/save-hooks.sh`, three plugins of which the second fails, File > Save.
  Before: one added line in the file, no message. After: two, and the failure is shown.

## Approved (2027-01-01)

The user approved the PR and its merge, with the choices the page marks.
