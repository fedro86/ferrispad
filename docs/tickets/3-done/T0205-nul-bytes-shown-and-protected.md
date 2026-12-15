---
id: T0205
title: A file with NUL bytes opens whole, each NUL shown, and saves with its NUL bytes in place
status: done            # todo | review | done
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
(`buffer_text_no_leak`, `src/app/controllers/file.rs`), and the buffer
holds only the text before the NUL. So opening such a file, typing one
character and saving **deletes everything after the NUL from the disk**,
without a word. That data loss is the defect this ticket must close.

After this ticket, FerrisPad does at least what Windows Notepad does: a
file with NUL bytes opens whole, each NUL visible, and it can be edited and
saved. It also keeps the file intact, which Notepad does not (Notepad turns
each NUL into a space on save): Save and Save As write each NUL back where
it was. The one file FerrisPad cannot write back safely, one that also
holds both placeholder characters, is refused with the reason (the user's
design, 2026-12-15: see *Notes*).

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
     (the tab branch through `TabManager::add_from_file` and the no-tab
     branch), reload, the tail, chunk and large-file loads, and session
     restore (`src/app/controllers/session.rs`, the file and its temp
     copy). A fix applied to each copy is patch-on-patch; one load
     function that every path calls is the likely shape;
   - the truncation happens at the FLTK boundary, in both directions:
     cfltk's `Fl_Text_Buffer_set_text`, `_insert`, `_append` take a C
     string, and `Fl_Text_Buffer_text` / `_text_range` return one
     (`buffer_text_no_leak`, `text_range_bytes_no_leak` in
     `src/app/infrastructure/buffer.rs`). FLTK's C++
     `insert(pos, text, length)` takes a length, but cfltk does not expose
     it. So a NUL cannot reach the buffer and come back out as one;
   - write the findings in the ticket: what you simplified, and why the
     chosen shape closes the class.
3. **Fix, to this behaviour** (the user's design, 2026-12-15):
   - at load, each NUL is shown as a placeholder character that occurs
     nowhere else in the loaded text: U+FFFD REPLACEMENT CHARACTER (`�`)
     by preference, U+00A4 CURRENCY SIGN (`¤`) when the file already
     holds a real U+FFFD, and always in the streaming load of large files
     (see *What was done*). The document records which one;
   - Save and Save As write every occurrence of that placeholder back as
     0x00, and the rest of the text as it is;
   - a file that holds NUL bytes, U+FFFD and U+00A4 has no safe
     placeholder: only then are Save and Save As refused, with a message
     saying why, before anything is written (before the plugin save hooks
     and the file dialog);
   - FerrisPad says once, on open, that the file holds NUL bytes and how
     they are shown, through a mechanism it already has (the Warning
     toast): "they are kept when you save", or, for the refused case,
     "FerrisPad will not save it".
4. **Verify**: the red tests are green, and the gates pass.

## Out of scope

- Other control characters (0x01–0x1F) and invalid UTF-8: they do not
  truncate the buffer. Invalid UTF-8 already fails `read_to_string` with an
  error message; that stays as it is.
- Binary-file detection or a hex view.
- A read-only tab (see *Notes*). If wanted, it is a ticket of its own.
- The large-file read-only viewer's own display. The tail and chunk modes
  and the large-file streaming load are fixed by the same helpers (see
  *What was done*).

## How to test

### Regression test

```bash
scripts/gates.sh                                                   # all of it, UI tests on a private display
nix develop -c cargo test --lib nul_bytes                          # Linux host: the pure helper's tests
FERRISPAD_GATES_CMD='nix develop --command cargo test --test fltk_main_thread -- nul_ load_text_keeps save_as_never' scripts/gates.sh
                                                                   # the load/save checks: they build FLTK buffers, so only on the gates' private display
```

The first red tests (they failed on `master` abde355 for the bug's reason):

- `a_file_with_a_nul_byte_loads_whole`: write
  `"Port: 64839\0 [after NUL]\r\nThis line should be visible.\r\n"` to a
  temp file, open it through `FileController`, and assert the document's
  buffer holds both lines, the NUL shown as `�`. Before the fix: the
  buffer is `"Port: 64839"` only.
- `reloading_a_nul_file_loads_whole` and `restoring_a_nul_file_loads_whole`:
  reload and session restore of the same file give the same whole content.
  Before the fix: both buffers are `"Port: 64839"`.

The round trip, red first on a49e46b (the refusal build, as reviewed),
where the old refusal made them fail:

- `editing_a_nul_file_saves_its_nul_bytes`: open, type `x`, Save; the
  file on disk is `x` followed by the original bytes, the 0x00 in place.
- `a_nul_file_with_a_real_replacement_character_round_trips`: a file with
  a NUL and a real U+FFFD shows the NUL as `¤`; after an edit and Save,
  the NUL is 0x00 again and the real U+FFFD is kept.
- `a_nul_file_with_both_placeholders_is_never_saved`: a file with a NUL,
  a real U+FFFD and a real U+00A4: Save is refused with a message naming
  both characters, and the bytes stay as they were. Since the review of
  5b39d11, the open's one notice must say "will not save it", never
  "kept".
- `save_as_writes_the_nul_bytes_back`: Save As of the reporter's file
  writes it, NUL byte included, to the new path.

With the fix, and kept from the review of #422 where they still apply:

- `a_nul_tail_or_chunk_saves_its_nul_bytes`: a tail or a chunk of a large
  file, tabs on and off: loaded whole, and its save, which writes that
  range back into the file, writes the NUL back.
- `a_large_nul_file_streams_whole_and_saves_its_nul_bytes`: the streaming
  load shows the NUL as `¤`; `open_large_file_buffer`, tabs on and off,
  gives a document that knows it, one notice, and a save that writes the
  NUL back. Since the review of 5b39d11, a large file without NUL bytes
  but with a real `¤` and `�` streams as `NulBytes::None`, with no
  notice, and its save writes both characters as themselves.
- `save_as_never_asks_for_a_path_without_a_safe_placeholder`: for the
  refused case the path picker is never called and nothing is written; a
  plain document still goes through the picker.
- `restoring_unsaved_nul_edits_keeps_the_nul_bytes`: the session's copy of
  unsaved edits holds the NUL byte; restored from it, the edits show
  again and a save would write the NUL back, even when the file on disk
  has lost its NUL bytes meanwhile.
- `restoring_unsaved_edits_of_an_unsafe_nul_file_stays_refused` (review
  of 5b39d11): a file with NUL bytes, `�` and `¤`, edited and not saved,
  saved in a session and restored: the document is still `Unsafe`, and
  Save refuses it with the file unchanged.
- `tabs_off_new_after_a_nul_file_can_be_saved` (red first in the review):
  with tabs off, File → New leaves nothing of the file's NUL mark.
- `load_text_keeps_nothing_of_the_old_text` (`document.rs`).

Pure tests for the helpers (`text_ops.rs`): the placeholder for each case,
that it never collides with a character of the text, the round trip
(`show_nul_bytes` then `NulBytes::restore` gives the original text back),
and the streaming load's rule.

### Manual repro

1. Make the reporter's file, and one with a real U+FFFD too (any host):
   `printf 'Port: 64839\0 [after NUL]\r\nThis line should be visible.\r\n' > /tmp/nul.txt`
   (on Windows, the PowerShell line in issue #420);
   `printf 'a\0b\xef\xbf\xbdc\n' > /tmp/nul-fffd.txt`.
2. Start a debug build with a throwaway config (a person at the keyboard,
   never an agent): `XDG_CONFIG_HOME=$(mktemp -d) nix develop -c cargo run -- /tmp/nul.txt /tmp/nul-fffd.txt`
   on Linux; `cargo build && HOME=$(mktemp -d) target/debug/FerrisPad /tmp/nul.txt /tmp/nul-fffd.txt`
   on macOS.
3. Expect, in `nul.txt`: both lines, with `�` after `64839`, and an orange
   toast for 4 s: "nul.txt contains NUL bytes, shown as �: they are kept
   when you save". Type `x` at the start and Ctrl+S: the tab is saved.
   `od -c /tmp/nul.txt | head -1` shows `x P o r t : 6 4 8 3 9 \0`.
4. In `nul-fffd.txt`: `a¤b�c`, toast "… shown as ¤ …". Type `x`, Ctrl+S:
   `od -c` shows `x a \0 b 357 277 275 c`.
   Before: only `Port: 64839`; typing and Ctrl+S cut the file at the NUL.

## Acceptance criteria

- [x] A file with NUL bytes opens with its whole content, each NUL shown as
      `�`, or as `¤` when the file holds a real `�`.
- [x] Save and Save As write each NUL back as 0x00 and the rest as it is:
      a file edited and saved is the original with the edit.
- [x] A file that holds NUL bytes, `�` and `¤` is refused on Save and Save
      As, with the reason, and its bytes stay as they were.
- [x] On open, a Warning toast says the file holds NUL bytes, how they are
      shown, and whether they are kept or the file will not be saved.
- [x] Open, reload and session restore all go through one load function,
      and every save through one function that writes the NUL bytes back.
- [x] The ticket records the red runs and what was simplified.
- [x] Files without NUL bytes behave exactly as before (existing tests green).
- [x] Regression tests added and green; they failed before the fix.
- [x] `scripts/gates.sh` passes (fmt, clippy with `-D warnings`, tests).
- [x] Screenshots with new-pr's `compare.sh` (the toasts, `�` and `¤`, the
      refused case), light and dark, and the user's OK on the look.

## Affected files

- `src/app/services/text_ops.rs` — `NulBytes`, `show_nul_bytes`,
  `NulStream`, with their tests
- `src/app/domain/document.rs` — `FileText`, `load_text`, the placeholder
  on the document, `text_for_disk`, `restore_unsaved_text`
- `src/app/controllers/file.rs` — the load paths, `disk_text` for Save and
  Save As, the notice, File → New with tabs off, Save As's injectable
  picker
- `src/app/controllers/session.rs`, `src/app/services/session.rs` —
  session restore, and the session's copy of unsaved edits
- `src/app/controllers/tabs.rs` — `add_from_file` takes a `FileText`,
  `add_from_buffer` the placeholder
- `src/ui/dialogs/large_file.rs` — the streaming load through `NulStream`
- `src/app/state.rs` — `FileAction::Notice` shown as the Warning toast
- `tests/fltk_main_thread.rs` — the regression checks
- `docs/pr/scenarios/nul-bytes*.sh`, `_nul-bytes-steps.sh`,
  `fixtures/nul-bytes*.txt` — the screenshots
- `CHANGELOG.md` — the Fixed line

## What was done

### The red runs

On `master` abde355, before any fix:
`~/Code/personal/ferrispad-wt/T0205.saved/red-run.log`
(`cargo test --test fltk_main_thread nul_`, private Xvfb). All four fail
because of the NUL:

- `a_file_with_a_nul_byte_loads_whole`: "open, tabs true: the buffer stops
  at the NUL: \"Port: 64839\"";
- `saving_a_nul_file_writes_nothing` (the first build's check, replaced by
  the round trip below): "Save changed the file on disk: \"xPort: 64839\""
  (the 56-byte file became 12 bytes);
- `reloading_a_nul_file_loads_whole`: "reload: the buffer stops at the
  NUL: \"Port: 64839\"";
- `restoring_a_nul_file_loads_whole`: "restore: the buffer stops at the
  NUL: \"Port: 64839\"".

On a49e46b plus the new checks (the refusal build, as reviewed), through
`scripts/gates.sh` with `FERRISPAD_GATES_CMD`:
`T0205.saved/red-run-roundtrip.log`, run again with the `¤` rule in
`T0205.saved/red-run-roundtrip-a4.log`. The four round-trip checks fail
because of the old refusal:

- `editing_a_nul_file_saves_its_nul_bytes`: "Save did not write the edit
  with the NUL byte in place" (the file on disk unchanged, no `x`);
- `a_nul_file_with_a_real_replacement_character_round_trips`: "the NUL is
  not shown as U+00A4 next to a real U+FFFD" (`a�b�c`);
- `a_nul_file_with_both_placeholders_is_never_saved`: "Save wrote nothing
  but did not say that both characters are in the file";
- `save_as_writes_the_nul_bytes_back`: "Save As did not write the file
  with its NUL byte" (no file at the new path).

### What was simplified

The class of the defect is "text read from a file reaches FLTK as a C
string, and the buffer's text goes back to the file". Every load path read
the file itself and wrote the buffer itself, and every save took the
buffer's text itself, so a fix in one path would have left the others.
Now:

- **One mapping, both ways.** `text_ops::show_nul_bytes` shows each NUL as
  a placeholder that occurs nowhere else in the text and returns which one
  (`NulBytes::Shown(c)`, or `Unsafe(c)` when the text holds U+FFFD and
  U+00A4 already). `NulBytes::restore` is its inverse: every placeholder
  back to 0x00, or `None` for `Unsafe`. A pure test checks the round trip
  for every case.
- **One load.** `FileText::from_file` (`domain/document.rs`) is the only
  way file text becomes document text, and `Document::load_text(&FileText)`
  the only way it reaches a document: the text, the plain styles, no
  unsaved changes, no checkpoints, diagnostics or tree cache of the old
  text, a full-file range, the cached line count and the placeholder.
  Open with tabs on (`TabManager::add_from_file`) and off, the command
  line's new file, File → New with tabs off, reload, tail and chunk (tabs
  on and off), and session restore all go through it. The eight
  hand-written copies of "set_text → styles → clear the flags" are gone.
- **One way back to the file.** `Document::text_for_disk` is the buffer's
  text with the placeholder written back as NUL bytes. `disk_text` in
  `file.rs` is the first thing `file_save` and `save_as_with` (Save As)
  ask: the text it gives goes to the plugin save hook, the full write and
  the partial (tail/chunk) write alike, and the one refused case returns
  its message before any hook or dialog. The session's copy of unsaved
  edits (`services/session.rs`) uses `text_for_disk` too, so it holds the
  NUL bytes and restores like the file itself
  (`Document::restore_unsaved_text` takes the copy's own placeholder).
- **The streaming load** of large files: see below.
- **One notice.** `nul_notice` adds a `FileAction::Notice` to the load's
  actions, shown as the existing Warning toast. Session restore shows no
  toast at startup.

A side effect of the one load: the tabs-off open used to keep the
replaced document's `partial_info`, so opening a normal file over a tail
(tabs off) left it saving as a tail. `load_text` resets it to a full
file, and the tail and chunk paths set their range after it.

### The streaming load of large files: the same rule, with `¤`

`load_to_buffer_with_progress` reads a large file in chunks, decodes each
one lossily (`String::from_utf8_lossy`) and appends it to the buffer. It
cannot choose the placeholder after reading the whole text, and a `�`
there may be a byte that is not UTF-8, in any later chunk. So the rule of
the other paths could pick U+FFFD and then meet a lossy U+FFFD later.

The decision: the streaming load always shows NUL bytes as `¤` (U+00A4),
the second choice, which a lossy decoding never produces (`text_ops::NulStream`). It records
whether any decoded chunk held a real U+00A4; if one did, the document is
`Unsafe` and its save is refused, as in the other paths. So the placeholder
is known never to collide, and the same save rule holds there. The tail
and chunk modes also decode lossily, but they hold their whole text before
choosing, so the normal rule sees every lossy `�` and picks `¤` then.

### Verification

- The checks above are green through `scripts/gates.sh`
  (`FERRISPAD_GATES_CMD`): `T0205.saved/green-run-review2.log`, 14
  passed, and `cargo test --lib nul_bytes`, 4 passed.
- `scripts/gates.sh` passes on the whole change:
  `T0205.saved/gates-review2.log`.
- Mutants of the round trip, applied one at a time
  (`T0205.saved/mutate2.py`, `run-mutants2.py`, results in
  `mutants-review2.out`): all 21 are killed, each for its own reason.
  They cover a0's earlier ones that still apply (M4 to M7 on the
  streaming load, M9 to M11 and M13 on `load_text`, M14 on File → New),
  and new ones: `text_for_disk` writing placeholders (R1), Save and Save
  As skipping the disk text (R2, R3), U+00A4 never chosen (R4), the stream
  ignoring a real U+00A4 (R5), the session copy without NUL bytes (R6),
  the restore keeping the file's placeholder instead of the copy's (R7:
  it survived first, and the session check gained the "file changed
  meanwhile" case that kills it), `Unsafe` saved anyway (R8), the old
  notice (R9), and the three that survived a0's review of 5b39d11 (N7,
  N8, N11, below).
- **Windows**, the refusal build (the orchestrator, 2026-12-15): the CI
  Windows x64 build of 4a59af1, the refusal build, in the winvm guest
  (Windows 11, build 26200), on the reporter's own PowerShell file (UTF-8
  with a BOM, the NUL after `64839`). FerrisPad opened it whole with `�`
  after `64839`; Save and Save As were both refused, and the file's bytes
  stayed identical (`EF BB BF … 39 00 20 …`). Windows Notepad, for
  comparison, opened it, saved without a word and turned the NUL into a
  space (`39 00 20` became `39 20 20`): this is what made the user ask
  for the round trip. The `�` is smaller there than on Linux but reads as
  a diamond with a question mark. The toast was not seen on Windows: the
  scenario left Notepad's window on top. Shots:
  `~/.cache/ferrispad-winvm-T0205-out/`.
- **Windows**, the round trip (the orchestrator, 2026-12-15): the CI
  Windows x64 build of 5b39d11 in the winvm guest, on the reporter's
  PowerShell files (UTF-8 with a BOM). Shots and bytes:
  `~/.cache/ferrispad-winvm-T0205-rt-out/` (`scenario.log`).
  - The reporter's file opens as `Port: 64839� [after NUL]`. After an
    edit and Ctrl+S the `00` is on disk in place; Save As writes a copy
    that holds the `00` too.
  - With a real U+FFFD too, the NUL shows as `64839¤`, the real `�` on
    line 2. After Save the `00` is back and `EF BF BD` is kept.
  - With a real `�` and a real `¤` too, Save is refused with the dialog,
    and the bytes stay unchanged.
  - `�` and `¤` are legible in the Windows font, smaller than on Linux.
    The toast was not seen: the first shot comes a few seconds after the
    window appears, and a 4-second toast can be gone by then.
  - Not this ticket: the typed `x` landed before the file's UTF-8 BOM
    (`78 EF BB BF 50 …`). FerrisPad keeps the BOM as an invisible U+FEFF
    at the start of the text, and Ctrl+Home puts the caret before it; a
    save then moves the BOM after the `x`. `master` does the same, with or
    without NUL bytes. A separate, pre-existing issue, raised with the
    user by the orchestrator.
- **Screenshots** of the round trip (new-pr's `compare.sh`, `origin/master`
  against the branch, light and dark, editor font 16 and 18), read edge by
  edge: `nul-bytes.sh` (`�`), `nul-bytes-alt.sh` (`¤` next to a real `�`)
  and `nul-bytes-unsafe.sh` (both present: the toast and the refusal
  dialog). No clipping or overlap at either size. The user approved the
  look on 2026-12-15: first `nul-bytes`, then, with `¤` in place of `␀`,
  `nul-bytes-alt` and `nul-bytes-unsafe`.

### Review of #422 (ferrispad-a0), on the refusal build

- **A bug, red first.** With tabs off, File → New after a file with NUL
  bytes reused the document and kept its mark: the new Untitled could not
  be saved. `tabs_off_new_after_a_nul_file_can_be_saved` failed on 4a59af1
  plus the new check (`T0205.saved/red-run-review.log`). `new_document`
  now calls `load_text(&FileText::default())`.
- **Test gaps**, closed then and kept: Save As takes its path picker as a
  parameter (`save_as_with`; the app passes `native_save_dialog`); the
  streaming load and `open_large_file_buffer` are checked; so is
  `load_text`. Results of that round: `T0205.saved/mutants-review.out`.

### Review of #422 (ferrispad-a0), on the round trip (5b39d11)

a0 found the code correct (every write goes through `text_for_disk`, no
collision, files without NUL bytes unchanged, `Unsafe` refused on every
path), and three of a0's 12 mutants surviving the whole suite. Each has a
check now, red first: with its mutant applied, the new check fails
(`T0205.saved/red-run-review2.out`, logs `mutant2-N7.log`,
`mutant2-N8.log`, `mutant2-N11.log`).

- **N7**, the streaming load always `Shown(¤)`, even without a NUL: every
  real `¤` of every large file would be saved as 0x00. Now
  `a_large_nul_file_streams_whole_and_saves_its_nul_bytes` also streams a
  file with a real `¤` and `�` and no NUL: "a large file without NUL bytes
  streamed as one with NUL bytes".
- **N8**, `restore_unsaved_text` without the `Unsafe` guard: an `Unsafe`
  file with unsaved edits would be saveable after a restart, with `�`
  where its NUL bytes were. New check
  `restoring_unsaved_edits_of_an_unsafe_nul_file_stays_refused`: "restore:
  the file lost its mark, so it could be saved".
- **N11**, the `Unsafe` notice replaced by "they are kept when you save":
  `a_nul_file_with_both_placeholders_is_never_saved` now checks the open's
  one notice: "the open's notice does not say the file will not be saved".
- The known limit (*Notes*) now names every way text reaches the buffer,
  not only typing and pasting.
- Three nits are recorded under *Not changed*, not fixed: each fix is
  either a new session field or a cosmetic change outside this ticket.

### Not changed

- The read-only viewer of files over the editable limit draws its lines
  with its own buffer, and a NUL still ends a line there. It saves
  nothing; its "Open" button hands the range to the chunk path, which is
  fixed.
- The MCP diff and split-view panes read the file from disk into their
  own buffers, so they still show its text cut at a NUL. For a file with
  NUL bytes, MCP `show_changes` always finds the buffer different from
  the disk (the placeholder against NUL): it shows a diff and reloads,
  which is harmless (review of #422).
- Plugins: the open hooks receive the text as shown, placeholders
  included; the save hook (`OnDocumentSave`) and the lint hook after a
  save receive the text as it goes to the file, NUL bytes included.
- Bytes that are not UTF-8, where a large file is read lossily, are saved
  as `�`, as before this ticket.
- Memory: with tabs off, a large file's streaming load goes through
  `load_text`, which sets the styles with `"A".repeat(len)`: one more
  transient allocation the size of the file, for files over the streaming
  threshold. The tabs-on path still skips it (`skip_style_init`). Accepted
  in the review of #422.
- Session restore across a restart (review of 5b39d11, recorded, not
  fixed): the restore shows no NUL toast, and the copy of unsaved edits
  chooses its placeholder again. A document shown with `¤` whose real `�`
  were all deleted before the restart comes back shown with `�`. The
  placeholder can change without a word, but the writes stay correct.
- A rare loss, recorded, not fixed (review of 5b39d11): an `Unsafe`
  document with unsaved edits, whose file is changed on disk to a text
  without NUL bytes before the next start. The restore then loads the file
  as an ordinary one, the guard has no mark to keep, and Save writes the
  copy's placeholders as characters: the NUL bytes are lost without a
  word. It needs an `Unsafe` file and an outside change between two
  sessions. The fix would store the mark in the session entry, a new
  field in the session file: a ticket of its own if wanted.
- The Markdown/HTML preview (review of 5b39d11, cosmetic): "preview in
  browser" renders the buffer's text, placeholders included, while the
  refresh after a save renders the file on disk. For a file shown with
  `¤`, the preview shows `¤` before a save and `�` after it.

## User verification

- 2026-12-15: the user read the PR #422 page at head 0d657f0 and approved it
  ("ok 422"). The ticket moves to `3-done/`.

## Notes

- Origin: GitHub issue #420 (johtoGit, 2026-12-15). The reporter's file is
  UTF-8 with one NUL after `Port: 64839`; Notepad shows it whole.
- The issue is public and was triaged as an ordinary robustness bug (data
  loss on the user's own file), not a private security fix.
- **The user's decisions, 2026-12-15, in order.**
  1. First, Save and Save As were refused for any file with NUL bytes
     (edits allowed), instead of a read-only tab (below). PR #422 was
     built and reviewed that way (up to a49e46b).
  2. Then the look: `�` rather than `␀` as the first choice, because at
     normal size the font's `␀` glyph read as a smudge (the line looked
     like `64839% [after NUL]`, and "shown as ␀" in the toast like "shown
     as ’"). `␀` stays the second choice, for files that hold a real `�`.
  3. Then the behaviour: FerrisPad must do at least what Windows Notepad
     does (open, edit, save) and keep the file intact. Notepad turns each
     NUL into a space on save; FerrisPad writes each NUL back. The refusal
     stays only for a file that holds both placeholders.
  4. Last, on the round-trip screenshots: `¤` (U+00A4 CURRENCY SIGN)
     instead of `␀` as the second choice, because `␀` still reads as a
     smudge, and the streaming load always uses the second choice, so
     every large file with NUL bytes would show it. `¤` is in Latin-1, so
     every font has it; it is clear at sizes 16 and 18, and rare in text
     files.
- **Known limit, by design:** a placeholder character put into such a
  document's buffer after it is loaded, by any means (typing, a paste,
  Find & Replace, an accepted MCP edit, a plugin's edit), is also written
  as a NUL byte on save (a `�` in a file shown with `�`, or a `¤` in one
  shown with `¤`). The toast names the placeholder, so the user knows
  which one.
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
  skipping one, is patch-on-patch. With the round trip, a read-only tab is
  not needed for this defect. Not opened: the user decides if and when.
- Reply to the reporter on #420 only after the user's OK, in short plain
  prose. The orchestrator writes it.
