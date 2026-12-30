---
id: T0249
title: Undo brings the text back after Replace All
status: done
created: 2026-12-29
severity: severe
area: editor
release: 1.0.0
depends-on: [T0248]
issue: 525
---

## Goal

Replace All puts the whole new text into the buffer with one call that also empties
the undo list. Ctrl+Z then brings nothing back: neither the text before the replacement
nor any earlier edit. The cursor also goes to the start of the file. A reload from
disk does the same.

## In scope

- One Undo takes back a whole Replace All, one Redo does it again, and the edits made
  before it can still be undone.
- The cursor stays at its place in the text, as near as the replacement allows.
- The same for a reload of the file from disk and for a plugin that changes the whole
  text, if the same helper can serve them; what is left out is written in the ticket.
  (Plugins: done. The reload: left out, see *The reload* below.)

## Out of scope

- Replace All in a selection.
- Undo after the file was closed and opened again.

## How to test

### Regression test (red first)

A document with two typed edits, then Replace All, then Undo three times and Redo three
times.

- Before: Undo changes nothing. After: each step gives back the text before it.

```bash
FERRISPAD_GATES_CMD='nix develop -c cargo test --test fltk_main_thread -- replace_all undo_step limit notice' scripts/gates.sh
FERRISPAD_GATES_CMD='nix develop -c cargo test --test replace_all_ui --test split_read_only_pane' scripts/gates.sh
```

### By hand

1. Type some lines with the word `cat`, Edit > Replace, replace all with `dog`.
2. Ctrl+Z. Expect `cat` everywhere again, and the next Ctrl+Z to undo the typing.

## Acceptance criteria

- [x] Undo and Redo work across Replace All, with plain text and with a regular expression.
- [x] Memory and time of a Replace All with many matches in a large file, measured before
      and after.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green (yes), zero warnings (yes); CI green on every platform.

## Affected files

- `src/ui/dialogs/find.rs`, `src/app/services/text_ops.rs`,
  `src/app/infrastructure/buffer.rs`
- `src/app/controllers/hook_dispatch.rs`, `widget.rs`, `view.rs`: a text from a plugin
- `src/app/controllers/highlight.rs`, `src/app/domain/document.rs`, `messages.rs`,
  `src/dispatch.rs`, `src/app/state.rs`: the colours
- The fork's `Fl_Text_Buffer.cxx` and `.H`, and cfltk; `Cargo.toml`, `Cargo.lock`, the
  notices and the build guide: the new pin
- `tests/support/replace_all.rs`, `tests/replace_all_ui.rs`,
  `tests/replace_all_timing.rs`, `tests/random_actions.rs`
- `docs/pr/scenarios/replace-all-undo.sh`, `replace-all-too-large.sh`

## Notes

- Found while reviewing for 1.0.0; read in the code, so reproduce it first.
- Starts after T0248: both are about the undo list.
- In 1.0.0 by the user's decision of 2026-12-29.

## What was done

**One step.** `change_text()` in `buffer.rs` replaces only the part of the text from the
first to the last difference, with the buffer's own `replace`. That is one undo step, and
the steps before it stay. Replace All and the two places where a plugin gives a whole new
text use it (`modified_content` of an action of its menu, and Accept in a split view). A
text that does not change is not an edit any more. A text that the `on_document_save` hook
returns goes to the file only, not into the document, so there is nothing to undo.

**No other edit joins it.** FLTK joins an edit to the step before when it goes on at the
same place: typing right after the last replaced word, or a deletion that ended where the
replaced part ends. An Undo and a Redo close a step (T0248), but each lays the whole
changed text out again: with word wrap that is about 8 s in 60 MB, twice. So the fork has a
new function, `close_undo_action()`, which only sets the mark of T0248: tag
`1.5.24-ferrispad.43` (`35b73242`), +31 lines.

**The cursor and the view.** The cursor goes along with its text. In a replaced word it is
as far into the new one. The view keeps its row number: when the replacement adds or takes
away lines above it, other lines are in view, and when the cursor was or gets out of view,
the view moves to it.

**The limit.** FLTK keeps the text that a step took out. A change of more than 100 MB
(removed or inserted, first to last difference) is not kept: it goes the old way, and the
message says "This change is too large to undo. Earlier edits cannot be undone any more
either." For a plugin's text a toast says it. The limit is for one step: several large
steps add up, as they do for typed or deleted text. With a match in every line of a 60 MB
file, each Replace All keeps about 60 MB (measured in the review). Closing the tab frees
it.

**A text that is too large.** FLTK keeps the length in a 32-bit number: a Replace All whose
result was over 2 GiB crashed FerrisPad, and unsaved work was lost. It was so before this
ticket. Now a new text over 1,900 MiB, the most FerrisPad edits at once, is refused while
it is made: "The new text would be larger than the 1.9 GB FerrisPad edits at once. Nothing
was changed.", with the title "Text too large". The document and its undo steps stay. The
same check is in `change_text()`, with a toast, for a text from a plugin. There is one
toast: the plugin's own message is left out when its text was refused, and comes before
ours when the change cannot be undone, so that ours stays. A regular
expression with many groups (`$0$0$0`) is expanded one group at a time, so at most one
more copy of a match is made over the limit.

**The styles** had an undo list too, which nobody used and which kept a second copy: it is
off.

**The colours.** The highlighter stopped at the first of its checkpoints (every 128 lines)
where its state was as before, also inside the replaced part, whose colours were gone. So a
Replace All in a file of more than 128 lines could leave the rest without colours, and an
Undo of it would too. It now goes on to the end of the changed part.

**Replacing the matches** is one pass over the text. Before, each match moved the rest of
the text, and without "Match case" the rest was put in lower case again for each match.

### The reload

Left out: it needs more than this helper.

- The document keeps more than the text about its file: the encoding, the byte order mark,
  how NUL bytes are shown, and for a tail or a range of lines, which bytes of the file it
  stands for. A reload changes them. After an Undo they would belong to the other text, and
  a save would write the old text in the wrong encoding or over the wrong bytes. Undo would
  have to bring them back, or the reload be undoable only when they stay the same.
- A file without unsaved changes is reloaded without asking when another program changed
  it. Each reload of a growing log would keep a copy of the text: it needs a limit for all
  steps together.
- The rest is small: Undo already sets the modified mark, and a save already compares the
  file with the one that was read last (T0236).

## Checks

The regression test on the old code:

```
undo_goes_back_over_replace_all
assertion `left == right` failed: cat: text 4, undo true
  left: "a dog, two dogs, no dog"
 right: "a cat, two cats, no cat"
```

`replace_all_ui` on the old code: the cursor is at 0, not at 22075; and with that check
taken out, "the text and colours" after the Replace All are not those of the same text just
opened.

A result over the limit, with the check taken out (a limit of a few bytes in the test):

```
a_text_over_the_limit_is_refused
assertion `left == right` failed: horse
  left: Ok((2, CanUndo))
 right: Err(TooLong)
```

The plugin's message after ours, before that was changed:

```
a_plugin_message_does_not_hide_the_notice
assertion `left == right` failed: ChangeLimits { text: 100, undo: 2 }
  left: ["This change is too large to undo. [...]", "Tidy: Formatted"]
 right: ["Tidy: Formatted", "This change is too large to undo. [...]"]
```

And the real case, once light and once dark: `replace-all-too-large.sh`, a 20 MB file
whose Replace All would give 2 GB. FerrisPad says so and goes on, the file as it was.

Each condition was changed on purpose, one at a time, and a test failed:

| Changed | Test that fails |
|---------|-----------------|
| `highlight.rs`: no `+ 1` in `changed_to`; `existing_after` for the smaller of the two; no `changed_to` | `replace_all_keeps_the_colours_and_the_place` |
| `buffer.rs`: the limit for Undo gone, `<`, or only one of the two sides | `a_change_over_the_undo_limit_is_not_kept` |
| `buffer.rs`: `at > range.end`; the selection kept | `a_whole_new_text_is_one_undo_step` |
| `buffer.rs`: no `show_insert_position` | `replace_all_keeps_the_colours_and_the_place` |
| `buffer.rs`: no limit for the text, or `>=` | `a_text_over_the_limit_is_refused` |
| `text_ops.rs`: no limit; none at the end | `replace_all_refuses_a_text_that_is_too_long`, `a_text_over_the_limit_is_refused` |
| `text_ops.rs`: the check only after a whole match | `a_text_that_is_too_long_is_not_made` |
| No message for a change that cannot be undone | `replace_all_says_what_became_of_it` |

Without `ed.scroll` no test failed: FLTK keeps the row by itself, so that call is gone.

Time and memory (`tests/replace_all_timing.rs`, release build without LTO, one run, word
wrap on, lines of 50 bytes). "Peak" is above what the process had before, "kept" is after.

| Text | Matches | Options | Before | After |
|------|---------|---------|--------|-------|
| 1 MB | 20,000 | match case | 0.30 s | 0.12 s |
| 1 MB | 1,000 | none | 7.0 s | 0.13 s |
| 60 MB | 12 | match case | 8.2 s, peak 408 MB, kept 57 MB | 7.5 s, peak 384 MB, kept 106 MB |
| 60 MB | 1 | none | 9.8 s, peak 695 MB, kept 0 | 1.3 s, peak 116 MB, kept 0 |
| 60 MB | 1,200,000 | regular expression | 11.4 s, peak 421 MB, kept 3 MB | 9.0 s, peak 422 MB, kept 63 MB |
| 110 MB, over the limit | 2,200,000 | regular expression | not measured | 37.4 s on a loaded machine, peak 663 MB, kept 52 MB; not undoable |

- The times depend on what else runs. Before and after at the same time, on a loaded
  machine, gave for the five rows: 1.1 and 0.41 s, 20.0 and 0.50 s, 13.6 and 15.5 s, 15.1
  and 1.9 s, 18.0 and 15.2 s. So the 60 MB file with 12 matches takes as long as before.
- Most of what is left in the large files is FLTK, which lays out the changed lines again
  for word wrap.
- The random actions test (T0235) has a new action, Replace All. It found that
  a selection stayed and could end inside a character of the new text; Replace All now
  takes the selection away, as before this ticket. After that, 209 sequences of 50
  actions from three seeds, and 199 more after the review: no failure. The new action joins no lines: a long line of many
  scripts is measured wider once it has its colours, and the cursor can go out of view. A
  paste of the same line does the same, so it is not of this ticket.
- `scripts/gates.sh`: green, zero warnings. The commit hook ran it.
- `docs/pr/scenarios/replace-all-undo.sh`, light and dark, before and after.

## Not checked

- Windows, macOS and Wayland by hand. CI runs the undo tests on Linux and macOS.
- The toast for a text from a plugin, on the screen. The messages sent are tested
  (`a_plugin_message_does_not_hide_the_notice`) for a menu action, not for Accept in a split view.
- The message over the limit for Undo was seen in a build with a lower limit, not with a file of
  100 MB.

## Approved (2026-12-30)

The user approved the PR and its merge, with the choices the page marks:
the limit of 100 MB, the words, the message for plugins and the place of the cursor.
