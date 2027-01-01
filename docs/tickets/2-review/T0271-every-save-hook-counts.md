---
id: T0271
title: Several plugins that change the text at a save all count
status: review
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
- [ ] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/plugins/hook_dispatch.rs` (`call_hook`), `src/app/controllers/file.rs`
  (`save_with`)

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

## What was done

- **The chain** (`call_hook` in `src/app/plugins/hook_dispatch.rs`): at a save, the text that a
  plugin returns takes the place of the hook's text, so the next plugin gets it, both as
  `content` and from `api:get_text()`. The last text is the result. It is moved, not copied: a
  save makes no more copies of the text than before, whether a plugin changes it or not. The
  other hooks are as they were.
- **The order** is that of the plugins' folder names, as `discover_plugins` sorts them.
- **A plugin that fails**, or returns a string that is not UTF-8, leaves the text as it was for
  the next one. After the save the user sees "Plugin: Plugin '...' failed", and the diagnostics
  panel has the reason, as for the hook of an opened file. It goes through
  `dispatch_hook_result`, like there. When a lint plugin ran at the same save, the panel has one
  list, the failure first.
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
- Without a lint plugin, the panel keeps the failure after a later save that goes well, until
  something else fills it. The hook of an opened file does the same.
- Save As does not call the hook, before and after this ticket.

## Measured

- `docs/pr/scenarios/save-hooks.sh`, three plugins of which the second fails, File > Save.
  Before: one added line in the file, no message. After: two, and the failure is shown.
