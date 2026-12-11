---
id: T0165
title: File names containing "@" show as written in dialog labels
status: done            # todo | review | done
created: 2026-12-10
severity: minor
area: ui
release: 0.9.12
depends-on: []
issue: 392
---

## Goal

FLTK reads `@` in a widget label as the start of a symbol code (`@->`,
`@circle`, `@+2menu`…), and `@@` stands for a literal `@`. FerrisPad puts file
names straight into some dialog labels: the "File Too Large" message, the
"Loading File" status line, the "Large File Warning" choice. So a file named,
for example, `@menu notes.txt`, or one with `@` next to a space, may show
garbled, lose part of the name, or draw an arrow instead of text. A file name
is the user's own data, and it should show exactly as written.

Found by ferrispad-3a while reviewing T0164 (#338), 2026-12-10. Planned for
the release after 0.9.11, at the user's request.

## In scope

- A red test first. In `tests/ui_dialogs.rs` (or a unit test next to the
  helper), build the File Too Large dialog with a name that contains `@` in
  the places FLTK treats as a symbol, such as a leading `@` and `@` after a
  space. Show that the drawn label is not the name: for example, the label
  FLTK would draw differs from the input, or a symbol is drawn. Record the
  failure.
- One helper that makes text literal for an FLTK label (`@` → `@@`). Before
  writing a new one, check `master` for an existing helper that already
  makes label text literal, and reuse it if there is one.
- Apply it wherever a file name goes into a label in
  `src/ui/dialogs/large_file.rs` (File Too Large, Loading File, Large File
  Warning). T0164's width fit must measure the escaped text, so the
  shortened name still fits.
- A short sweep of other labels that show a file name or path (for example
  the save/close prompts and the read-only viewer title). Fix them the same
  way, and list each one in the ticket.

## Out of scope

- Menu labels: menus have their own rules (`&`, `/`, `_`) and are handled
  where they are built.
- Text the app draws itself with `draw_text` and no symbols, such as the tab
  bar and the status bar, unless the sweep shows one of them is affected.
- Any change to how names are shortened (T0164).

## How to test

### Regression test

```bash
scripts/gates.sh
```

- Before the fix: the new `@` test FAILS. Record what it shows, for
  example "label draws a symbol / differs from the file name".
- After the fix: it passes, T0164's long-name layout tests still pass, and
  the gates are green.

### Manual check (screenshots, via new-pr)

Use `compare.sh` with a scenario next to `dialogs-too-large.sh` whose
fixture is named, for example, `@menu notes @->.log`. Before: the name is
garbled or shows symbols. After: the name appears exactly as written.

## What was done

- **The helper:** `escape_symbols` (`src/ui/dialogs/mod.rs`, `@` → `@@`)
  already existed and is reused; no new helper.
- **File Too Large** (`build_file_too_large_dialog`): the message is
  escaped when it is set on the frame.
- **Loading File** (`build_loading_dialog`): the status line is escaped
  when it is set.
- **The width fit (T0164's `fit_name`)** measures the line as it is drawn,
  before `@` is doubled. `label_width` measures without symbols, so the
  plain line is exactly the width FLTK draws for the escaped label (`@@`
  is one `@`). A first version measured the escaped line instead: it
  counted every `@` twice, and in the pre-commit gates it shortened
  `Loading "@menu notes …@@b @@home.log"` for no reason; the gates caught
  it.
- **Large File Warning:** already literal. It goes through
  `show_themed_choice`, whose message frame uses `popup_message_label`
  (T0173). Not changed, not escaped twice; its message moved into
  `large_file_warning_message(filename, size)`, a seam so the test builds
  the real message.
- **The sweep** (every place a file name or path reaches something FLTK
  draws):

  | Where | Before | Now |
  |---|---|---|
  | File Too Large message | raw | fixed (above) |
  | Loading File status line | raw | fixed (above) |
  | Large File Warning message | literal (T0173) | unchanged, pinned by the test |
  | **Status bar** path (`src/ui/status_bar.rs`) | raw: a frame label, so the last lone `@` hid the rest of the line, "Ln/Col" included | fixed: `frame_label` composes the line as plain text (the columns counted are the columns drawn), then doubles `@` |
  | Save, close and reload prompts, error messages (`state.rs`, `show_themed_choice` / `show_themed_message`) | literal (T0173) | unchanged |
  | Start page, Recent Files rows | literal (`escape_label_text`, T0116) | unchanged |
  | File tree items | literal (T0175) | unchanged |
  | Tree view and split view headers | literal (`plugin_text_label`, T0176) | unchanged |
  | Main window title, read-only viewer title | window titles go to the window manager; FLTK reads no symbols there | unchanged |
  | Tab bar | drawn with `draw_text` at a point, which reads no symbols | unchanged |

### Verification

- **Red tests first** (logs in `~/Code/personal/ferrispad-wt/T0165.saved/`):
  - `tests/ui_dialogs.rs` → `new_dialog_windows_build`, new
    `at_sign_name_failures`: File Too Large and Loading File, built for
    `@a @-> b@@c @d.log` (a leading `@`, an arrow `@->`, a doubled `@@`,
    a last lone `@`), failed with "is not literal (an '@' not doubled)" and
    "no label draws …"; the 255-character `@a@a…` name failed the same way
    (`red-test.log`). The red runs were taken on this branch with only the
    escaping taken out. The Large File Warning passed
    already.
  - `src/ui/status_bar.rs` → `path_with_at_sign_shows_as_written` failed:
    "the label is not literal: \"  /home/u/@work/a@b @menu.txt … Ln 2, Col
    1    \"" (`red-status-bar.log`).
  - Both green after the fix (`green-test.log`, `green-status-bar.log`).
- **The check's model:** FLTK reads a lone `@` at the start of a label, or
  the last lone `@`, as a symbol, and draws `@@` as one `@`. The tests are
  stricter: a label passes only when every `@` is doubled, the form that
  always shows as written. `drawn_label_text_reads_at_signs_as_fltk_does`
  pins that reading.
- **In the real app** (`compare.sh docs/pr/scenarios/at-sign-names.sh`,
  master `a4994a4` vs the branch, light and dark, and again at
  `--font 18`): with fixtures named `generated-@work notes a@@b @….log`,
  File Too Large showed only `"generated-` before and the whole name
  after; the status bar showed only `generated-`, with no "Ln/Col",
  before, and the whole path with `Ln 1, Col 1` after. The Large File
  Warning is the same before and after. Loading File is too short-lived
  to shoot; the test covers it.
- **The fit measures the line as drawn** (review, f5): `at_sign_fit_failures`
  builds both dialogs for the longest name of `@` whose line fits when each
  `@` counts once (28 `@` for File Too Large, 20 for Loading File with the
  host fonts), and checks it is shown whole, with no "…". Against a
  `fit_name` that measures the escaped line it failed: "file too large: the
  28-'@' name fits as drawn but is shortened" and the same for Loading
  (`red-M4-fit.log`); green on the fix (`green-fit.log`).
- **Width:** the same test runs the layout check (`layout_failures`, label
  2 pt larger) on both dialogs for `AT_NAME` and for the 255-character
  name that is half `@`: it fits. T0164's long-name dialogs are unchanged
  and still pass.

## Acceptance criteria

- [x] A file name with `@` (leading, after a space, doubled) shows exactly
      as written in File Too Large, Loading File and Large File Warning.
- [x] The sweep's other labels that show a file name are listed here and
      fixed the same way.
- [x] The red test failed before the fix and passes after it.
- [x] T0164's long-name tests still pass.
- [x] `scripts/gates.sh` is green.

## Affected files

- `src/ui/dialogs/large_file.rs`: the three dialogs' labels.
- `src/ui/dialogs/mod.rs`: not changed; its `escape_symbols` is reused.
- `src/ui/status_bar.rs`: the path label (found by the sweep).
- `tests/ui_dialogs.rs`: the `@` entries; `tests/support/ui_layout.rs`: a
  `labels` walker.
- `docs/pr/scenarios/at-sign-names.sh`: the `@` scenario (its fixtures are
  generated, so gitignored).

## User verification

- 2026-12-12: the user read the PR #393 page at head 24d320d and approved
  it ("ok 393"). The ticket moves to `3-done/`.

## Notes

- FLTK's symbol syntax is described in the Fl_Widget::label documentation
  (`@` symbols, `@@` for a literal `@`).
- State of `master` on 2026-12-11 (a4994a4):
  - The helper exists: `escape_symbols` in `src/ui/dialogs/mod.rs` (`@` →
    `@@`). Reuse it, do not write a new one.
  - Large File Warning is probably already fixed. It goes through
    `show_themed_choice`, whose message frame uses `popup_message_label`,
    which escapes `@` (T0173). Confirm it with a test, and do not escape the
    name twice.
  - File Too Large (`msg_frame.set_label`, `large_file.rs` ~line 112) and
    Loading File (`status.set_label`, ~line 310) still put the name in the
    label raw. These are the red-test targets.
