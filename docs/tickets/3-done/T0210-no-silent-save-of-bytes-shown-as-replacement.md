---
id: T0210
title: A file whose bytes are not all UTF-8 is never saved over them without the user knowing
status: done            # todo | review | done
created: 2026-12-16
severity: moderate      # severe | moderate | minor   (for audit-derived tickets)
area: robustness        # security | robustness | ui | process
release: 1.0.0          # the planned release, X.Y.Z (e.g. 0.9.11); new-pr's page folder
depends-on: [T0208]     # other ticket IDs that must land first
issue: 431               # GitHub issue number, filled when work starts
---

## Goal

FerrisPad edits UTF-8 text. A byte that is not UTF-8 (a Latin-1 `é`,
`E9`; a stray byte in a log) can't be shown as it is, so it is shown as
the replacement character `�` (U+FFFD). On a save, that `�` is written as
UTF-8, `EF BF BD`. The original byte is lost, even when the user never
touched that line.

The paths do not agree today:
- A file opened whole (small enough) is **refused** if it is not UTF-8
  (`fs::read_to_string`): nothing can be lost.
- Open Tail and Open Lines **refuse** a range whose own bytes are not
  UTF-8 (T0208), for the same reason.
- The **streamed load** (a file between the large-file warning and the
  editable limit, `src/ui/dialogs/large_file.rs`, `DiskStream`,
  T0207) opens it and decodes each invalid sequence as `�`. Any save
  then rewrites every such byte in the whole file as `EF BF BD`,
  **silently**: no notice at the open, no question at the save.
- **View Read-Only → Open** (`src/ui/dialogs/readonly_viewer.rs`, the Open
  button) takes the current 1 MiB page from the memory map and decodes it
  with `String::from_utf8_lossy`. The page starts and ends at multiples of
  1 MiB, so it can start or end **inside a character** (which becomes
  `�`, and even an unedited save writes `EF BF BD` over it) or inside a
  line.

T0205–T0208 set one rule: a save never changes bytes the user did not
edit, or the user knows before it happens. These two paths break it.

(In a streamed load, a NUL byte is shown as `¤`, never as `�` (T0205), so
here `�` always stands for bytes that were not UTF-8, or for a real
U+FFFD in the file.)

## In scope

- The decode reports **that** it replaced bytes (a flag carried with the
  document's disk format, like the BOM and NUL in `DiskFormat`), so the
  editor knows without searching the text for `�`: a real U+FFFD in a
  valid file must not trigger anything.
- At the open: a notice, like the NUL one (`nul_notice`), that the file
  holds bytes that are not UTF-8, shown as `�`, and what a save will do
  to them.
- At the save: the user decides before those bytes are rewritten (confirm
  or cancel; Save As included), or the save is refused, as for the whole
  open. The choice, and its wording, get the user's OK with montages.
- The read-only viewer's Open gives a range of **whole lines**, so no
  character and no line is cut, and its text follows the same rule as
  Open Lines (T0208).
- The read-only viewer's position label ("Lines a-b") ends at the line
  holding the page's last byte, the last line its Open gives: before, a
  page ending with `\n` counted one line more (the orchestrator,
  2026-12-16).
- The viewer's Open refuses whole lines longer than the editor takes
  (`max_editable_mb`) before reading them, and says to use Open Lines
  with a smaller range (fail closed; before, it took the 1 MiB page).
- Session restore of a file in the large-file band (between the warning
  and the editable limit) whose bytes are not all UTF-8: today
  `read_to_string` fails, and the tab and its unsaved edits are lost
  without a word. It is read as its streamed open reads it, with the
  mark, so a save still asks. (Parts in a session are T0211's.)
- **Simplify before patching.** Look first at whether one rule covers
  every path: for example, the viewer's Open could become Open Lines for
  the page's lines (`read_chunk`), which would leave the streamed load as
  the only lossy decode.

## Edge cases the tests must cover

- A streamed file with one `E9` byte: the notice at the open; at the
  save, no `EF BF BD` is written without the user's decision; with the
  decision taken, the saved bytes are exactly what the decision says.
- A streamed file that is all valid UTF-8 and holds a real `EF BF BD`
  (U+FFFD): no notice, and a save as today.
- A streamed file with invalid bytes **and** NUL bytes: both notices, and
  the NULs are still written back as `00` (T0205).
- A streamed file with a BOM and invalid bytes: the BOM stays (T0206).
- An invalid sequence cut across a 1 MiB block (T0207): one replacement,
  and it counts.
- The viewer: a page whose 1 MiB edge falls inside a 2-, 3- and 4-byte
  character, and inside a line; Open gives whole lines and an unedited
  save is byte-identical.
- The viewer: a page holding a byte that is not UTF-8.
- The session: a streamed document with replacements, restored after a
  restart, still carries the flag (the session copy keeps its format,
  T0206).
- Auto-save and the session copy never write `EF BF BD` over the
  original file (they write the session copy, not the file: check it).

## Out of scope

- Detecting and keeping other encodings (Latin-1, Windows-1252, UTF-16)
  for a round trip, as Notepad does with "ANSI": a larger feature, its
  own ticket if wanted.
- Keeping the exact bytes that are not UTF-8 (shown as private-use
  stand-ins and written back as the original bytes): saves would carry
  bytes, not a `String`, through the plugin hooks. Not chosen
  (orchestrator, 2026-12-16); a possible follow-up.
- Partial saves over a file that changed on disk: T0209.
- Replacing NUL bytes with spaces: not planned (see Notes).

## How to test

### Regression tests (red first)

```bash
FERRISPAD_GATES_CMD='nix develop --command cargo test --lib -- text_ops large_file readonly_viewer' scripts/gates.sh
FERRISPAD_GATES_CMD='nix develop --command cargo test --test fltk_main_thread -- not_utf8' scripts/gates.sh
scripts/gates.sh                     # all of it
```

- Before the fix,
  `not_utf8_a_streamed_file_is_not_saved_silently`
  FAILS: the save writes `EF BF BD` where the file had `E9`, and nothing
  asked.
- Before the fix,
  `the_viewers_open_never_cuts_a_character` FAILS: a page whose edge
  falls inside `€` opens with `�`, and an unedited save changes the file.

### Manual repro (a person at the keyboard, never an agent)

```bash
export XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d) XDG_CACHE_HOME=$(mktemp -d)
mkdir -p $XDG_CONFIG_HOME/ferrispad
echo '{"session_restore":"Off","large_file_warning_mb":1,"max_editable_size_mb":2}' > $XDG_CONFIG_HOME/ferrispad/settings.json
D=$(mktemp -d); printf 'caf\xe9\n' > $D/l1.txt; yes 'plain line' | head -c 1100000 >> $D/l1.txt
cp $D/l1.txt $D/orig.txt
nix develop -c cargo run -- $D/l1.txt       # Large File Warning → Open
```

1. Line 1 shows `caf�`. Type `x` at the end of the last line, Ctrl+S,
   close.
2. `head -c 4 $D/l1.txt | od -c`.
3. Expect: before the save, FerrisPad said what would happen to `�` and
   let you decide. Before the fix: no question, and line 1 is now
   `c a f 357 277 275`.

## Acceptance criteria

- [x] No path writes `EF BF BD` over a byte that was not UTF-8 unless the
      user decided it, knowing.
- [x] The notice at the open and the choice at the save are shown with
      montages, light and dark, and the user approved them.
- [x] The viewer's Open never cuts a character or a line; an unedited
      save is byte-identical.
- [x] Red tests added for the edge cases, failing on master for the bug's
      reason; green after the fix.
- [x] `scripts/gates.sh` green, zero warnings.

## Affected files

- `src/app/services/text_ops.rs` — `DiskStream` / `DiskFormat`: report a
  lossy decode.
- `src/ui/dialogs/large_file.rs` — the streamed load hands the flag on.
- `src/ui/dialogs/readonly_viewer.rs` — the Open button's range and
  decode.
- `src/app/controllers/file.rs` — the notice at the open, the decision at
  the save.

## What was done

### Red run

The run is saved in `~/Code/personal/ferrispad-wt/T0210.saved/red-run.log`
(`6930223` plus the tests, through `scripts/gates.sh`). Ten checks fail
because of the bug they check:

- `not_utf8_a_streamed_file_is_not_saved_silently`: nothing asked, and the
  save the test cancels wrote `"xcaf\xef\xbf\xbd\nplain line\n"` where the
  file was `"caf\xe9\nplain line\n"`.
- `not_utf8_a_streamed_file_with_nul_bytes_keeps_them`: the same, with a
  NUL: `"xcaf\xef\xbf\xbd\x00z\n"`.
- `not_utf8_a_streamed_file_with_a_bom_keeps_it` and
  `not_utf8_a_sequence_cut_by_a_block_counts`: the same, with a BOM, and
  with an invalid sequence cut by a 1 MiB block.
- `not_utf8_save_as_asks_first`: (questions, dialogs, a file written) was
  `(0, 1, true)`, expected `(1, 0, false)`: Save As opened its dialog and
  wrote without asking.
- `a_streamed_file_not_utf8_comes_back_with_its_mark` (session): the
  restored tab was `(None, false)`, untitled and unmarked: the file's tab
  was lost, as `read_to_string` refused it.
- `a_stream_says_when_it_replaced_bytes` (lib): the stream had no mark.
- `the_viewers_open_never_cuts_a_character`,
  `the_viewers_open_never_cuts_a_line`,
  `the_viewers_open_refuses_a_byte_that_is_not_utf8` (lib): the page
  opened as it was cut, with `�` for the cut character and for the byte.

The guard `not_utf8_a_real_replacement_character_is_not_asked_about`
passes before and after: a real U+FFFD in a file that is all UTF-8 asks
nothing.

### Simplified, not patched

One rule: **only the streamed load decodes lossily, and it marks it.**

- **The viewer's Open is Open Lines** for the whole lines the page shows
  (`read_part`, `PartKind::Lines`). No character and no line is cut, and
  lines that are not UTF-8 are refused as Open Lines refuses them. The
  viewer's own lossy decode is gone. `ViewerOpenRequest` is now `{ first,
  last, len }`, and `viewer_part` (`controllers/file.rs`) reads it.
- **The mark:** `DiskFormat.not_utf8`, set by `DiskStream` when it emits
  U+FFFD for bytes. A real U+FFFD never sets it. It travels with the
  document's format, as the BOM and NUL do (T0205, T0206).
- **At the open:** one notice, `format_notice` (it replaces `nul_notice`),
  says what was found and what a save does. The toast is one line, so the
  file name is shortened in its middle to 40 characters.
- **At the save:** Save and Save As ask (`not_utf8_question`) only when
  the mark is set **and** the text still holds a U+FFFD (orchestrator,
  2026-12-16). They ask before the plugin hooks and before Save As's file
  dialog. The mark is cleared only after a successful write
  (`Document::written_as_utf8`).
- **The question's Enter is Cancel** (the user's review, 2026-12-17):
  "Save Anyway" loses the original bytes, so it takes a click, or Tab
  then Space. Escape and the close button cancel too. The buttons follow
  the Large File Warning's layout (`b0` "Save Anyway", `b1` "Cancel").
- **The viewer's refusals** say why (the user's review): lines longer
  than the editor takes (`max_editable_bytes`, new in `file_size.rs`) are
  refused before they are read, and lines that are not UTF-8 get a
  message of their own ("… hold bytes that are not UTF-8, so they were not
  opened for editing."). Both say "Line N" for one line and "Lines A-B"
  for several, and agree in number ("Line 1 … holds … so it was not
  opened"). Open Lines keeps T0208's message.
- **The viewer's label** ends at the line holding the page's last byte,
  the last line its Open gives (`page_lines`): a page ending with `\n`
  counted one line more.
- **Session restore** reads a file in the large-file band with
  `FileText::from_bytes_lossy`: the bytes that are not UTF-8 become
  U+FFFD, with the mark, as its streamed open does. Other files are read
  as before. The session's copy of the edits takes the file's mark before
  the restore compares them, and the mark travels with the copy, as its
  byte order mark does (`Document::restore_unsaved_text`).

Auto-save and the session copy write the session copy, never the file
(checked by the session check, which compares the file's bytes).

### The wording (the user's OK on the montages, relayed by the orchestrator, 2026-12-17)

- Notice: "`<name>` contains bytes that are not UTF-8, shown as �: Save
  asks before writing them as �". With NUL bytes: "… and NUL bytes, shown
  as ¤: Save keeps the NUL bytes and asks before writing �".
- Save: "'`<name>`' contained bytes that are not UTF-8, shown as �.
  Saving writes each of them as the character �, on every line, edited or
  not: the original bytes are lost. Save anyway?" [Cancel] [Save Anyway],
  Cancel the default.
- Save As: "… The new file gets the character � in their place;
  '`<name>`' keeps its bytes. Save anyway?"
- After the first shots: "(EF BF BD)" was dropped (it wrapped mid-token
  in the popup), and the notices were shortened (the combined one was cut
  at the window's edge with a long name).

### Known limits

- Reload of a large file that is not UTF-8 is not covered here.
- A toast is one line: a very narrow window can still cut it.
- The Large File Warning cuts a long file name (an earlier defect, the
  themed popup wraps only at spaces): T0212.
- Follow-up (ferrispad-a0's review): `page_lines` counts the lines before
  a page from the file's start, byte by byte, at every page, as the label
  did before this ticket. `memchr`, or a line count kept per page, would
  make paging through a file of gigabytes faster. Left as it is here.

### Tests added

- FLTK (`tests/fltk_main_thread.rs`): the six above, plus
  `not_utf8_a_failed_save_keeps_the_mark` and
  `not_utf8_nothing_left_to_replace_is_not_asked_about`; T0207's
  `invalid_bytes_at_a_block_boundary_load_as_today` now answers the
  question.
- Lib: `a_stream_says_when_it_replaced_bytes` (8 samples, every split
  and byte by byte), the four viewer tests above plus
  `the_viewers_open_refuses_lines_longer_than_the_editor_takes` and
  `the_viewers_label_ends_at_the_pages_last_line`,
  `the_viewers_lines_past_the_end_end_at_the_last_line` (the review),
  `a_notice_shortens_a_long_file_name`, and
  `enter_on_the_not_utf8_question_does_not_save`.

The review changes had their own red run
(`T0210.saved/review-red-run.log`, at `7a27470`):
`enter_on_the_not_utf8_question_does_not_save` (Enter's button was
`"Save Anyway"`), and the two viewer refusals (`"Lines 1-1 of
'long.txt'"`; `"Failed to read file chunk: the lines asked for are not
valid UTF-8"`). Green: `T0210.saved/review-green-run.log`.

Enter is checked at the layout (`choice_layout`'s default and the answer
it maps to): FLTK offers no way to fake a key event in-process. The
scenarios `not-utf8-open.sh` and `not-utf8-save-as.sh` answer the
question with a real Enter on the private Xvfb, and the shot after shows
the tab still modified and no file dialog.

### Review (ferrispad-a0, at `75cb30e`)

Changes requested, one point required; all made in `c98184d`
(gates green at that commit, `T0210.saved/gates-c98184d.log`).

- **Required: a regression in when the save asks must fail the checks,
  not hang them.** a0's mutant N6 (ask whenever the text holds a U+FFFD)
  hung `fltk_main_thread` for 1500 s at
  `a_nul_file_with_a_real_replacement_character_round_trips`: the real
  `file_save` opened the themed popup on the private display and waited
  for a click. Every check that saves now goes through
  `main_thread_checks::save_unasked` (`save_with` with `never_asked` and
  `never_picked`, which panic): the ten calls in `file.rs` and the two in
  `session.rs` that a0 listed. No check calls the real `file_save` any
  more. N6 again (`T0210.saved/m2-N6.log`): it fails in 24 s, "a save
  asked when it had no reason to: 'test_file.txt' contained bytes that
  are not UTF-8 …", at that check.
- **N11 and N12 covered each other.** `restore_unsaved_text` took
  `self || text` for the mark; it now takes the copy's mark, as it takes
  the copy's byte order mark, and the restore sets the copy's mark from
  the file (`session.rs`). The restore check gains an edit undone before
  the quit: the copy's text is the file's, so it comes back marked and
  without unsaved changes. N11 (the copy does not take the file's mark)
  and N12a (`restore_unsaved_text` drops the mark) are now caught each on
  its own. N12b (`restore_unsaved_text` keeps the document's own mark)
  survives, and is equivalent: at both callers the document's mark and
  the copy's are the same (both from the file, or both unset for a copy
  without its file).
- **N20: the Save As wording.** Both questions are now checked word for
  word (`check_not_utf8_save`, `not_utf8_save_as_asks_first`); N20 (Save
  As with Save's wording) is caught.
- **The viewer's Go to Line past the end.** Lines 100-999999 of a
  shorter file gave a part ending at line 999999, so the tab and the Save
  As name said "(lines 100-999999)". `select_lines` (the pure part of
  `load_line_range`) now stops the range at the line holding its last
  byte. Red first, `the_viewers_lines_past_the_end_end_at_the_last_line`
  (`T0210.saved/review2-red-run.log`: `left: Some(999999)`,
  `right: Some(5)`); mutant V1 (the clamp removed) is caught.
- **The comment on clearing the mark after a save** now fits a part
  too.
- **`page_lines`' forward scan:** left as it is, under Known limits.
- **The label test's red run.** `the_viewers_label_ends_at_the_pages_last_line`
  was called red first without a saved run. It is now in
  `T0210.saved/review2-red-run.log`, with master's formula put back for
  that run only (`let inner = end;`): `left: (1, 65537, (0, 1048576))`,
  `right: (1, 65536, (0, 1048576))`.

Mutants of this round: `T0210.saved/mutants-c98184d.out` (script in the
session's scratchpad, `mutants2.sh`): N6, N11, N12a, N20 and V1 caught,
N12b equivalent.

### Verification

- `scripts/gates.sh`: green at `c98184d`
  (`T0210.saved/gates-c98184d.log`): fmt, clippy `-D warnings`, 1200
  tests passed, 0 failed, 4 ignored (as on master); lib 941,
  `fltk_main_thread` 101. Before the review, at `5ea7a0e`
  (`T0210.saved/gates-final.log`): lib 940, `fltk_main_thread` 101.
- Montages (light and dark, `origin/master` vs the branch, read edge by
  edge, nothing clipped): `not-utf8-open` and `viewer-open-*` at
  `0978061`/`5ea7a0e`, `not-utf8-nul-long-name` at `7a27470`,
  `not-utf8-save-as` (branch only) at `0978061`, `viewer-goto-past-end`
  (the review) at the commit that adds it; the scenarios are in
  `docs/pr/scenarios/`.

## User verification

- 2026-12-17: ferrispad-a0 approved PR #438 at head d41cd66; the user verified it and approved it ("ok 438"). The ticket moves to `3-done/`.

## Notes

- Origin: ferrispad-a0's review of T0208 (point 5) and ferrispad-79's
  out-of-scope finding on the viewer's 1 MiB pages; the user asked for
  this ticket on 2026-12-16.
- NUL bytes (T0205) are a different case: they are shown as `�` or `¤`
  and written back as `00`, so nothing is lost. Replacing them with
  spaces, as Windows Notepad does on save, changes the file. The user
  asked whether to offer it; the answer is pending the #420 reporter's
  use case (see the orchestrator's note to the user, 2026-12-16).
