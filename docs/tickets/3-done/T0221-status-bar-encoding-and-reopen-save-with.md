---
id: T0221
title: Show the encoding in the status bar, and reopen or save a file with another encoding
status: done
created: 2026-12-19
severity: ~
area: ui
release: 1.0.0
depends-on: [T0220]
issue: 454
---

## Goal

GitHub issue #446: the status bar should show the file's encoding, as
Windows Notepad does, and the user should be able to change it, as in
Notepad++. FerrisPad reads every file as UTF-8 today: a UTF-8 BOM is kept
(T0206), and bytes that are not UTF-8 show as replacement characters and
are not saved silently (T0210). So a Windows-1252 or UTF-16 file cannot be
read or written correctly.

## In scope

- The status bar shows the encoding: "UTF-8", "UTF-8 with BOM", and the
  encodings below; "UTF-8 (invalid bytes)" when T0210's case applies.
- Detection on open, cheap and without guessing much: a BOM (UTF-8,
  UTF-16 LE/BE); otherwise UTF-8 when the bytes are valid; otherwise keep
  today's behaviour and offer Reopen with Encoding. No statistical
  guessing.
- File → Reopen with Encoding → UTF-8, UTF-16 LE, UTF-16 BE, Windows-1252
  (Notepad's "ANSI" on Western systems), ISO-8859-1, and a short list the
  executor proposes. A modified document asks first.
- File → Save with Encoding (or a Format → Encoding submenu, the
  executor proposes, then `ask`): writes the text in the chosen encoding,
  with or without a BOM; a character the target cannot represent refuses
  the save with a message that names the first one, never writes `?`.
- The conversion library is `encoding_rs`, statically linked (single
  binary, no runtime dependency): add it with its license to
  THIRD-PARTY-NOTICES.md. Check its size cost on the release binary.

## Out of scope

- Encoding guessing beyond BOM and UTF-8 validity (chardet-style).
- Converting parts of a file (tail/chunk mode): refused with a message.
- Remembering a file's encoding in the session (note whether it's needed).

## How to test

1. Unit tests: decode and encode round trips for each encoding with a
   sample of each script; BOM detection; a character that the target cannot
   represent is refused; T0210's invalid-UTF-8 case still refuses a silent
   save: `scripts/linux-container.sh -- nix develop -c cargo test encoding`.
2. File tests: a Windows-1252 file reopened as Windows-1252 shows "café"
   and saves back byte for byte; a UTF-16 LE file with a BOM opens as text
   and saves back byte for byte; UTF-8 saved as UTF-8 with BOM gains only
   the three bytes.
3. Screenshots of the status bar and the menus (new-pr, light and dark,
   wide and narrow) and the Windows VM, with a Windows-1252 file made by
   Notepad there if possible.
4. `scripts/gates.sh` green; the release binary's size before and after.

## Acceptance criteria

- [ ] The status bar names the encoding; BOM and UTF-8 detection on open.
- [ ] Reopen and save with each listed encoding round-trip the text, and
      in UTF-8, UTF-16 and the single-byte encodings the bytes too. In
      Shift-JIS and GBK, `encoding_rs` writes a character that has two byte
      sequences as its canonical one: the text round-trips, but a few
      bytes can change (Shift-JIS `87 90` "≒" is written back as `81 E0`,
      GBK `A2 E3` "€" as `80`). A GBK file with GB18030's four-byte
      sequences opens, but every save of it is refused, naming the
      character (the coordinator's decision on the review of #455:
      documented, no extra question).
- [ ] No silent loss: unrepresentable characters refuse the save.
- [ ] Gates green; shots on Linux and Windows; binary size recorded.

## Affected files

- `Cargo.toml`, `Cargo.lock`, `THIRD-PARTY-NOTICES.md`
- `src/app/domain/document.rs`, `src/app/services/text_ops.rs`,
  `src/app/controllers/file.rs`, `src/ui/status_bar.rs`, `src/ui/menu.rs`

## Notes

- Tracking: its own issue, "Part of #446", never closing or commenting #446.
- If this grows past one sitting, split it: show + reopen first, save with
  encoding second (`ask` the coordinator with the split).
- T0213 and T0215 also touch file reading and saving in
  `src/app/services/file_size.rs`: avoid that file, or coordinate.

## The decisions (2026-12-20, the coordinator's, on the executor's proposals)

- **The encodings**, for Reopen and Save alike: UTF-8, UTF-16 LE, UTF-16 BE,
  Windows-1252, ISO-8859-1, and ISO-8859-15 (Latin-9, with the euro),
  Windows-1250 (Central European), Windows-1251 (Cyrillic), Shift-JIS and
  GBK. `encoding_rs` follows the WHATWG Encoding Standard, where the label
  "ISO-8859-1" means Windows-1252 and UTF-16 is decoded but never encoded:
  real ISO-8859-1 and the two UTF-16 encoders are written here, a few lines
  each, with round-trip tests.
- **The menus**: File → Reopen with Encoding and File → Save with Encoding,
  as VS Code has them, not a Format → Encoding submenu. Format edits the
  text (Line Endings is an undoable edit); an encoding is how the file sits
  on disk. The BOM is a choice only for UTF-8 ("UTF-8", "UTF-8 with BOM");
  UTF-16 is always written with one, as Notepad does, so the next open
  tells it from UTF-8. A plain Save writes the document's own encoding.
- **A file of normal size that is not UTF-8** opens as T0210's streamed
  open does (each invalid sequence shown as U+FFFD, "UTF-8 (invalid
  bytes)", the notice points at File → Reopen with Encoding, Save asks
  first). Until now its open was refused, so there was no tab to reopen.
- **The session records the encoding** (it is needed: a dirty Windows-1252
  tab restored as UTF-8 had no U+FFFD left, so its next Save wrote UTF-8
  without asking). An optional `encoding` field per entry; old sessions
  read as before; any value that is not a known name reads as none.
- **One ticket**, not split.

## What was done (2026-12-20)

- `src/app/services/encoding.rs` (new): `TextEncoding` (the ten encodings,
  their labels, their session names, `sniff` for a byte order mark),
  `decode` (a BOM stays U+FEFF at the start, where `DiskFormat::decode`
  takes it off), `encode` (a U+FEFF at the start is written as the BOM; a
  character the encoding cannot hold returns `Unrepresentable` with its
  line and column, never a `?` or an `&#NNNN;`), and `SaveEncoding`, the
  items of File → Save with Encoding.
- `DiskFormat` (`text_ops.rs`) holds the encoding; `label()` is the status
  bar's name ("UTF-8", "UTF-8 with BOM", "Windows-1252", "UTF-8 (invalid
  bytes)"); `to_bytes()` encodes. The T0210 mark `not_utf8` is now
  `invalid_bytes`: bytes not valid in the file's encoding. `DiskStream`
  (the streamed open of the large-file band) tells a UTF-16 file by its
  BOM and decodes it with `encoding_rs`'s streaming decoder, a code unit or
  a surrogate pair cut by a block included.
- `FileText::from_bytes(bytes, otherwise)`: the encoding a BOM names, else
  `otherwise` (UTF-8 for an open, the document's own for Reload, the
  session's for a restore). `FileText::decoded_as`: Reopen with Encoding's
  forced read.
- `FileController` (`file.rs`): the open of a normal file reads bytes and
  never refuses them; Save and Save As write the bytes of the document's
  encoding, and a character it cannot hold refuses the save with the
  message "The character “→” (U+2192) on line 2, column 3 cannot be written
  in Windows-1252." (Save As refuses before its dialog). New
  `reopen_with_encoding` (asks before discarding unsaved changes; refuses a
  part and an untitled tab) and `save_with_encoding` (keeps the encoding it
  had when the save is cancelled or refused; refuses a part). Reload reads
  in the document's encoding. The notices and the Save question name the
  encoding.
- The status bar: the encoding is the segment after the line ending, as in
  Notepad, and the first one left out when the window is narrow.
- The menus: File → Save with Encoding ▸ (after Save As) and File → Reopen
  with Encoding ▸ (after Reload All). `Message::SaveWithEncoding`,
  `Message::ReopenWithEncoding`, routed through `dispatch::handle_file`.
- The session: `DocumentSession.encoding` (only for a file that is not
  UTF-8), read leniently (`encoding_field`).
- `Cargo.toml`: `encoding_rs = "0.8.44"`; it brings `simdutf8`,
  `core_detect`, `multiversion_no_op` and `rustversion`.
  `THIRD-PARTY-NOTICES.md` regenerated with `scripts/gen-notices.sh`
  (encoding_rs: `(Apache-2.0 OR MIT) AND BSD-3-Clause`).
- `src/app/services/file_size.rs` is not touched: parts (tail, line
  ranges, the viewer's pages) stay UTF-8 only, as before.

## How to test (as run)

1. **The red test** (`encoding_a_small_file_not_utf8_opens_marked`), before
   the fix, through the gates' private display:

   ```
   FERRISPAD_GATES_CMD='nix develop -c cargo test --test fltk_main_thread encoding_a_small_file_not_utf8_opens_marked' scripts/gates.sh
   thread 'main' panicked at src/app/controllers/file.rs:3228:13:
   the open was refused: ["Error opening file: stream did not contain valid UTF-8"]
   ```

   Green after it.
2. **Every encoding test** (unit and file tests, on Linux):
   `FERRISPAD_GATES_CMD='nix develop -c cargo test encoding' scripts/gates.sh`
   (on the Mac: `scripts/linux-container.sh -- nix develop -c cargo test encoding`
   for the unit tests; the file tests are UI tests, run by the gates):
   - `encoding_each_sample_decodes_and_encodes_back_byte_for_byte`, a
     sample of each script in each encoding;
   - `encoding_every_byte_of_a_single_byte_encoding_round_trips`,
     `encoding_iso_8859_1_is_not_windows_1252`,
     `encoding_a_bom_is_sniffed_and_kept_as_u_feff`,
     `encoding_invalid_bytes_are_marked_and_never_panic`,
     `encoding_a_character_the_target_cannot_hold_is_refused`,
     `encoding_session_ids_round_trip_and_unknown_ones_are_none`,
     `encoding_save_items_offer_utf8_with_and_without_a_bom`;
   - `a_utf16_stream_matches_the_whole_file` (`text_ops.rs`),
     `encoding_a_malformed_session_encoding_reads_as_none` (`session.rs`),
     `encoding_shows_after_the_line_ending_and_is_left_out_first`
     (`status_bar.rs`);
   - the file tests (`tests/fltk_main_thread.rs`):
     `encoding_a_windows_1252_file_reopened_saves_back_byte_for_byte`
     ("café", then the file byte for byte, an edit in Windows-1252),
     `encoding_a_utf16_file_opens_as_text_and_saves_back` (LE and BE),
     `encoding_a_streamed_utf16_file_opens_as_text`,
     `encoding_utf8_saved_with_a_bom_gains_three_bytes`,
     `encoding_each_save_encoding_round_trips_on_disk`,
     `encoding_a_character_the_target_cannot_hold_refuses_the_save`,
     `encoding_reopen_asks_first_and_refuses_a_part`,
     `encoding_a_restored_windows_1252_tab_saves_in_windows_1252`.
   - T0206's guard `a_utf16_bom_file_is_not_taken_for_utf8` now expects
     the UTF-16 file to open as UTF-16 (it expected a refusal).
3. **By hand** (a throwaway config):
   `XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d) nix develop -c cargo run`
   - `printf 'caf\xe9 \x80\r\n' > /tmp/w1252.txt`, open it: "caf� �", the
     status bar ends in "UTF-8 (invalid bytes)", a toast says "try File >
     Reopen with Encoding".
   - File → Reopen with Encoding → Windows-1252: "café €", the status bar
     says "Windows-1252". Save: the file is the same bytes
     (`od -c /tmp/w1252.txt`).
   - Type "→", Save: a message names "→" (U+2192), line and column, and
     Windows-1252; the file is unchanged.
   - Undo, File → Save with Encoding → UTF-8 with BOM: the file starts
     with `EF BB BF`, the status bar says "UTF-8 with BOM".
   - Quit with an edit unsaved in a Windows-1252 tab (session restore
     on), start again, Save: the file is still Windows-1252.
4. `scripts/gates.sh`.

## Review fixes (2026-12-20, the review of #455 at `be9ddb9`)

1. **Blocking: Shift-JIS wrote three characters as others.**
   `encoding_rs`'s Shift_JIS encoder writes "¥" (U+00A5) as `5C`, "‾"
   (U+203E) as `7E` and "−" (U+2212) as `81 7C`, which read back as "\",
   "~" and "－": a save changed the text without a word. Now
   `whatwg_encode` reads its bytes back and refuses the save at the first
   character that differs from the text, with the usual message, in every
   `encoding_rs` encoding. Red test first,
   `encoding_a_character_written_as_another_is_refused` ("¥100", "a‾",
   "1 − 2" in Shift-JIS, and every character from U+0020 to U+2FFF and
   U+FF00 to U+FFEF in every encoding must read back as itself), before
   the fix:

   ```
   FERRISPAD_GATES_CMD='nix develop -c cargo test --lib encoding_a_' scripts/gates.sh
   panicked at src/app/services/encoding.rs:528:13:
     left: Ok([92, 49, 48, 48])
    right: Err(Unrepresentable { ch: '¥', line: 1, column: 1 })
   ```

   Green after it.
2. **"Byte for byte" was too strong for Shift-JIS and GBK.** The
   acceptance criterion and the page now say what holds: the text
   round-trips; a duplicate mapping is written back as its canonical bytes
   (`87 90` → `81 E0`, `A2 E3` → `80`); a GBK file with four-byte GB18030
   sequences opens, and every save is refused, naming the character.
   Pinned by `encoding_duplicate_mappings_keep_the_text_not_the_bytes`.
3. **More text than the editable limit.** Read in another encoding, a file
   can be larger as text than on disk (ISO-8859-1: two bytes of UTF-8 for
   each byte from `80`; UTF-16: up to three for two; a byte shown as
   U+FFFD: three). `FileText::exceeds(max_bytes)` (never past FLTK's
   limit, `max_editable_bytes`) is now checked before the text reaches the
   buffer: by Reopen with Encoding and Reload (`read_again`: "…, so it was
   not reopened: the tab keeps the text it had."), by the open of a normal
   file, by the session restore (the tab's unsaved edits are kept, as for
   a file now too large), and by the streamed open, which stops at the
   block that crosses the limit (`StreamLoadResult::TooLarge`). The message:
   "'big.txt', read as ISO-8859-1, is more than the 1.0 MB FerrisPad edits
   at once, so it was not opened." Test:
   `encoding_more_text_than_the_editable_limit_is_refused` (a reopen and a
   reload at 1999 bytes refused and at 2000 not, an open over a 1 MB limit,
   a streamed UTF-16 open at 2999 bytes stopped and at 3000 not).
4. MCP and plugins reading the file from disk as UTF-8: no change; it stays
   in *What remains open* on the page.
5. Two doc comments are back on their own tests
   (`a_stream_says_when_it_replaced_bytes`,
   `saved_active_index_counts_only_saved_tabs`).
6. The refusal no longer quotes a format character (category Cf, such as
   U+202E, which would reorder the dialog's text): only its code point.
   Test: `encoding_a_format_character_is_named_by_its_code_point_only`.

## Review fixes, round 2 (2026-12-20, the re-review of #455 at `14fd9c6`, which approves)

- **A. A Reload over the limit was told at every focus.** `read_again`'s
  size refusal returned before it took the file's mtime, so a clean tab
  whose file grew past the editable limit was reloaded again, and its
  modal "…so it was not reloaded" error shown again, at every window
  focus (`state.rs`'s silent auto-reload). A refused Reload now takes the
  file's mtime, as a part's does (T0209): the error shows once per change
  on disk. A refused Reopen with Encoding, which the user asked for, leaves
  it, so a change on disk it did not load is still noticed. Red test
  first, `encoding_a_reload_over_the_limit_is_told_once_per_change`, on
  `14fd9c6`:

  ```
  FERRISPAD_GATES_CMD='nix develop -c cargo test --test fltk_main_thread encoding_a_re' scripts/gates.sh
  thread 'main' panicked at src/app/controllers/file.rs:3848:9:
  the same change was reported again at the next focus
  test encoding_a_reload_over_the_limit_is_told_once_per_change ... FAILED
  ```

  Green after it.
- **B. The session restore's limit check has its own test**:
  `encoding_a_restore_over_the_limit_keeps_the_edits_apart` (600 KB of
  `E9`, recorded as Windows-1252, is 1.2 MB of text: under a 1 MB limit a
  clean tab is left out, an edited one's edits come back in an untitled
  tab with the notice "…: read as Windows-1252, the file is now too large
  to edit whole (more than 1.0 MB)"; under a 10 MB limit the file is
  restored).
- **C. Not changed:** each save in an `encoding_rs` encoding decodes its
  bytes once more to compare them with the text, so while the save runs it
  holds a second copy of the text. Fine at normal sizes; noted for memory
  frugality.

## Runs (2026-12-20)

- **The release binary's size** (Linux x86_64, `nix develop -c cargo build
  --release`, rustc 1.97.1, the repository's release profile):
  `origin/master` at `e13693f` **15 847 664 bytes**, this branch
  **16 123 104 bytes**: **+275 440 bytes (+269 KiB, +1.74 %)**. A
  stripped LTO test program measured `encoding_rs` alone at about
  +230 KB whatever subset it calls: its encoder dispatch links every
  table, so the CJK encodings cost nothing extra.
- `scripts/gates.sh`: green (fmt, clippy `-D warnings`, every test on the
  private Xvfb).
- **Screenshots** (new-pr `compare.sh`, light and dark, editor font 16 and
  18): `docs/pr/scenarios/encoding.sh` (a Windows-1252 file: refused on
  master; on the branch opened with U+FFFD, the toast, Reopen with
  Encoding, Windows-1252, the refused save of "→", Save with Encoding, a
  520 px and a 420 px window) and `encoding-utf16.sh` (a UTF-16 LE file:
  refused on master, text and "UTF-16 LE" on the branch). The shots found
  one layout fault, fixed in `bce55fa`: a shortened path in the status bar
  could end right against "Ln X, Col Y"; it now keeps a segment's gap
  (`a_shortened_path_keeps_its_gap_from_the_position`).
- **Windows** (winvm, Windows 11 x64, CI's build of `ad641c3`, run
  50637568193; `docs/pr/scenarios/windows/encoding.sh`, light and dark):
  Windows PowerShell writes a file in the ANSI code page, which Notepad
  names "ANSI"; FerrisPad opens it as "UTF-8 (invalid bytes)", Reopen with
  Encoding → Windows-1252 shows it right and leaves its bytes as they are;
  Save with Encoding → UTF-16 LE writes `FF-FE-4F-00…` (the € as `AC-20`),
  and Notepad reads that file as "UTF-16 LE", the same text.
- CI on `ad641c3`: every check green.
- The review fixes: `scripts/gates.sh` green (fmt, clippy `-D warnings`,
  the library's 1008 tests and the 129 main-thread checks on the private
  Xvfb). No visible change but the text of two messages (the refusal of a
  format character, the new "more than … FerrisPad edits at once"), so no
  new shots.
- Round 2: `scripts/gates.sh` green (the library's 1008 tests and the 131
  main-thread checks).

## Approved (2026-12-27)

The user approved the PR and its merge on 2026-12-27.
