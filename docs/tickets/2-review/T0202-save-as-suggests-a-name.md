---
id: T0202
title: Suggest a file name with .txt in the Save As dialog, without forcing it
status: review
created: 2026-12-14
severity: minor
area: ui
release: 1.0.0
depends-on: []
issue: 414
---

## Goal

GitHub issue #414 (an external user): Save As on a new document opens with
an empty name and no file type, so a document saved as `notes` has no
extension. A text editor should suggest `.txt`. The suggestion must stay
only a suggestion: a person who deletes `.txt` (or types `Makefile`,
`LICENSE`) gets a file named exactly as typed.

The idea: **suggest, never enforce.** The dialog opens with a name already
typed in; FerrisPad writes whatever path the dialog returns, unchanged.

## In scope

- A pure function (e.g. `suggested_save_name(doc) -> String`, next to the
  document or the file controller) with unit tests:
  - an untitled document → its tab name plus `.txt`: `Untitled.txt`,
    `Untitled 2.txt` (`Document::untitled_name`, `src/app/domain/document.rs:261`);
  - a document that has a path → its current file name, unchanged (`Makefile`
    stays `Makefile`, `a.rs` stays `a.rs`).
- `native_save_dialog` (`src/ui/file_dialogs.rs:240`) takes the suggested
  name and presets it in **every backend**: the native chooser (Windows,
  macOS, GTK) and zenity via `NativeFileChooser::set_preset_file`; the
  themed FLTK fallback (`show_themed`) via the chooser's value. The open
  dialogs stay as they are.
- `file_save_as` (`src/app/controllers/file.rs:612`) passes the suggestion
  and still writes the returned path **as is**: no extension is appended
  after the dialog (Windows: see below).
- **macOS** (the orchestrator's runs on the Mac, with the user's
  authorization, 2026-12-14): NSSavePanel hides a known extension unless
  the panel has a filter (Finder's default), and keeps a hidden one under a
  name typed over its initial selection, the basename: `Makefile` became
  `Makefile.txt` with nothing visible. The macOS native save panel gets
  one filter, "Text Documents (*.txt)": FLTK then shows the extension
  (`setExtensionHidden:NO`), sets no allowed types (no `USE_FILTER_EXT`),
  and nothing is appended after the dialog. The preset stays
  `Untitled.txt`.
- **Windows only** (the user's decision of 2026-12-14, after the VM showed
  that Explorer hides the preset's `.txt`): the Save As dialog gets
  Notepad's two filters, "Text Documents (*.txt)" first and selected, and
  "All Files (*.*)". Like Notepad: with Text, a name without an extension
  is saved with `.txt` (`notes` → `notes.txt`), a name with one keeps it
  (`a.rs`); with All Files, the name is saved as typed (`Makefile`). The
  preset stays as above. FLTK's Windows chooser sets no default extension
  (`lpstrDefExt`), so FerrisPad adds `.txt` after the dialog, when the
  chosen filter (`filter_value`) is Text: a pure function with unit tests.
  When that `.txt` names an existing file, FerrisPad asks before replacing
  it (the OS asked only about the name it returned).

## Out of scope

- A setting for the default extension (`.md`, `.rs`…) asked in the issue:
  a later ticket; the function above is where it would plug in.
- A default extension, allowed types or appending after the dialog on
  macOS, GTK, zenity and the themed chooser: they would make the OS append
  or require the extension. GTK, zenity and the themed chooser get no
  filter; macOS gets one filter only to keep the extension visible (no
  `USE_FILTER_EXT`, no allowed types). Windows has its two filters
  (above), where All Files keeps extensionless names.
- Plain Save of a document that has a path (no dialog), Open dialogs,
  session Save As.

## How to test

### Unit tests

```bash
scripts/linux-container.sh -- nix develop -c cargo test suggested_save_name   # macOS host
nix develop -c cargo test suggested_save_name                                 # Linux host
```

- Before the change: the tests do not compile (no such function) or, if
  written against the dialog call, the dialog gets no name. Record it.
- After: `Untitled` → `Untitled.txt`, `Untitled 2` → `Untitled 2.txt`, a
  document at `/x/Makefile` → `Makefile`, at `/x/a.rs` → `a.rs`.
- Windows' Text filter (`cargo test text_filter`):
  `with_text_filter_extension` adds `.txt` to `C:\t\notes` with Text, not
  to `a.rs`, `Untitled.txt`, `.gitignore`, nor with All Files; a dot in a
  folder name does not count.

### Screenshots (Linux, new-pr skill)

`shoot.sh` scenario: new document, type text, File → Save As: the name
field shows `Untitled.txt` (before: empty). Shoot the GTK/zenity/themed
dialog that the container's Xvfb offers; read the shot.

### Windows (winvm skill, the real native dialog)

On the native ARM64 build in the VM (`winvm.sh fetch-build`), drive Save As
and list the saved files over SSH (the cases as the user decided them on
2026-12-14; scenario `docs/pr/scenarios/windows/save-as-name.sh`):

1. keep `Untitled.txt` → `Untitled.txt` is written;
2. type `notes` with the Text filter → `notes.txt`;
3. type `Makefile` with All Files → `Makefile`;
4. type `"LICENSE"` (quoted) with Text → report what happens;
5. type `a.rs` with Text → `a.rs`;
6. type `notes` again with Text → FerrisPad asks before replacing
   `notes.txt`; Cancel keeps it.

Screenshot the dialog with the preset name and with the filter list open,
the FerrisPad window widened and narrowed (`windows-test` habit).

### Manual repro (a person at the keyboard)

1. macOS: `cargo build && HOME=$(mktemp -d) target/debug/FerrisPad`.
2. New document, type text, File → Save As.
3. Expect the name field prefilled with `Untitled.txt`; deleting `.txt`
   saves a file without extension. macOS: `.txt` visible, a row "Save As:
   Text Documents (*.txt)"; replacing the whole name with `Makefile` saves
   `Makefile`.
4. Windows: the field shows `Untitled` (Explorer hides `.txt`), the type
   "Text Documents (*.txt)". `notes` is saved as `notes.txt`; `Makefile`
   with "All Files (*.*)" as `Makefile`.

## What was done

- `suggested_save_name(file_path, display_name)` in
  `src/app/domain/document.rs` (and `Document::suggested_save_name`): a
  path's own file name, unchanged; else the tab name plus `.txt`.
- `native_save_dialog(directory, suggested_name, theme_bg)` presets the
  name in every backend (`src/ui/file_dialogs.rs`):
  - native (GTK, Windows, macOS): `NativeFileChooser::set_preset_file`
    with the bare name, next to `set_directory`. FLTK's GTK driver uses
    `gtk_file_chooser_set_current_name`, Windows puts it in `lpstrFile`
    next to `lpstrInitialDir`, macOS in the panel's name field;
  - zenity: FLTK's zenity driver passes only the preset
    (`--filename=<preset>`) and drops the folder, so it gets
    `<folder>/<name>` (`preset_in_folder`);
  - themed `Fl_File_Chooser`: `value()` makes a bare name absolute from
    the process's working folder and moves the list there, so it also
    gets `<folder>/<name>`.
  No filter and no default extension anywhere; the open dialogs pass no
  preset.
- `file_save_as` (`src/app/controllers/file.rs`) passes the suggestion
  and writes the returned path as is.
- Screenshots: `shoot.sh` gained one opt-in, `SAVE_AS_DIALOG=themed` with
  the helper `save_as` (orchestrator's decision, option B: themed chooser
  only). It is honoured only in the Linux container, tolerates only the
  `zenity --version` probe in the shim log, and fails the run if the app
  maps `libgtk` or the window that opens is not its own "Save As". The
  selftest has 8 new checks. Scenario: `docs/pr/scenarios/save-as-name.sh`.
  GTK and zenity were not shot (that would widen the isolation; their
  preset paths are covered by `preset_in_folder_carries_the_folder`).

### Windows filters (the user's decision of 2026-12-14)

- `windows_save_dialog` (`src/ui/file_dialogs.rs`, `cfg(target_os =
  "windows")`): `set_filter("Text Documents\t*.txt")`, which FLTK shows
  as "Text Documents (*.txt)", followed by the "All Files (*.*)" that
  FLTK's Windows driver always appends (naming it too listed it twice: the
  first VM run of 0985dc9 showed the doubled entry), and
  `set_filter_value(0)`, the preset as before. FLTK's Windows chooser
  never sets `lpstrDefExt` (`Fl_Native_File_Chooser_WIN32.cxx`), so
  Windows appends nothing itself. After the dialog,
  `with_text_filter_extension(path, filter_value() == 0)` adds `.txt`
  when the file name has no `.`; All Files returns the path unchanged.
- The OS asked about overwriting only the name it returned. When the
  added `.txt` names an existing file, FerrisPad asks ("<name> already
  exists. Do you want to replace it?", Cancel / Replace, themed). Cancel
  cancels the Save As.
- Every other system: no filter, nothing appended, as before.
- Red: `cargo test --lib text_filter` before the function existed,
  `error[E0425]` ×8. Green: 1 passed.

### macOS: the Text Documents filter (after the orchestrator's Mac runs)

The orchestrator ran the branch on the Mac's screen (native Cocoa build,
fresh `HOME`, System Events keystrokes, `AppleShowAllExtensions` unset,
the macOS default), with the user's authorization.

- **93c4698** (`Untitled.txt` preset, no filter): the panel showed
  `Untitled`, its `.txt` hidden. Keeping it wrote `Untitled.txt`. A name
  typed over the panel's initial selection, which is the basename only,
  kept the hidden extension: `Makefile` → `Makefile.txt`, with nothing
  visible. Replacing the whole field saved the name as typed.
- **39a36d0** (bare `Untitled` preset on macOS, commit 4b075a0): typed
  names saved as typed, but keeping the preset wrote `Untitled`, no `.txt`:
  the issue was not solved on macOS.
- **The orchestrator's experiment**, adopted here: `.txt` preset plus the
  filter "Text Documents\t*.txt" on the save panel. FLTK's Quartz driver
  (`Fl_Native_File_Chooser_MAC.mm`) then calls `setCanSelectHiddenExtension:YES`
  and `setExtensionHidden:NO`: the panel shows `Untitled.txt` with its
  extension and a second row, "Save As: Text Documents (*.txt)". Keep →
  `Untitled.txt`; whole field replaced → `Untitled 2`, `Makefile`,
  `notes-copy` exactly as typed; typed over the basename selection →
  `Makefile.txt`, visible in the field before saving, so it can be
  deleted. No allowed types (no `USE_FILTER_EXT`), nothing appended after
  the dialog.

Code: `native_save_filter(std::env::consts::OS)` gives the filter for
`macos` only, applied in `show_native` before the preset (Save As is the
only caller with a preset). `UNTITLED_EXTENSION` and
`suggested_save_name_with` (4b075a0) are gone: `.txt` everywhere. One
entry, not Text plus All Files: with no allowed types, All Files would
choose nothing different, and the row reads as the file's type. Red:
`only_macos_save_panel_gets_the_text_filter` did not compile (E0425 ×4).
Green: 7 passed, clippy clean.

### Review fixes on 93c4698 (reviewer APPROVE, two more)

- The Windows question before an added `.txt` replaces a file now has
  Cancel as the Enter default (b1) and Replace in b0, like FerrisPad's
  other destructive questions (`state.rs`, "Replace settings.json?") and
  Windows' own.
- `text_filter_adds_txt_only_to_a_name_without_extension` asserts that a
  trailing-dot name (`C:\t\name.`) is left as typed (Windows drops the
  dot).

### Review fixes (reviewer on 4d238dc, via the orchestrator)

1. Save As on a saved document started in `last_open_directory`, the
   folder of the last file opened. It now starts in the document's own
   folder, else the last folder (`save_as_start_dir`).
2. An empty parent (`FerrisPad notes.txt`, a bare relative path) set
   `last_open_directory = Some("")`, and zenity and the themed chooser
   read the preset `/notes.txt`, in the root. `dialog_parent` gives `None`
   for an empty parent at the three places that set it; `choose`,
   `preset_in_folder` and the Windows dialog treat `""` as no folder.
   Red: `save_as_starts_in_the_documents_own_folder` and
   `an_empty_parent_is_no_dialog_folder` did not compile (E0425 ×9). With
   those helpers in, `preset_in_folder_carries_the_folder` failed for the
   bug's reason: `left: "/notes.txt"`, `right: "notes.txt"`. Green: all 6.
3. `shoot.sh`: the `zenity --version` probe is tolerated only once
   `save_as` ran (`save_as_ran`), and GTK is checked again at the end of
   every opt-in run, before the app is stopped (`gtk_at_end`). Selftest
   3 new checks: 31 ok.
4. The scenarios README lists `windows/save-as-name.sh`.

### Red run (before the function existed)

`scripts/linux-container.sh -- nix develop -c cargo test --lib suggested_save_name`:
"error[E0425]: cannot find function suggested_save_name in this scope"
(5 times), exit 101.

### Green

The same command plus `preset_in_folder`: 3 passed
(`suggested_save_name_untitled_gets_txt`,
`suggested_save_name_keeps_the_current_file_name`,
`preset_in_folder_carries_the_folder`). `scripts/gates.sh`: exit 0.
`shoot.sh --selftest`: all checks ok, the 8 new ones included.

### Linux screenshots

`compare.sh docs/pr/scenarios/save-as-name.sh` (and `--font 18`), master
d76c0ae vs the branch, light and dark: before, the Filename field holds
only the folder and OK is disabled; after, `<folder>/Untitled.txt` with
OK enabled.

### Windows (winvm)

**Final run, with Notepad's filters (head b00800d).** Native ARM64 build
from the branch's `release.yml` run 49401987846 (dispatched on
`ticket/T0202`: build only, not signed or published), artifact
`windows-bin-arm64`, `FerrisPad-v0.9.11-dev.b00800d-windows-arm64.exe`,
sha256 `47342295f28e3f6826a016914df3ddb410db85374557f0660668f24dc54ed3ea`,
taken with `gh run download` once its ARM64 job was done (`fetch-build`
waits for the whole run). Windows 11 Pro 26H2 ARM64 in the winvm VM
(darwin-arm64 profile, `WINVM_MEM=4G`), scenario
`docs/pr/scenarios/windows/save-as-name.sh`, light and dark (one run each,
about 4 min):

```bash
THEME=light WINVM_MEM=4G .agents/skills/winvm/winvm.sh scenario \
  docs/pr/scenarios/windows/save-as-name.sh <outdir> --app <FerrisPad-…-windows-arm64.exe>
```

`dir /b C:\t` and the contents, the same in both runs:

| Case | Typed, filter | Written | Content |
|---|---|---|---|
| 1 | preset kept, Text | `Untitled.txt` | first |
| 2 | `notes`, Text | `notes.txt` | second |
| 3 | `Makefile`, All Files | `Makefile` | third |
| 4 | `"LICENSE"` (quoted), Text | `LICENSE.txt` | fourth |
| 5 | `a.rs`, Text | `a.rs` | fifth |
| 6 | `notes` again, Text | asked "notes.txt already exists. Do you want to replace it?"; Cancel | `notes.txt` still holds `second` |

- **A quoted name does not keep a bare name.** The dialog strips the
  quotes before FerrisPad sees the path, so `"LICENSE"` with the Text
  filter is saved as `LICENSE.txt`. All Files is the documented way to a
  name without an extension.
- **Explorer hides known extensions** (`HideFileExt` = 1 in the VM): the
  field shows the preset as `Untitled`, the file written is
  `Untitled.txt`.
- The filter list holds exactly "Text Documents (*.txt)", selected, and
  "All Files (*.*)". The first run of 0985dc9 listed All Files twice
  (FerrisPad named it and FLTK appends its own); b00800d names only Text.
  That run also showed that Alt+T reaches the address bar, not "Save as
  type": the scenario now clicks the combo.
- Shots: FerrisPad narrow (900x600) and maximized, the dialog, the filter
  list open, All Files chosen, the quoted result, the replace question;
  the pointer on the screen's right edge, so none shows.

**Earlier runs** (e335aeb, before the filters): no filter, the three
cases `Untitled.txt`, `Untitled`, `Makefile`. They found the hidden
extension that led to the user's decision.

## Acceptance criteria

- [x] Save As on an untitled document presets `Untitled[ n].txt` in the
      native, zenity and themed dialogs (macOS: with the extension
      visible, through the Text Documents filter). (Shot: themed on Linux, native on
      Windows; zenity and GTK by unit test of their preset; macOS by the
      user.)
- [x] Save As on a saved document presets its current file name and
      starts in its folder (unit tests
      `suggested_save_name_keeps_the_current_file_name`,
      `save_as_starts_in_the_documents_own_folder`).
- [x] A name typed without extension is saved without extension on macOS
      and Linux; on Windows with "All Files (*.*)", while the Text filter
      adds `.txt` as Notepad does (the user's decision of 2026-12-14; VM
      run recorded in the ticket).
- [x] Windows: adding `.txt` never replaces an existing file without
      asking (case 6 of the VM run).
- [x] Unit tests for the suggested name, green.
- [x] `scripts/gates.sh` green (fmt, clippy `-D warnings`, tests).

## Affected files

- `src/ui/file_dialogs.rs` — `native_save_dialog`, `show_native`,
  `show_themed`: a preset name; Windows: `windows_save_dialog`,
  `with_text_filter_extension`.
- `src/app/controllers/file.rs:612` — `file_save_as` passes the suggestion
  and the start folder (`save_as_start_dir`, `dialog_parent`).
- `.agents/skills/new-pr/shoot.sh`, `docs/pr/scenarios/` — the
  `SAVE_AS_DIALOG=themed` opt-in and the Linux and Windows scenarios.
- `src/app/domain/document.rs` (or the controller) — the suggestion
  function and its tests.

## Notes

- Origin: GitHub issue #414, opened by an external user on 2026-12-14
  (labelled `bug`; it is an enhancement). **#414 is this ticket's tracking
  issue**: do not open another one; set `issue: 414` when work starts, and
  the merge body ends in `Closes #414`. No comment, label change or reply on
  #414 without the user's go-ahead.
- Not a security defect: only the user's own files and actions.
