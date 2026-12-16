---
id: T0210
title: A file whose bytes are not all UTF-8 is never saved over them without the user knowing
status: todo            # todo | review | done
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

- Before the fix, a test such as
  `a_streamed_file_with_bytes_that_are_not_utf8_is_not_saved_silently`
  FAILS: the save writes `EF BF BD` where the file had `E9`, and nothing
  asked.
- Before the fix, a test such as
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

- [ ] No path writes `EF BF BD` over a byte that was not UTF-8 unless the
      user decided it, knowing.
- [ ] The notice at the open and the choice at the save are shown with
      montages, light and dark, and the user approved them.
- [ ] The viewer's Open never cuts a character or a line; an unedited
      save is byte-identical.
- [ ] Red tests added for the edge cases, failing on master for the bug's
      reason; green after the fix.
- [ ] `scripts/gates.sh` green, zero warnings.

## Affected files

- `src/app/services/text_ops.rs` — `DiskStream` / `DiskFormat`: report a
  lossy decode.
- `src/ui/dialogs/large_file.rs` — the streamed load hands the flag on.
- `src/ui/dialogs/readonly_viewer.rs` — the Open button's range and
  decode.
- `src/app/controllers/file.rs` — the notice at the open, the decision at
  the save.

## Notes

- Origin: ferrispad-a0's review of T0208 (point 5) and ferrispad-79's
  out-of-scope finding on the viewer's 1 MiB pages; the user asked for
  this ticket on 2026-12-16.
- NUL bytes (T0205) are a different case: they are shown as `�` or `¤`
  and written back as `00`, so nothing is lost. Replacing them with
  spaces, as Windows Notepad does on save, changes the file. The user
  asked whether to offer it; the answer is pending the #420 reporter's
  use case (see the orchestrator's note to the user, 2026-12-16).
