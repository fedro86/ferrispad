---
id: T0236
title: Save asks before it writes over changes another program made
status: done
created: 2026-12-28
severity: moderate
area: robustness
release: 1.0.0
depends-on: [T0213, T0216]
issue: 496
---

## Goal

FerrisPad notices that a file changed on disk when its window gets the focus.
Save itself never looks. If another program changes the file while FerrisPad
keeps the focus (a sync client, a formatter, a script, an agent in the
terminal panel), or before unsaved edits are restored after a restart, the
next Save writes over that change without a word, and it is lost.

## In scope

- Save of a file that exists compares what is on disk with what the tab read
  or wrote last, right before it writes, and asks when it differs: save over
  it, or cancel. The question reuses T0213's, for a file that could not be
  reloaded, and its words.
- The same for Save of a part (a tail or a line range), Save with Encoding,
  "save" in the question at closing or quitting, and a save asked by a
  plugin or over MCP (these must not hang on a question: decide and record).
- A session's restored edits remember the state of the file they were made
  on, so that a change made while FerrisPad was closed is seen too.
- A file deleted, then created again by another program, counts as changed.
- No question when the bytes on disk are the ones the tab knows, whatever
  the time stamp says (a `touch`, a copy that keeps the text), if that can be
  told without reading a large file whole.

## Out of scope

- Merging the two versions, or showing a diff.
- Watching files in the background: FerrisPad has no watchers.
- Two windows that write the session file at the same instant.

## How to test

### Regression test (red first)

In the main-thread tests of `src/app/controllers/file.rs`: open a file, type,
write other text to the file from the test, save without a focus event.

- Before: the file holds the tab's text, the other text is gone, and nothing
  was asked. After: the question is asked, and Cancel leaves the file alone.
- The same for edits restored from a session after the file changed.

### By hand

1. Open `a.txt` in FerrisPad, type a word, and stay in the window.
2. In its terminal panel: `echo other > a.txt`.
3. Ctrl+S. Expect the question (before: "other" is overwritten silently).

## Acceptance criteria

- [x] No way of saving replaces a change FerrisPad has not seen without
      asking or, where nobody can be asked, without refusing and saying so.
- [x] Ordinary saves ask nothing, also twice in a row, after Save As, after
      a Reload, and on file systems with coarse time stamps.
- [x] The question is shot, light and dark.
- [x] The regression test failed before the fix, for the bug's reason.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `src/app/controllers/file.rs`, `src/app/controllers/session.rs`,
  `src/app/services/session.rs`, `src/app/domain/document.rs`, `src/dispatch.rs`

## Notes

- Found while reviewing T0213 (PR #469). Its page lists what is left.
- In 1.0.0 by the user's decision of 2026-12-28.

## Every path that writes a user's file

What each one knew about the disk before this ticket, and what it does now.
"The state" is `Document::disk`: the size, time and, up to 4 MiB, the
SHA-256 of the file the tab read or wrote last.

| Path | What it knew | Now |
|------|--------------|-----|
| Save of a whole file | nothing, except after a refused Reload (T0213) | compares the state right before the write, and asks |
| Save with Encoding | the same | goes through Save, so the same |
| Line Endings (Format menu) | writes nothing: it edits the text | the Save that follows asks |
| Save in the questions at closing a tab, at quitting ("Save All"), and with tabs off at New or Open | goes through Save | the same as Save. Cancel leaves the tab unsaved, so the closing or quitting stops, as it did for any save that did not happen |
| Save of a part (tail, lines, viewer page) | its own bytes' SHA-256 (T0209) | unchanged: it writes only while the file still holds those bytes, else it refuses and says so. A change elsewhere in the file is kept, so there is nothing to ask |
| Save As onto the tab's own file | only the file's name, which the dialog asks about | compares the state, and asks |
| Save As onto another file | the dialog's own question | unchanged: no tab state says anything about that file |
| The first save of a new file (command line) | nothing | the tab knows there was no file: one made meanwhile is asked about |
| A plugin's `write_file` | nothing | refuses when the file is not as this plugin call left it (read, wrote, created, moved or removed it), and says why |
| A plugin's `create_file`, `remove`, `rename` | `create_file` refuses an existing file | write as before; `write_file` knows what they did |
| A plugin's `modified_content` (save hook, a widget's button) | changes the text to save, or the tab's text | written by Save, so the same as Save |
| MCP | has no tool that writes a file or asks for a save | unchanged, nothing to refuse |
| A review that is closed or accepted (`show_diff`, `preview_edit`) | FerrisPad writes no file: it loads the file again, or answers the agent, which writes | unchanged; what the agent wrote is a change like any other |

No plugin call and no MCP tool saves a tab, so no question can hang one.

## What was done

- `services/disk_state.rs`: `DiskState`, and one function, `changed(path)`,
  that answers "is this another file than the one the tab knows?". All the
  saves above use it, `write_file` too, and the focus check for a tab with
  edits.
  - Up to **4 MiB** (`COMPARE_LIMIT`) the bytes decide, by SHA-256, whatever
    the time says. So a `touch` or a copy with the same text asks nothing,
    and a write of the same length within one tick of a coarse clock is
    still seen. Always comparing costs a read that "time first" would
    sometimes save, but time alone misses exactly that write.
  - Above 4 MiB the size and the time decide, and nothing is read. A `touch` of such a
    file asks one question too many; a write that keeps both the size and
    the time is not seen.
  - A file that is gone is no change: the save creates it again. A file
    where the tab knew of none is one.
  - A file that cannot be looked at refuses the save, with the error.
  - The size is compared with the size the file system gave, not with the
    length of the text: `/proc` and some FUSE mounts say 0 for a file that
    has bytes. (After a write above 4 MiB it is the length written, so that
    lines another program added meanwhile count. On such a mount, such a
    file is asked about at the save after that.)
- The state is taken before a read and holds the bytes that were read, so a
  write during the load counts as a change. After a save it is the bytes
  written. "Save Anyway" writes, so the tab knows the file as its own again.
  Cancel writes nothing: the next
  Save asks again. The focus check, which runs as soon as the question closes,
  does not ask about the same change a second time (found in the screenshots).
- **After a save that failed**, one rule for Save, Save As onto the tab's own
  file and `write_file` (`write_whole` says which case it was):
  - The file was never touched (read-only, say): the tab knows no more than
    before. The next save asks again about another program's change, also
    after "Save Anyway".
  - The write stopped half way (a full disk): the file holds FerrisPad's own
    bytes, so nothing is asked about them. The tab has the only whole copy
    of the text: it is marked as unsaved, edited or not, and the focus check
    does not load the cut file over it. A part of a file is marked too; its
    next save refuses, because its lines are not there any more, and Save As
    keeps them.
  - Save As onto another file that fails leaves the tab as it was.
- It replaces T0213's `reload_failed`: a failed Reload leaves the state
  alone, so the save asks. That now also holds after a restart, which T0213
  listed as a limit.
- "Keep Mine" takes the state from before its question opened. A file
  written while that question is open is a new change.
- The session records the state with a whole file's unsaved edits (`disk`).
  A value it does not understand reads as missing.
- The question has T0213's title, buttons and words, without "and could not
  be reloaded", which is not true in every case any more: "'a.txt' was
  changed on disk: this tab holds the text from before the change. Saving
  replaces what the file holds now. Save anyway?" Cancel is the default.
- A tab with edits whose file was only touched no longer gets the "modified
  externally" question at the next focus.

## Limits, on purpose

- **The gap.** Another program can still write between the look and the
  write. There is no lock. In Save the two calls follow each other: the
  plugins' save hooks run before the look. If the question was asked, the
  answer covers what the file holds when it is given.
- **Sessions from before this ticket** do not say which file the edits were
  made on: the file is taken as it is at the restore, as before, once.
- **An error that comes only when the file is closed** (a quota, a network
  file system) is not seen: the save counts as done, as before.
- `write_file` knows only what the same plugin call did, and of a folder it
  moved or removed only the files it had seen. A plugin
  that writes a file it did not read replaces it, as its documentation says.
  No official plugin uses `write_file` (checked in `ferrispad-plugins`:
  file-explorer uses `create_file`, `create_dir`, `rename` and `remove`; the
  others write no file). All five were also run with this change
  (`official-plugins.sh`): they load, and their panels work.

## The red tests (on `fb561a47`, before the fix)

```
a_save_asks_before_it_replaces_an_unseen_change
  assertion `left == right` failed: another text: Save replaced it
  left: "xold\n"   right: "other text\n"
restored_edits_ask_before_they_replace_a_change
  (case, questions asked, the file after Cancel)
  left: [("changed while closed", 0, "xold\n")]   right: []
a_save_as_onto_its_own_changed_file_asks
  assertion `left == right` failed: Save As replaced the changed file
  left: "xold\n"   right: "other text\n"
write_file_refuses_a_change_made_since_the_plugin_read_the_file
  left: "four\n"   right: "theirs\n"
```

Found in the screenshots of the first version, red on it (`862f9ce7`):

```
a_cancelled_save_is_not_asked_about_again_at_the_focus
  assertion `left == right` failed: at the focus, edited: true
  left: [DocumentId(1)]   right: []
```

Found in the review, red on `b03b605a`:

```
a_save_cut_short_keeps_the_text_and_asks_nothing
  (unsaved, tab bar drawn again, told at the focus, asked, the file)
  left: ["Save, edited false: (false, false, 1, 0, \"old text\\n\")",
         "Save, edited true: (true, false, 0, 0, \"xold text\\n\")",
         "Save As, edited false: (false, false, 1, 1, \"old \")",
         "Save As, edited true: (true, false, 1, 1, \"xold\")"]
  right: []
a_part_save_cut_short_keeps_the_text
  assertion failed: o.tabs.active_doc().expect("the part").is_dirty()
a_save_anyway_that_wrote_nothing_asks_again
  the next Save replaced it: left: "xold\n"   right: "other text\n"
a_file_whose_size_is_not_its_length_is_not_a_changed_one
  panicked: as it was read
write_file_knows_the_plugins_own_remove_create_and_rename
  remove, create: The file changed on disk since it was read: nothing was written
  rename over it: The file changed on disk since it was read: nothing was written
```

Found in the second review, red on `bbcca709`:

```
write_file_knows_the_plugins_own_remove_create_and_rename
  rename a file never read, theirs: assertion failed!
```

Five more tests or cases hold what no test held: with the refresh after a
failed save, the link in Save As, the refusal of a file that cannot be looked
at, a restored part's state, and the reset of a new document taken out, each
one's test fails.

Two older tests changed with the behaviour: `a_save_after_a_failed_reload_asks`
expects the new words, and `a_folder_unreadable_for_a_moment_does_not_lose_the_file`
now changes the file's text, since a touch alone no longer asks.
`the_bom_travels_with_the_copy_when_the_file_changed` answers the question.

## Measurements (2026-12-28, Linux x86_64, btrfs on NVMe, optimised build)

Median of the file work of a save, the same bytes written each time:

| File | Write and stat, before | Look, write and state, now | The look alone |
|------|-----------------------:|---------------------------:|---------------:|
| 10 KB | 0.18 ms | 0.20 ms | 0.03 ms |
| 1 MiB | 1.2 ms | 4.3 ms | 1.7 ms |
| 4 MiB | 2.9 ms | 14.5 ms | 6.3 ms |
| 100 MB | 65 ms | 71 ms | 0.003 ms |

At 100 MB the look is one `stat`; the rest of the difference is the noise of
writing 100 MB on a busy machine. 4 MiB is where the comparison stays under
about 12 ms, which nobody sees. The tool that measured it included
`disk_state.rs` itself, outside the repository.

## How to test (as run)

1. `FERRISPAD_GATES_CMD='nix develop -c cargo test --test fltk_main_thread save' scripts/gates.sh`,
   `... cargo test disk_state`, `... cargo test write_file`.
2. By hand, as in *By hand* above; and with the edits restored: type a word,
   quit with "Quit Without Saving" (Session Restore: Full), change the file,
   start FerrisPad again, Ctrl+S.

## Approved (2026-12-29)

The user approved the PR and its merge.
