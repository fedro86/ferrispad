---
id: T0205
title: A file with NUL bytes opens whole, with each NUL shown, and cannot be saved over by accident
status: review          # todo | review | done
created: 2026-12-15
severity: moderate      # severe | moderate | minor   (for audit-derived tickets)
area: robustness        # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: []          # other ticket IDs that must land first
issue: 421              # GitHub issue number, filled when work starts
---

## Goal

Reported in GitHub issue #420: FerrisPad silently truncates a text file at
its first NUL byte (0x00). The editor shows the text up to the NUL and
nothing after it: the rest of that line and every later line are gone, with
no warning. Windows Notepad shows the whole file.

The cause: every load path hands the file's text to FLTK with
`TextBuffer::set_text`, and fltk-rs converts it to a C string, which ends at
the first NUL (`CString::safe_new` in fltk 1.5.24, `src/utils/mod.rs`).

The display is only half of it. Save writes the buffer back
(`buffer_text_no_leak`, `src/app/controllers/file.rs` ~559–577 and
~641–660), and the buffer holds only the text before the NUL. So opening
such a file, typing one character and saving **deletes everything after
the NUL from the disk**, without a word. That data loss is the defect this
ticket must close.

After this ticket, a file with NUL bytes opens whole, each NUL is visible,
the user is told that FerrisPad will not save it, and Save and Save As
refuse it, so nothing the user does in the tab writes a changed copy of
it. Editing stays possible (see *Notes*: why not read-only).

## In scope

This is a defect: the bugfix loop of `.agents/rules/work-sequence.md`
applies, in this order.

1. **Red tests first** (see *How to test*). Run them on the unfixed code
   and record the failing run. They must fail **because of the NUL**: the
   buffer ends at `Port: 64839`, the file on disk is cut after the save.
   A compile or fixture error is not a red test.
2. **Simplify before patching.** Read the code before choosing the fix,
   and look for the restructuring that removes the whole class, not one
   case. What is known so far:
   - the same "read the file → `set_text` → plain styles → clear the
     flags" sequence is written out at least eight times: `open_file_content`
     (`src/app/controllers/file.rs` ~849, the tab branch through
     `TabManager::add_from_file` and the no-tab branch), reload (~727–739),
     the other `set_text(&content)` loads (~898, ~960, ~1018, ~1084) and
     session restore (`src/app/controllers/session.rs` ~245–290, the file
     and its temp copy). A fix applied to each copy is patch-on-patch; one
     load function that every path calls is the likely shape;
   - the truncation happens at the FLTK boundary, in both directions:
     cfltk's `Fl_Text_Buffer_set_text`, `_insert`, `_append` take a C
     string, and `Fl_Text_Buffer_text` / `_text_range` return one
     (`buffer_text_no_leak`, `text_range_bytes_no_leak` in
     `src/app/infrastructure/buffer.rs`). FLTK's C++
     `insert(pos, text, length)` takes a length, but cfltk does not expose
     it. So a NUL cannot reach the buffer and come back out as one;
   - write the findings in the ticket: what you simplified, and why the
     chosen shape closes the class.
3. **Fix, to this behaviour** (the user's choice for #420, with the
   fallback the user approved on 2026-12-15):
   - the whole file is in the buffer and on screen, each NUL shown as
     U+FFFD REPLACEMENT CHARACTER (`�`);
   - FerrisPad says once, on open, that the file holds NUL bytes and will
     not be saved, through a mechanism it already has (the Warning toast;
     no new dialog style);
   - edits are allowed, but Save and Save As refuse a document that holds
     NUL bytes, with a message saying why, before anything is written
     (before the plugin save hooks and the file dialog). The close-tab
     and tabs-off "Save" answers go through Save, so they refuse too.
     (Writing `�` back would change the file's bytes. A file that already
     held a real `�` would make a reverse mapping wrong.)
4. **Verify**: the red tests are green, and the gates pass.

## Out of scope

- Editing a file with NUL bytes and saving the NULs back exactly
  (a byte-exact mode). If users ask for it, it is a ticket of its own.
- Other control characters (0x01–0x1F) and invalid UTF-8: they do not
  truncate the buffer. Invalid UTF-8 already fails `read_to_string` with an
  error message; that stays as it is.
- Binary-file detection or a hex view.
- A read-only tab (see *Notes*). If wanted, it is a ticket of its own.
- The large-file read-only viewer's own display. The tail and chunk modes
  and the large-file streaming load are fixed for free by the same helper
  (see *What was done*).
- Blocking text that plugins or MCP edits put into such a document: the
  Save refusal covers it.

## How to test

### Regression test

```bash
scripts/gates.sh                                                   # all of it, UI tests on a private display
nix develop -c cargo test --lib nul_bytes                          # Linux host: the pure helper's tests
nix develop -c cargo test --test fltk_main_thread nul              # the load/save checks: they build FLTK buffers, so only on a private display (through scripts/gates.sh, or xvfb-run as gates.sh does)
```

Red tests first (they must fail on `master` abde355 for the bug's reason):

- `a_file_with_a_nul_byte_loads_whole`: write
  `"Port: 64839\0 [after NUL]\r\nThis line should be visible.\r\n"` to a
  temp file, open it through `FileController`, and assert the document's
  buffer contains `[after NUL]` and `This line should be visible.`.
  Before the fix: the buffer is `"Port: 64839"` only.
- `saving_a_nul_file_writes_nothing`: open the same file, insert a
  character, save; assert the file's bytes on disk are unchanged and the
  save returned the refusal. Before the fix: the file on disk is cut at the
  NUL.
- `reloading_a_nul_file_loads_whole` and `restoring_a_nul_file_loads_whole`:
  reload and session restore of the same file give the same whole content.
  Before the fix: both buffers are `"Port: 64839"`.
- `a_nul_tail_or_chunk_is_never_saved` (added with the fix): a tail or a
  chunk of a large file with a NUL loads whole, and its save, which writes
  that range back into the file, refuses.

Pure tests for the helper (no NUL, one NUL, several, a NUL at the start and
at the end, a file that already contains `�`).

### Manual repro

1. Make the reporter's file (any host):
   `printf 'Port: 64839\0 [after NUL]\r\nThis line should be visible.\r\n' > /tmp/nul.txt`
   (on Windows, the PowerShell line in issue #420).
2. Start a debug build with a throwaway config (a person at the keyboard,
   never an agent): `XDG_CONFIG_HOME=$(mktemp -d) nix develop -c cargo run -- /tmp/nul.txt`
   on Linux; `cargo build && HOME=$(mktemp -d) target/debug/FerrisPad /tmp/nul.txt`
   on macOS.
3. Expect: both lines, with `�` after `64839`, and the notice (an orange
   toast for 4 s: "test_file.txt contains NUL bytes, shown as �: FerrisPad
   will not save it"). Type a character: it is typed, and the tab shows
   unsaved changes. Ctrl+S, and File → Save As…: the "Error" message
   "… was not saved. The file contains NUL bytes, …", and no file dialog.
   Close the tab and answer Save: the same message, and the tab stays
   open; answer Discard to close it.
   `cmp /tmp/nul.txt <(printf 'Port: 64839\0 [after NUL]\r\nThis line should be visible.\r\n')`
   is silent.
   Before: only `Port: 64839`; typing and Ctrl+S cut the file at the NUL.

## Acceptance criteria

- [x] A file with NUL bytes opens with its whole content, each NUL shown as `�`.
- [x] Save and Save As (and the close-tab and tabs-off Save answers)
      refuse a document that holds NUL bytes and say why, so no edit
      reaches the file on disk. Edits stay possible.
- [x] On open, a Warning toast says the file holds NUL bytes and will not
      be saved.
- [x] Open, reload and session restore all go through one load function
      (or the ticket says why another shape closes the class better).
- [x] The ticket records the red run and what was simplified.
- [x] Files without NUL bytes behave exactly as before (existing tests green).
- [x] Regression tests added and green; they failed before the fix.
- [x] `scripts/gates.sh` passes (fmt, clippy with `-D warnings`, tests).
- [x] Screenshots with new-pr's `compare.sh` (the notice and the `�`), light and dark.

## Affected files

- `src/app/controllers/file.rs` — the load paths and the save refusal
- `src/app/controllers/session.rs` — session restore
- `src/app/domain/document.rs` — the "holds NUL bytes" mark
- a small pure helper, e.g. in `src/app/services/text_ops.rs`, with its tests
- `src/app/controllers/tabs.rs` — `add_from_file` takes a `FileText`,
  `add_from_buffer` the mark
- `src/ui/dialogs/large_file.rs` — the streaming load maps each chunk
- `src/app/state.rs` — `FileAction::Notice` shown as the Warning toast
- `tests/fltk_main_thread.rs` — the regression checks
- `docs/pr/scenarios/nul-bytes.sh`, `fixtures/nul-bytes.txt` — the screenshots
- `CHANGELOG.md` — the Fixed line

## What was done

### The red run

On `master` abde355, before any fix:
`~/Code/personal/ferrispad-wt/T0205.saved/red-run.log`
(`cargo test --test fltk_main_thread nul_`, private Xvfb). All four fail
because of the NUL:

- `a_file_with_a_nul_byte_loads_whole`: "open, tabs true: the buffer stops
  at the NUL: \"Port: 64839\"";
- `saving_a_nul_file_writes_nothing`: "Save changed the file on disk:
  \"xPort: 64839\"" (the 56-byte file became 12 bytes);
- `reloading_a_nul_file_loads_whole`: "reload: the buffer stops at the
  NUL: \"Port: 64839\"";
- `restoring_a_nul_file_loads_whole`: "restore: the buffer stops at the
  NUL: \"Port: 64839\"".

### What was simplified

The class of the defect is "text read from a file reaches FLTK as a C
string". Every load path read the file itself and wrote the buffer itself,
so a fix in one path would have left the others. Now:

- **One mapping.** `text_ops::show_nul_bytes` turns each NUL into U+FFFD
  (`�`) and says whether there was any. `FileText::from_file`
  (`domain/document.rs`) is the only way file text becomes document text:
  the text for the buffer plus the "held NUL bytes" mark.
- **One load.** `Document::load_text(&FileText)` sets the text, the plain
  styles, no unsaved changes, no checkpoints, diagnostics or tree cache
  of the old text, a full-file range, the cached line count and the mark.
  `Document::new_from_file` builds an empty document and calls it. Every
  path goes through it:
  open with tabs on (`TabManager::add_from_file`) and off, the command
  line's new file, reload, tail and chunk (tabs on and off), and session
  restore. The eight hand-written copies of "set_text → styles → clear the
  flags" are gone; a new load path has to bring a `FileText`, and so the
  mapping, with it.
- **The streaming load** of large files (`load_to_buffer_with_progress`)
  appends chunk by chunk into a buffer, so it cannot use `FileText`
  whole: each chunk goes through the same `show_nul_bytes`, and the mark
  travels in `StreamLoadResult::Success { buffer, nul_bytes }` to
  `Document::new_from_buffer`. That came for free, as the ticket allowed.
- **Session temp copies** hold the buffer's own text, so no NUL; they go
  through `FileText::from_file` anyway, as everything read does.
- **One refusal.** `save_refusal(&Document)` is the first thing
  `file_save` and `file_save_as` ask, before the plugin save hooks, the
  partial (tail/chunk) save and the file dialog. The close-tab and
  tabs-off "Save" answers go through `file_save`: refused, the tab stays
  open with its changes, and Discard closes it.
- **One notice.** `nul_notice` adds a `FileAction::Notice` to the load's
  actions, shown as the existing Warning toast. Session restore shows no
  toast at startup: the Save refusal still explains.

A side effect of the one load: the tabs-off open used to keep the
replaced document's `partial_info`, so opening a normal file over a tail
(tabs off) left it saving as a tail. `load_text` resets it to a full
file, and the tail and chunk paths set their range after it.

### Verification

- The red checks, plus `a_nul_tail_or_chunk_is_never_saved`, are green:
  `T0205.saved/green-run-fffd.log` (5/5), and `cargo test --lib nul_bytes`
  (2/2).
- `scripts/gates.sh` passes on the whole change: `T0205.saved/gates-fffd.log`.
- Screenshots: `compare.sh docs/pr/scenarios/nul-bytes.sh` (master abde355
  vs the branch, light and dark, fonts 16 and 18). Master shows only
  `Port: 64839`, and its Save cuts the file on disk (the reload shows
  `xPort: 64839`). The branch shows both lines with `�` and the toast, and
  refuses the Save with the Error dialog. After the reload, the file is
  unchanged.
- **The look is the user's OK** (2026-12-15): `�` in the editor, the
  Warning toast and the refusal dialog, on the U+FFFD montages. A first
  build showed `␀` instead; see *Notes*.

### Read-only: not built

The six entry points a read-only tab would need are listed in *Notes*.
The user approved the fallback on 2026-12-15: edits allowed, Save and
Save As refused.

### Not changed

- The read-only viewer of files over the editable limit draws its lines
  with its own buffer, and a NUL still ends a line there. It saves
  nothing; its "Open" button hands the range to the chunk path, which is
  fixed.
- Text that plugins or MCP edits put into a marked document is not
  blocked: the Save refusal covers it.

## Notes

- Origin: GitHub issue #420 (johtoGit, 2026-12-15). The reporter's file is
  UTF-8 with one NUL after `Port: 64839`; Notepad shows it whole.
- The issue is public and was triaged as an ordinary robustness bug (data
  loss on the user's own file), not a private security fix.
- **Why not read-only** (the user's decision, 2026-12-15, on the
  implementer's finding). FerrisPad has no read-only tab today. Its editor
  is one `Fl_Text_Editor` that all tabs share, FLTK has no read-only mode
  for it, and the buffer's modify callback runs after a change and cannot
  stop it. A read-only tab would need a guard at each of six places that
  write the active buffer:
  1. the editor's `handle()`: typing, FLTK's own Ctrl+V/X/Z, the Tab
     handler in `main.rs`, Paste events (X11 middle click), text
     drag-and-drop;
  2. Edit → Undo/Redo/Cut/Paste (`dispatch.rs`, `handle_edit`);
  3. Find & Replace: Replace and Replace All (`ui/dialogs/find.rs`);
  4. an accepted MCP diff or split review (`SplitViewAccept`);
  5. plugin writes to the buffer (`controllers/widget.rs`, the modified
     content of `hook_dispatch`);
  6. plugin commands run by a shortcut.
  Six scattered guards, with nothing to stop a new entry point from
  skipping one, is the patch-on-patch this ticket avoids. A read-only tab
  would be a ticket of its own, built around one "the active document is
  read-only" check that every edit path calls. Not opened: the user
  decides if and when. The fallback, Save and Save As refused with edits
  allowed, closes the data loss on its own.
- **Why `�` and not `␀`** (the user's decision, 2026-12-15, on the
  screenshots). The first build showed each NUL as U+2400 SYMBOL FOR NULL.
  At normal size the font's glyph read as a smudge: the line looked like
  `64839% [after NUL]`, and in the toast "shown as ␀" looked like "shown
  as ’". Every font draws U+FFFD REPLACEMENT CHARACTER large and clear.
  It is also what FerrisPad already shows for bytes that are not UTF-8
  where it reads a large file lossily (the streaming load, tail and
  chunk). A file that already holds a real `�` reads the same as a NUL,
  which is one more reason the text is never written back.
- Reply to the reporter on #420 only after the user's OK, in short plain
  prose.
