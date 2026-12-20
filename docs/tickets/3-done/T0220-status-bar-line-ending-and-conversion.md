---
id: T0220
title: Show the line ending in the status bar, and convert a file's line endings
status: done
created: 2026-12-19
severity: ~
area: ui
release: 1.0.0
depends-on: [T0219]
issue: 451
---

## Goal

GitHub issue #446: the status bar should show the file's line ending, as
Windows Notepad does ("Windows (CRLF)", "Unix (LF)"), and the user should be
able to change it, as in Notepad++. FerrisPad already keeps a file's CRLF
in the buffer and writes it back unchanged (T0206, T0208), but never says
which one a file uses.

## In scope

- A pure function that names a text's line ending: CRLF, LF, CR, or mixed
  (with the majority), and none for a single line. It reads the buffer
  once per change, not on every loop iteration (0 % CPU when idle: cache
  it like the status bar's other fields).
- The status bar shows it on the right ("Windows (CRLF)", "Unix (LF)",
  "Macintosh (CR)", "Mixed"), after the zoom level from T0219.
- Format → Line Endings → Windows (CRLF) / Unix (LF) / Macintosh (CR)
  converts the whole document in one undoable edit and marks it modified;
  the current one is checked.
- A new document takes the platform's convention: CRLF on Windows, LF
  elsewhere (record what a new file does today first; if that changes
  behaviour, `ask` before changing it).
- A part of a file (tail/chunk mode) and a read-only file: the label shows,
  the conversion is refused with a message.

## Out of scope

- The encoding (T0221). A setting for the default line ending.
- Converting files on disk without opening them.

## How to test

1. Unit tests of the detector (CRLF, LF, CR, mixed, empty, one line, a
   CRLF split across the 1 MiB chunk edge) and of the conversion (each
   direction, undo restores the bytes):
   `scripts/linux-container.sh -- nix develop -c cargo test line_ending`.
2. A file test: open a CRLF file, convert to LF, save: the bytes on disk
   have no `\r`; convert back: they match the original file byte for byte.
3. Screenshots of the status bar and the menu (new-pr shoot.sh, light and
   dark, wide and narrow), and on the Windows VM.
4. `scripts/gates.sh` green.

## Acceptance criteria

- [x] The status bar names the line ending of every kind of file.
- [x] The conversion is one undo step and round-trips byte for byte.
- [x] Parts and read-only files refuse it with a message.
- [x] Gates green; shots on Linux and Windows.

## Affected files

- `src/app/services/line_endings.rs` (extended; it is also included by
  `build.rs` with `#[path]`, keep that part working)
- `src/ui/status_bar.rs`, `src/ui/menu.rs`, messages, dispatch

## Notes

- Tracking: its own issue, "Part of #446", never closing or commenting #446.
- T0213, T0215 and the private S13 also touch file reading and saving in
  `src/app/services/file_size.rs`: keep this ticket out of that file.

## The decision on new lines (2026-12-20, the user's)

What a new file did before: a new document is empty, and Enter is FLTK's
`kf_enter`, which types a bare LF on every platform, Windows included, and
also in a CRLF file: one Enter in a Notepad file made it CRLF + LF, which
the new status bar would show as "Mixed".

Asked (option B chosen by the user): **Enter types the document's own line
ending**: CRLF in a CRLF file, CR in a CR file, the majority in a mixed one
(as the status bar's "Mixed" counts it), and in a new or one-line document
the platform's (CRLF on Windows, LF elsewhere). So a new file on Windows
saves as CRLF. Pasted text keeps its own line endings (out of scope).

## What was done (2026-12-20)

- `src/app/services/line_endings.rs` (still included by `build.rs` with
  `#[path]`, `std` only; `build.rs` allows its dead code, it uses `to_lf`
  alone): `LineEnding` (CRLF, LF, CR; Notepad's names, the platform's),
  `LineEndingCounts` and `LineEndingScan` (counts read in pieces; a CRLF cut
  between two pieces is one CRLF; branch-free sums the compiler
  vectorizes), `LineEndingStyle` (None, One, Mixed with the majority; ties
  go to CRLF, then LF), and `convert(bytes, to, cursor)`, which also maps the
  cursor's byte offset.
- `Document` keeps the counts in an `Rc<Cell<LineEndingCounts>>`, updated by
  the buffer's modify callback from the edited bytes and one neighbour on
  each side only (`line_endings_after_edit`): typing costs nothing whatever
  the file's size, and nothing is read while idle. A whole-buffer load
  (`set_text`) reads the text in 1 MiB pieces, never one copy; the streamed
  load (`new_from_buffer`) counts its buffer once. `line_ending_style()` is
  a `Cell` read.
- The status bar: `StatusInfo.line_ending`, a segment after the zoom
  ("Ln 3, Col 1    100%    Windows (CRLF)"). The narrow-width rules are
  T0219's: the last segment goes first, so the line ending drops before the
  zoom, and Ln/Col always stays. The minimum window width is unchanged.
- Format → Line Endings → Windows (CRLF) / Unix (LF) / Macintosh (CR):
  radio items, `Message::SetLineEnding`, routed with the Edit messages (no
  document, no action) to `AppState::set_line_ending` →
  `Document::convert_line_endings`. One `replace` of the whole buffer: one
  undo step, the document shows unsaved changes, the cursor stays on its
  character. The checked item follows the active document
  (`LineEndingMenu`, which touches the menu only when the line ending shown
  changes; none checked for a mixed text, the platform's for a text with no
  line ending yet).
- Refused, with a "Line Endings" message: a part of a file (a tail, a line
  range, a viewer page: its save writes back only its own lines) and a file
  whose permissions are read-only. The label still shows for both.
- Enter (Return and the keypad's, with any modifier: review fix 7) types the
  document's line ending (`editor_container::type_line_ending`, FLTK's
  `kf_enter` with that line ending: the selection replaced, the cursor after
  it and in view). FLTK's own Enter bindings for those states are replaced
  by no-ops, as Tab's: FLTK's handler runs before ours and would type an
  LF.
  `AppState::line_ending_status`, run every loop iteration with the status
  bar, sets what Enter types (`AppState::new_line_ending`).
- The read-only viewer (files over the editable limit) names the line
  ending of the page it shows: "Page 1/3 | Lines 1-20000 | Windows (CRLF)";
  a CRLF cut by the page's edge counts as a CRLF. It has no Format menu, so
  nothing to refuse there; "Open" from it gives a part, which refuses.
- Tests: `tests/support/x11.rs` (the real X events of `zoom_wheel.rs`, now
  shared, with `SHIFT_MASK`).
- `src/app/services/file_size.rs` is untouched.

## How to test (as run)

1. Unit tests (detector: CRLF, LF, CR, mixed, empty, one line, a CRLF
   across the 1 MiB chunk edge; every edit at every place; conversion each
   way and the cursor; the status bar's segments; the viewer's page):
   `scripts/linux-container.sh -- nix develop -c cargo test --lib line_ending`
   → 15 passed (`app::services::line_endings::tests::*`,
   `ui::status_bar::tests::line_ending_shows_after_the_zoom_and_is_left_out_first`,
   `ui::dialogs::readonly_viewer::tests::line_ending_of_a_viewer_page`, and
   T0208's `file_size::tests::line_endings::*`).
2. Main-thread FLTK checks: `tests/fltk_main_thread.rs`
   `line_ending_follows_every_edit` (typing, a CR then an LF, deleting the
   CR of a CRLF, a replace, undo, a load with a CRLF across the 1 MiB edge,
   a streamed buffer), `line_ending_conversion_is_one_undo_step` (undo
   restores every byte, the cursor, a part and a read-only file refused),
   and the file test `line_ending_conversion_round_trips_on_disk` (a CRLF
   file, with and without a BOM, converted to LF and saved has no CR on
   disk; back to CRLF and saved it is the original, byte for byte).
3. The UI test `tests/line_endings_ui.rs`: real X key presses (Return,
   KP_Enter, Shift+Return) into the real main window: CRLF, CR, mixed (both
   majorities), LF and an empty document; the status bar's label and the
   menu's checked item; Format → Line Endings converting and one undo.
   ```bash
   FERRISPAD_REQUIRE_UI_TESTS=1 scripts/linux-container.sh -e FERRISPAD_REQUIRE_UI_TESTS \
     -e FLTK_BACKEND=x11 --with xvfb-run -- xvfb-run -a nix develop -c cargo test --test line_endings_ui
   ```
4. Screenshots: `docs/pr/scenarios/line-endings.sh` and
   `line-endings-part.sh` (new-pr `compare.sh`, light and dark), and on the
   Windows VM `docs/pr/scenarios/windows/line-endings.sh`.
5. `scripts/gates.sh` green.

Manual, on any host: open a file saved by Windows Notepad: the status bar
says "Windows (CRLF)"; press Enter, it still does; Format → Line Endings →
Unix (LF): "Unix (LF)", the tab shows unsaved changes, Ctrl+Z brings the
CRLFs back.

## Runs (2026-12-20)

- `scripts/gates.sh`: green, 1277 tests passed (the first run had its
  linkers OOM-killed while T0222's gates ran in the same 8 GB Docker VM;
  a `cargo test --no-run -j 2` first, then the gates, passed).
- `compare.sh line-endings.sh` and `line-endings-part.sh`, light and dark,
  against master 1c022c4: read edge by edge, no clipping. On master the
  same menu keys open Font Size (no Line Endings item), so its "before"
  text is at 10.
- Windows 11 ARM64 (winvm), release.yml run 50556497489 (head f88aad7),
  `docs/pr/scenarios/windows/line-endings.sh`, light and dark: Notepad
  wrote `C:\t\notepad.txt` with `0D-0A`; FerrisPad showed Windows (CRLF)
  in a 640x520 window and maximized, kept it after Enter, converted to
  Unix (LF) (after Ctrl+S the file holds `0A` only), and a new tab showed
  Windows (CRLF). The light run's scenario pressed Ctrl+N, which is New
  only with tabs off (with tabs on a new tab is Ctrl+T): no bug; the
  scenario now clicks the tab bar's "+".

## Review fixes (2026-12-20, review of head 95d12af)

1. **Too large (blocking).** A conversion to CRLF adds a byte per line, so
   an LF file under the limit could grow past FLTK's 32-bit buffer. Now
   `LineEndingCounts::converted_len` computes the result's size from the
   counts in O(1), and `convert_line_endings(to, cursor, max_bytes)`
   refuses with `RefusedTooLarge` ("The text would be too large for the
   editor with these line endings…") before reading or allocating
   anything. `max_bytes` is `AppState::max_editable_bytes()`, the same
   limit as opening a file (the setting, at most FLTK's 1.9 GiB). Tests:
   `line_ending_converted_len_matches_the_conversion` (every direction
   equals the real conversion's length; 1.6 GiB of LF in 600 M lines is
   +600 M as CRLF; saturates), and the refusal at 5 bytes for a 6-byte
   result in `line_ending_conversion_is_one_undo_step`.
2. **No tab open.** `Message::SetLineEnding` is routed without the
   "a tab is open" gate, so `set_line_ending` invalidates the menu and the
   next sync clears the item FLTK checked. Tested in the UI test (every
   tab removed, an item set, then the sync: none checked).
3. **A text with no line break.** Choosing a line ending there is kept
   (`Document::chosen_line_ending`, `LineEndingConversion::Chosen`): Enter
   types it, the status bar and the menu show it; once the text has line
   breaks the counts rule; a load forgets it. Tested in the main-thread
   check and the UI test (one line, Macintosh (CR) chosen, Enter types CR).
4. **The viewer.** Go to Line keeps the line ending in its label
   (`range_label`, tested by `the_viewers_line_range_label_names_the_line_ending`);
   `page_line_ending_label` checks `start < end` before `start - 1`.
5. **Ctrl+N** was not a bug (above); the page says Ctrl+T.
6. **Style bytes of a streamed file.** A file streamed over the highlight
   limit has no style buffer (`skip_style_init`), and the modify callback
   used to give every insert its style bytes: a whole-text conversion of a
   500 MB file would have built a 500 MB style buffer of 'A's (typing added
   a byte each, an older, smaller case). The callback now leaves a style
   buffer that is empty while the text is not as it is. Tested: a streamed
   buffer converted to CRLF keeps a 0-byte style buffer.
7. **Every Enter.** Ctrl, Alt and Meta + Enter typed FLTK's LF. No command
   can be bound to Enter (the menu's shortcut parser has no Enter), so all
   16 modifier states of Enter and the keypad's Enter get the no-op binding
   and our handler types the document's line ending
   (`enter_bindings_cover_every_modifier_state`; the UI test sends
   Ctrl+Return and Alt+Return in a CR file).

## Re-review fixes (2026-12-20, review of head 7eb48f3)

1. **Input methods (blocking).** With an input method or a dead key, Enter
   confirms a candidate: FLTK's `handle_key` commits it through
   `Fl::compose` and returns without calling the Enter binding, but our
   handler, which cfltk runs after FLTK's, saw KeyDown + Enter and typed a
   line ending too. Now the Enter binding sets a thread-local flag and the
   handler types a line ending only when it consumes that flag: an Enter
   FLTK did not give the binding types nothing. Test:
   `enter_types_a_line_ending_only_after_the_binding` (no binding, nothing;
   the binding, once); the real Return, KP_Enter, Shift/Ctrl/Alt+Return of
   `tests/line_endings_ui.rs` still go through the binding. Composition
   itself was not driven: the container's Xvfb has no input method server,
   so the macOS check with a Japanese or a dead-key layout stays for the
   user.
2. **Shrinking conversions** (CRLF to LF or CR) are never refused, even of
   a text already over `max_editable_size_mb`; a growing one is refused
   over that limit, and anything over FLTK's own 1.9 GiB. Tested at a
   limit of 3 bytes for a 6-byte text.
3. **The last choice** is kept after a conversion too, so a text that then
   loses every line break keeps it for its new lines and its label. Tested.

## Verified (2026-12-20)

The user approved the merge on 2026-12-20 ("puoi procedere con la 452").
Not driven by hand before the merge: an input method's or a dead key's
Enter on macOS (Option+E then E, a Japanese input method), which the
container's Xvfb cannot drive (see *Re-review fixes*, item 1).
