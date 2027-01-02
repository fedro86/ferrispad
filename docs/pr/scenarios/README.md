# Screenshot scenarios

A scenario drives FerrisPad for the screenshots of a PR page. The `new-pr`
skill runs scenarios with two tools:

- **`.claude/skills/new-pr/shoot.sh`** runs one scenario on one binary.
- **`.claude/skills/new-pr/compare.sh`** runs one scenario on a base ref
  and on the branch, light and dark, and writes labelled `before | after`
  montages.

Both start the app in an isolated Xvfb (on a macOS host, inside the
Linux container of `scripts/linux-container.sh`), with a private D-Bus, no
compositor, shimmed openers and throwaway config/data dirs. See the
header of `shoot.sh`. Never drive FerrisPad with a hand-written script.

```bash
.claude/skills/new-pr/compare.sh docs/pr/scenarios/start-page.sh \
    ~/.cache/ferrispad-uitest-T0114 --before 0.9.10-rc.2
```

## Format

A scenario is a bash file that `shoot.sh` sources:

```bash
# What this scenario shows, and for which ticket.
SETTINGS_EXTRA='"word_wrap_enabled": true'  # optional: extra settings.json members
OPEN_FILES=(hello.rs)                        # optional: fixtures opened on the command line

scenario() {
  shot editor                  # the main window
  menu View                    # open a menu of the menu bar
  shot view-menu
  key Escape
  key ctrl+f                   # a shortcut
  shot find-dialog 'Find'      # a dialog, matched by its window title
}
```

`shoot.sh` gives every run a fresh `settings.json` with:

- the theme (`--theme light|dark`);
- the editor font (`--font N`, default 16);
- the window size (`--size WxH`, default 1100x740) at position 0,0;
- tabs on;
- update checks off.

`SETTINGS_EXTRA` adds members to that file.

Before the scenario, the main window gets the keyboard focus without a
click (`focus_main`). Nothing in the app changes before the scenario's
first step: a restored cursor, a selection and the status bar's Ln/Col
are the app's own (T0129).

### The helpers

Coordinates are relative to the main window.

| Helper | What it does |
|---|---|
| `click X Y`, `dclick X Y` | Click, or double-click. FLTK needs the pointer to arrive first, so the helper moves the pointer, pauses, then clicks. |
| `key KEYS…` | Press xdotool key names: `ctrl+t`, `Escape`, `Return`, `Down`. It refuses `ctrl+o`, `ctrl+s` and `ctrl+shift+s`. |
| `type "text"` | Type into the focused widget. |
| `menu File\|Edit\|View\|Format\|Plugins\|Help` | Open a menu. There is no window manager, so Alt shortcuts do not open menus. |
| `wait_idle [S]` | Wait until the app uses no CPU. Every helper already does this. |
| `focus_main` | Give the main window the keyboard again, for example after a dialog. It uses X input focus, not a click, so it changes nothing in the app. Keys then reach the shortcuts and the widget that last had the focus; to type into the editor after a dialog, click its text on purpose. |
| `shot NAME [REGEX]` | PNG of the main window, or of the window whose title matches `REGEX`. At most 1600 px wide. |
| `shot_screen NAME` | PNG of the whole virtual screen. |
| `save_as` | File → Save As… by the menu. Only with `SAVE_AS_DIALOG=themed`, `gtk` or `zenity`, and only in the Linux container (below). |

### Rules

- **Never open a file dialog**, and never click File → Open…, Save As…,
  the start page's Open File and Wiki buttons, or Details links. Open
  fixtures with `OPEN_FILES`. File dialogs and browsers are what escaped
  to the user's desktop on 2026-11-27, and the shims now make them fail
  the run.
- **The one exception: `SAVE_AS_DIALOG=themed|gtk|zenity`** (T0202,
  T0204). A scenario that sets it may call `save_as`, which opens File →
  Save As… by the menu, to shoot one of FerrisPad's three Linux backends
  (it tries GTK, then zenity, then its themed chooser). `key` still
  refuses `ctrl+o`, `ctrl+s` and `ctrl+shift+s`, and kdialog, xdg-open,
  gio and the other tools stay failing shims. `shoot.sh` honours it only
  inside the Linux container, whose only display is the run's Xvfb:
  `FERRISPAD_CONTAINER=1` plus Docker's `/.dockerenv` and no user display
  behind the run, since a variable alone proves nothing. Only the
  scenario sets `SAVE_AS_DIALOG` (it is reset before the scenario is
  read). On a Linux host, where a dialog
  could reach the user's desktop, the run is refused before the app
  starts, and so is any other value. In every case the dialog's window
  must be titled "Save As" and belong to the app, or to a process with
  the run's marker (zenity). Per backend:
  - `themed`: the container has no GTK, and FerrisPad's zenity probe
    (`zenity --version`) hits the shim, so it picks FLTK's chooser. That
    probe is the only shim call tolerated; the app must never map
    `libgtk`.
  - `gtk`: GTK 3, its schemas and the Adwaita icons come from the
    flake.lock's nixpkgs (fetched into the container's store, no build),
    and only the app's `LD_LIBRARY_PATH` points at them. `GTK_USE_PORTAL=0`
    and the portal-less private bus keep the dialog in the app. The app
    must have mapped `libgtk`; no shim call is tolerated.
  - `zenity`: the shim directory stays first in `PATH`; its `zenity`
    becomes a gate that reads the arguments one by one and runs the real
    zenity (nixpkgs, GTK 4) for exactly `--version`, or for FLTK's Save
    As list in FLTK's order (`[--title T] --file-selection --save
    [--confirm-overwrite] [--filename=…] [--file-filter=…]…`), and logs
    every call; any other zenity call (another mode, an extra flag,
    `--display`) fails as before. The app gets no GTK. The
    real zenity must have run the Save As, and the app must not map
    `libgtk`.
  GTK and zenity follow the desktop's settings, not FerrisPad's theme;
  the container has none, so both draw Adwaita's light theme in
  `--theme dark` too.
- **Fixtures only.** Use the files in `fixtures/`, written for screenshots.
  Never use a user's real file, setting or session.
- **Look at every shot**, edge by edge. Clipping, overflow and overlap are
  blocking.

## The scenarios here

| Scenario | Shows | Model for |
|---|---|---|
| `start-page.sh` | the start page of a fresh install | a page with no interaction (T0114) |
| `editor.sh` | `fixtures/hello.rs` in the editor, the View menu, the Find dialog | the editor, a menu, a dialog |
| `start-page-recent.sh` | the start page with four recent files, after closing their tabs (T0108) | a page at several window sizes (`--size`) |
| `dialogs.sh` | every dialog reachable from a menu or a shortcut, with the fixture plugin `plugins/dialogs-demo` (T0106) | many dialogs in one run: `_dialog-helpers.sh` (`focus`, `close`, `click_in`) |
| `dialogs-permission.sh` | the plugin permission request at startup | a dialog shown at startup |
| `dialogs-large-file.sh` | the large-file warning, on a generated 1.5 MB fixture | a generated, gitignored fixture (`gen_fixture`) |
| `dialogs-too-large.sh` | "File Too Large", then the read-only viewer | a click inside a dialog |
| `tab-labels.sh` | the file `fixtures/Untitled` next to a new untitled tab (T0112) | the tab bar after a shortcut |
| `file-tree.sh` | the file tree with every git-status color, unselected then with a row selected, with the fixture plugin `plugins/tree-demo` (T0104, T0109) | a fixture plugin copied at source time |
| `file-tree-solarized.sh`, `file-tree-github-eighties.sh`, `file-tree-github-mocha.sh` | `file-tree.sh` on the other built-in themes (T0109) | a scenario that reuses another with different settings |
| `session-active-tab.sh` | a restored session of three fixtures whose first tab was active (T0128) | a saved session written at source time into the run's own `XDG_DATA_HOME` |
| `tab-group-menu.sh` | the tab context menu's "Move to group" for groups named `a/b`, `R&D` and `notes` twice, then a pick (T0130) | a right-click (`point`, then `xdotool click 3`) and a popup menu in `shot_screen` |
| `powershell.sh` | `fixtures/sample.ps1` in the editor: comments, variables, cmdlets, strings and a here-string (T0132) | a syntax's highlighting |
| `tabs-off-unsaved.sh` | tabs off, unsaved text in `hello.rs`, then Ctrl+N: the "Unsaved Changes" prompt, then Cancel (T0138) | `SETTINGS_EXTRA` with tabs off, a conditional shot for a window only the branch shows |
| `about-licenses.sh` | Help → About, its "Third-party licenses" viewer, then the viewer's end (T0133) | a click at a measured button position (`LICENSES_X`), a key inside a dialog |
| `single-instance.sh` | a second launch with `notes.txt` while `hello.rs` is open, and the first instance's idle CPU after it (T0134) | a second process started by the scenario, in the run's environment |
| `single-instance-flags.sh` | later launches with `--line`, `--new-window` and `--session`, logged as forwarded or not (T0134) | a scenario whose result is mostly its log |
| `settings.sh` | File → Settings…, the whole dialog (T0135: "Open files in the running window") | a dialog opened from a menu, at `--font 18` too |
| `single-instance-setting-off.sh` | `single-instance.sh` with "Open files in the running window" off: the second launch keeps its own window, and no socket exists (T0135) | `SETTINGS_EXTRA` for a setting the scenario is about |
| `single-instance-live-toggle.sh` | "Open files in the running window" switched off and on again in Settings, with no restart: the sockets and a later launch after each Save, in the log (T0135) | clicks inside a dialog (`click_in`), a result read from the log |
| `settings-invalid-utf8.sh` | a `settings.json` with one byte that is not UTF-8: whether the run's settings hold and the file is left alone (T0144) | a raw byte in `SETTINGS_EXTRA` (`$'…'`), a check logged by the scenario |
| `settings-unreadable.sh` | a `settings.json` made `0000`, then a second FerrisPad (`--new-window`): its toast, its Settings dialog with the notice, the Save's confirm answered Keep, a graceful quit, and whether the file survived (T0144) | driving a second instance's windows (`win_of_p`, `click_p`, `shot_p`), a checksum in the log |
| `tree-search.sh` | the tree panel's search box idle, with "mod" typed, then selected, with the fixture plugin `plugins/tree-demo` (T0179) | typing into a panel's field (`click`, `type`, `key ctrl+a`) |
| `diagnostics-warning.sh` | the diagnostics panel with warnings only, its orange header bar (T0179) | a fixture plugin edited at source time (`sed` on its copy) |
| `surfaces.sh` | a Warning toast from the fixture plugin `plugins/surfaces-demo`, an inactive tab, then the Find dialog with its dim hint (T0179) | a short-lived toast, shot at the first idle |
| `tab-group-colors.sh` | every tab group color, four groups expanded and three collapsed, then the pointer on a pill, a chip and an inactive tab's × (T0180) | a saved session with groups, hover shots at `--size 1400x400` |
| `terminal-colors.sh` | the terminal panel printing `fixtures/terminal-colors.ans`: the 16 ANSI colors, an `ls`-like line, a test run, 256-color and RGB samples, reverse video and colored cell backgrounds (T0181) | a plugin menu item that opens a terminal (`plugins/terminal-demo`, its `cat` approved in `SETTINGS_EXTRA`); `on_document_open` does not run for a file opened on the command line |
| `save-as-name.sh` | File → Save As… on a new document: the themed chooser's Filename field, empty before, `Untitled.txt` after; cancelled, nothing saved (T0202) | the `SAVE_AS_DIALOG=themed` opt-in and `save_as` |
| `save-as-name-gtk.sh`, `save-as-name-zenity.sh` | `save-as-name.sh` in the GTK 3 chooser and in zenity's, `Untitled.txt` in the Name field (T0204) | the `SAVE_AS_DIALOG=gtk` and `zenity` opt-ins |
| `save-as-replace.sh`, `save-as-replace-gtk.sh`, `save-as-replace-zenity.sh` | Save As onto `Untitled.txt`, which exists, in each of the three Linux choosers: after T0251 one question, Enter keeps the file, Replace writes it; the file after each step is in the log | accepting the name in a chooser (`_save-as-replace-steps.sh`) |
| `nul-bytes.sh` | `fixtures/nul-bytes.txt`, the file of issue #420 with one NUL byte: opened, one character typed, File → Save, then File → Reload to show what is on disk (T0205) | steps shared in `_nul-bytes-steps.sh`: menu items clicked at measured places; a fixture whose save on `master` cuts the run's own copy |
| `nul-bytes-alt.sh` | `fixtures/nul-bytes-alt.txt`, a NUL byte and a real U+FFFD: the NUL shown as ¤, the same steps (T0205) | as `nul-bytes.sh` |
| `nul-bytes-unsafe.sh` | `fixtures/nul-bytes-unsafe.txt`, a NUL byte with a real U+FFFD and a real U+00A4: the save is refused (T0205) | as `nul-bytes.sh` |
| `bom.sh` | `fixtures/bom.txt`, UTF-8 with a byte order mark as Windows PowerShell writes it: the status bar's column at the end of line 1, then one character typed at the start, File → Save and File → Reload (T0206) | the BOM is zero-width: the column shows whether it is in the buffer; menu items as in `_nul-bytes-steps.sh` |
| `cursor-in-view.sh` | 20,000 long lines: a click in the window's last row, then Ctrl+= three times, and again with View → Toggle Word Wrap: the cursor stays in view; Ctrl+= far down in the file: the same lines stay; Ctrl+= scrolled sideways (T0246) | `generated-cursor.txt`, built in the scenario; the View menu walked with the arrow keys |
| `cursor-in-view-settings.sh` | The same file, a click far down: File → Settings, Save with nothing changed, then with word wrap off: the cursor and the lines stay (T0246) | `generated-cursor.txt`, built in the scenario; `_dialog-helpers.sh` |
| `split-read-only.sh` | "typed" in the read-only right pane of a diff tab, then a selection with Shift+Right (T0238) | a click, typed text and a keyboard selection in a pane; the fixture plugin `plugins/diff-demo` |
| `undo-from-the-menu.sh` | a word typed at the end of a 200-line file, then Edit → Undo and Edit → Redo, each from the start of the file: the view goes to the change (T0242) | the Edit menu walked with the keyboard; a generated fixture |
| `undo-with-text-selected.sh` | a new document: a word typed, the word after it selected, then Edit → Undo and a letter: nothing is selected and the letter replaces nothing (T0256; before T0242 it replaced the selected word) | the Edit menu walked with the keyboard |
| `status-bar-selection.sh` | the status bar with one letter, a word and three CRLF lines selected, the three lines again at 700 and 500 px, then a file of 20,000 lines selected whole, in the normal window and in the smallest one (T0277) | `generated-many-lines.txt`, built in the scenario; `xdotool windowsize` |
| `split-selection.sh` | lines 1 to 4 of a diff tab with removed, added and modified lines selected with the mouse, in the left pane, then in the right one too (T0247) | a drag over text in a pane; the fixture plugin `plugins/diff-lines-demo` |
| `split-theme.sh` | View → Toggle Dark Mode, twice, with a diff tab of Rust code open, then once with the view docked: the code and the buttons follow the theme (T0255) | "switched" of one theme's run is "opened" of the other's, pixel by pixel; the fixture plugin `plugins/diff-theme-demo` |
| `edit-menu-in-a-pane.sh` | Edit → Select All, Cut and Undo with the keyboard in the editable pane of a split view, the document in view above it (T0250) | a docked split view; the fixture plugin `plugins/edit-pane-demo` |
| `diff-tab-typing.sh` | "typed" right after a diff tab opens, without a click, then the document's tab and "back": the first word is not in the document (T0259) | a click on a tab; the fixture plugin `plugins/diff-theme-demo` |
| `diff-tab-commands.sh` | Ctrl+T, then a click on the diff tab and Ctrl+W: the new document in front, then the diff closed (T0266) | the fixture plugin `plugins/diff-theme-demo` |
| `last-document-behind-diff.sh` | the x of the only document's tab with a diff tab in front, the diff tab's x, then the same with the diff tab behind the document: the diff and its tab stay, then the start page; Ctrl+F with the diff alone: a notice (T0273) | the fixture plugin `plugins/diff-theme-demo` |
| `diff-tab-find.sh` | Ctrl+F with a diff tab in front: a notice, no dialog (T0266) | a whole-screen shot; the fixture plugin `plugins/diff-theme-demo` |
| `diff-tab-go-to-line-min.sh` | Ctrl+G with a diff tab in front, in the smallest window: the notice shows whole (T0266) | 316x400, which FerrisPad widens to 328; the fixture plugin `plugins/diff-theme-demo` |
| `active-tab-after-review.sh` | an MCP client's review of `notes.txt` closed by `reload_file`: the tab of `notes.txt` is the active one again; then a docked view in the place of a review: the tab of its document is, and the review's tab is gone (T0269) | two MCP calls to the run's own server, then a file handed over by a second launch; the fixture plugin `plugins/edit-pane-demo` |
| `review-ends-late.sh` | an MCP client's review of `notes.txt`, a plugin's view in its place, then `reload_file`: the view stays as it was, in a tab and docked, and a click on the document's tab brings the document back (T0270) | sources `active-tab-after-review.sh`; the fixture plugins `plugins/diff-theme-demo` and `plugins/edit-pane-demo` |
| `accept-plugin-off.sh` | Accept in a plugin's diff tab after the plugin was turned off, in the smallest window: the view closes and a notice says that nothing changed (T0270) | the Plugins menu by keyboard, then the question's Accept; the fixture plugin `plugins/diff-theme-demo` |
| `split-char.sh` | a generated file over a 1 MB warning, loaded by the streaming load, whose 1 MiB block boundary falls inside an `è`: Open in the Large File Warning, then Ctrl+End to the lines with `è`, `€`, `à` and an emoji (T0207) | `generated-split-char.txt`, built and checked in the scenario; `large_file_warning_mb: 1` |
| `latin1-lines.sh` | a generated CRLF file over a 1 MB editable limit, with a Latin-1 `é` on line 1: Open Lines 2–10000 in the File Too Large dialog (refused before T0208 for the `é` before the range; opens after it) | `generated-latin1-lines.txt`, built and checked in the scenario; `max_editable_size_mb: 1` |
| `not-utf8-open.sh` | a generated file over a 1 MB warning, with a Latin-1 `é` (byte `E9`) on line 1, loaded by the streaming load: the open (a toast after T0210), then `x` typed and File → Save (the question after T0210, shot, then cancelled) | `generated-not-utf8.txt`, built in `_not-utf8-steps.sh`; `large_file_warning_mb: 1` |
| `not-utf8-nul-long-name.sh` | the same with a NUL byte too and a long file name: one toast says both, and must fit (T0210) | `generated-night-shift-…-not-utf8.txt`, built in `_not-utf8-steps.sh` |
| `not-utf8-save-as.sh` | the same, File → Save As: the question before the file dialog, then Cancel (T0210). Branch only (`shoot.sh`): on master Save As opens the native dialog, which the shims refuse | `generated-not-utf8.txt` |
| `viewer-open-not-utf8.sh` | a generated 3 MB file over a 2 MB editable limit, a Latin-1 `é` on line 1: View Read-Only (the label "Lines 1-a"), then Open (editable): refused after T0210, as Open Lines refuses such lines | `generated-viewer-not-utf8.txt`, built in the scenario |
| `viewer-open-long-lines.sh` | a generated file of one 3 MB line over a 2 MB editable limit: View Read-Only, then Open (editable): refused before reading after T0210, with Open Lines as the way on | `generated-viewer-one-line.txt`, built in the scenario |
| `viewer-goto-past-end.sh` | a generated file of 93750 lines over a 2 MB editable limit: View Read-Only, Go to Line `93700-999999`, then Open (editable): the label and the tab stop at line 93750 after T0210 | `generated-viewer-lines.txt`, built in the scenario |
| `viewer-pages.sh` | the read-only viewer: Next and Prev Page, a page turn after a scroll, Go to Line `20000-20040`, then Open, refused with a message that wraps the file's long name; the shots are the same before and after T0214 | a generated 2.8 MB file, built in the scenario |
| `viewer-go-to-line.sh` | the read-only viewer, scrolled down: Go to Line `20000-20040`, then `20000`, then Next Page and Prev Page, each after a scroll; after T0240 the line asked for, or the page's start, is at the top, and Prev Page shows the end of its page | `generated-viewer-go-to-line.txt`, about 2.5 MB, built in the scenario |
| `viewer-go-to-line-long.sh` | the same viewer on a log of 300-byte lines that wrap to several rows: Go to Line `1713`, then `8000`, its last line, then Prev Page, which shows the page's whole end (T0240) | `generated-viewer-long-lines.txt`, about 2.4 MB, built in the scenario; steps from `viewer-go-to-line.sh` |
| `viewer-find-not-utf8.sh` | the read-only viewer: Find `row 20000`, previous `row 9000` in Latin-1 rows, then next `"id":5000,` in log lines that wrap; after T0244 the match is in view each time | `generated-viewer-find-not-utf8.txt`, about 2.6 MB, built in the scenario; steps from `viewer-go-to-line.sh` |
| `viewer-page-keys.sh` | the read-only viewer: a digit typed in the text, Ctrl+End, then Page Up at the start of page 2 and Page Down at the end of page 1, and the Next Page button's tooltip; after T0245 the keys turn the page | `generated-viewer-go-to-line.txt`, about 2.5 MB, three pages, built in the scenario; steps from `viewer-go-to-line.sh` |
| `popup-long-name.sh` | the Large File Warning and Save As's question, for a file with a long name; the same before and after T0214 | generated by `_not-utf8-steps.sh` |
| `latin1-lines-refused.sh` | `latin1-lines.sh` with Open Lines 1–10000, whose own bytes hold the `é`: refused before and after T0208, with its new message after | the same fixture |
| `partial-save-changed.sh` | lines 2–10000 of a generated 2.4 MB log, one character typed, a line inserted at the file's start by the scenario, then File → Save: before T0209 written at the old offsets without a word, after it refused with a message (T0209) | the run's own copy changed between two steps (`$work/files`), shared steps in `_partial-save-steps.sh` |
| `partial-save-deleted.sh` | the same, with the file deleted before File → Save: the message for a file that no longer exists (T0209) | as `partial-save-changed.sh` |
| `partial-save-reload.sh` | the tail of the same log, five lines appended, then the focus to the Find dialog and back: an unedited part reloads without asking (T0209) | a focus change without a window manager (`close`, `editor`) |
| `session-restored-part.sh` | a saved session whose entry is the tail of the generated 4.4 MB log with an `x` typed, restored under a 10 MB limit, then File → Save: before T0211 the whole file's tab with only the tail's lines, and a Save that cut the file to them; after it the tail, and the `x` saved in place (T0211) | a session with a part record and a temp file written at source time (`sha256sum`), a result read from the log; shared steps in `_session-restored-part-steps.sh` |
| `session-restored-part-over-limit.sh` | the same session under a 1 MB limit: before T0211 skipped, the edits lost; after it the tail with its edit (T0211) | as `session-restored-part.sh` |
| `session-restored-part-old.sh` | the same session without the part record, as a session file from before T0211: after it the text in an Untitled tab, bound to no file (T0211) | as `session-restored-part.sh` |
| `session-unbound-edits.sh` | a saved session whose whole file `notes.txt` had unsaved edits and was deleted since: before T0211 the start page, the edits lost; after it an Untitled tab with them and the toast that says where they went (T0211) | a session that names a file never created, and a toast shot right after the restore |
| `session-unbound-edits-many.sh` | the same with two deleted files, `notes.txt` and `todo.txt`: after T0211 two Untitled tabs and one toast for both (T0211) | as `session-unbound-edits.sh` |
| `open-tail-over-limit.sh` | Open Tail on the generated 2.7 MB log of long lines under a 1 MB limit: before T0211 1.8 MB opened; after it the refusal that names the lines (T0211) | a refusal dialog shot by title; shared steps in `_part-over-limit-steps.sh` |
| `open-lines-over-limit.sh` | Open Lines with the dialog's default range on the same log: before T0211 opened; after it the refusal (T0211) | as `open-tail-over-limit.sh` |
| `reload-over-limit.sh` | an unedited tail whose file gained one 2 MB line, reloaded when the window gets the focus back: before T0211 the 2 MB line in the tab; after it the refusal, and the tab keeps its lines (T0211) | a file changed behind the app, and the focus handed back through Find; the Error dialog shot only when it shows |

| `official-plugins.sh` | the five official plugins loaded (the Plugins menu), yaml-json-viewer's tree of `fixtures/nested.yaml`, file-explorer, and Rust Lint's Run All Checks on `fixtures/hello.rs` (T0218) | plugins copied from a checkout outside the repository (`target/ferrispad-plugins`, a clone of fedro86/ferrispad-plugins), and a plugin setting in `SETTINGS_EXTRA` (`plugin_configs`) |
| `ltr-unchanged.sh` | `fixtures/ltr-scripts.txt`, Latin with accents, Greek, Cyrillic, CJK, symbols, tabs: as opened, the cursor in the CJK line, a selection over three lines. Shot on `master` and a branch, the pairs must be pixel-identical (T0224) | a check that a change leaves a look alone (`magick compare -metric AE` on `before/` and `after/`) |
| `rtl-override.sh` | `fixtures/rtl-override.txt`: "left ZYXW right" written with an explicit override (U+202E), then typed as it shows, and a Hebrew line with the opposite override: as opened, the cursor and a selection inside the override (T0226) | invisible control characters in a fixture |
| `rtl-code.sh` | `fixtures/rtl-code.rs`, Rust with an Arabic comment and string, and `fixtures/rtl-wrap.txt`, a long wrapped Arabic line: as opened and with a selection (T0226) | `_rtl-arabic-font.sh`: Noto Sans Arabic as the Arabic font of the run |
| `rtl-layout.sh` | `rtl-mixed.txt`, `rtl-signs.txt` and `rtl-override.txt`: the cursor and selections in lines with right-to-left text, in both reading orders (T0232) | one set of steps (`_rtl-layout-steps.sh`) for Linux and Windows |
| `reading-order.sh` | `fixtures/rtl-mixed.txt` as opened and after Ctrl + Right Shift, Format → Reading Order, another tab, back with Ctrl + Left Shift, Edit → Key Shortcuts scrolled to its end, and a narrow window (T0231) | a modifier-only shortcut (`key ctrl+Shift_R`) |
| `reading-order-split.sh` | the diff tab of `plugins/diff-demo`, as opened and after Ctrl + Right Shift (T0231) | - |
| `reading-order-restored.sh` | a saved session with one right-to-left document and one without the field (T0231) | - |
| `press-beside-a-line.sh` | `fixtures/rtl-mixed.txt`, and `fixtures/press-beside-a-line.txt` right to left: a first word selected, a press beside its line and a drag to the next line (T0243) | a drag with the mouse (`drag`) |
| `plugin-rename-taken.sh` | a file renamed in a plugin's tree to a name that is taken: before T0252 one file is left, after it a message and both files (T0252) | the tree's context menu by keys, the Rename dialog filled in, the files listed in the log |
| `plugin-rename-open-tab.sh` | a file with an unsaved letter renamed in the tree of `plugin-rename-taken.sh`, then File → Save: before T0258 the old name comes back, after it one file; then `hello.rs` renamed to `hello.py` (T0258) | a scenario that sources another for its plugin; the files listed in the log |
| `crlf-one-step.sh` | a file with Windows line endings: End, Shift+End, a letter and Enter at the end of a line, Backspace at the start of the next one; before T0278 the status bar says one column too many and then `Mixed` | - |
| `redo-after-undo.sh` | a new document: text deleted and brought back with Undo, new typing at the place of the step before, then Redo with the key and from the Edit menu; before T0248 `ald`, after it the text as typed | a menu item chosen with the arrow keys |
| `redo-in-a-field.sh` | the Find field: text typed, undone, a Backspace, then Redo; before T0264 `helXl`, after it `hell` as typed | keys in a dialog's field, the dialog shot by its title |
| `replace-all-too-large.sh` | a Replace All whose text would be 2 GB is refused, on a generated 20 MB fixture; only for `shoot.sh`: before T0249 it crashes | a regular expression typed in a dialog, then a message box found by its title |
| `replace-all-undo.sh` | a new document: Edit → Replace with Replace All, its message, then Undo twice and Redo twice; before T0249 Undo changes nothing | two fields and a button clicked in a dialog, then its message box |
| `rtl-signs.sh` | `fixtures/rtl-signs.txt`, Arabic and Hebrew lines with signs, digits and brackets between the words: selections and the cursor next to a sign (T0226) | `_rtl-vazirmatn-font.sh`: Vazirmatn as the Arabic font of the run (the machine must have it) |
| `rtl-long.sh` | `fixtures/rtl-long.txt`, one wrapped line of about 5,900 bytes with Arabic and Latin words: the cursor, a selection and typed letters in it (T0227) | `_rtl-arabic-font.sh`, a line over the limit of T0226 |
| `rtl-keys.sh` | `fixtures/rtl-mixed.txt`: Left, Right, Shift and Ctrl with the arrows through Arabic, Persian and Latin words (T0229) | keys counted from the start of a line |
| `rtl-nowrap.sh` | `fixtures/rtl-wrap.txt` with word wrap off, right to left: a line wider than the window at its start, scrolled with Shift + wheel, at its end, selected and typed in there, and back (T0230) | `_rtl-arabic-font.sh`; Shift + wheel with `xdotool`; needs a build with T0231's shortcut |
| `long-line-click.sh` | a generated JSON of one 20 KB line, word wrap off: 8 seconds after a click in the middle of its end, the window is frozen before T0237, and the cursor is there after (T0237) | a shot of a window that does not answer, so `xdotool` and `sleep` instead of `click` |
| `ltr-nowrap.sh` | `fixtures/ltr-long.txt` with word wrap off, left to right: the same steps, which must be pixel-identical to `master` (T0230) | Shift + wheel with `xdotool` |
| `bidi-controls.sh` | `fixtures/bidi-controls.txt` and `.rs`: the signs of the bidi control characters, one per line, in Arabic and Hebrew text with marks and in highlighted code, selected, and next to the cursor (T0228) | invisible control characters in a fixture |
| `bidi-controls-lines.sh` | the signs in a split view, in a wrapped line and in a line over 16 KB, which FLTK's own code draws (T0228) | `generated-bidi-long.txt`, built in the scenario; `plugins/diff-demo` with other text |
| `bidi-controls-viewer.sh` | the signs in the read-only viewer (T0228) | `generated-bidi-viewer.txt`, built in the scenario |
| `reload-failed-save.sh` | a file that grew past the editable limit while open: the refused Reload, then File → Save, which asks before it replaces the file (T0213) | a file changed on disk behind the app, a question shot only where it exists, a file's size in the log |
| `save-changed-on-disk.sh` | a file another program changes while the window keeps the focus, then File → Save: the question, Cancel, Save Anyway, and a save that asks nothing (T0236) | the file after each save in the log |
| `save-changed-while-closed.sh` | unsaved edits restored on a file that changed while FerrisPad was closed, then File → Save (T0236) | a session entry with the file's recorded state |
| `reload-failed-once.sh` | a file changed on disk that cannot be read any more: the whole screen at the third focus, with the error again or not (T0213) | a result counted in the log |
| `session-unread-edits.sh`, `session-unread-edits-many.sh` | a restored session whose unsaved edits cannot be read back, alone and with edits that come back as Untitled: the toast (T0213) | a scenario that reuses another and replaces its session |
| `session-part-other-window.sh` | `notes.log` open whole; the session another window leaves, with its tail, is written behind it, then FerrisPad is quit and started again: before T0216 the tail's tab was lost, after it both open (T0216) | an app quit and started again inside one run, session entries built in `_session-part-steps.sh` |
| `session-part-unread.sh` | the same session with a temp file that is not UTF-8: before T0216 only `notes.log` opened; after it the tail too, as it is on disk (T0216) | as `session-part-other-window.sh` |
| `session-part-undone-edit.sh` | a letter typed in the tail of `notes.log` and undone, then three restarts: before T0216 one more tail at every start; after it always two tabs (T0216) | as `session-part-other-window.sh`, restarted more than once |
| `open-whole-next-to-tail.sh` | the tail of `notes.log` open from a saved session, then the whole file opened from the command line: before T0241 only the tail's tab, after it both (T0241) | a file handed to the running window by a second launch, session entries built in `_session-part-steps.sh` |
| `mcp-show-diff-tail.sh` | the last ten lines of `notes.log` open from a saved session, the last one changed and one added by another program, then MCP's `show_diff`: before T0254 the 90 lines before the tail show as added, after it the two changes; then the tail's tab (T0254) | a call to the run's own MCP server, its answer in the log; session entries built in `_session-part-steps.sh` |
| `claude-code-edit.sh` | an edit of `notes.txt` by Claude Code, with the hooks its plugin writes: with those of version 0.4.0 nothing is shown and the tab keeps the old text; with the new ones the preview, then the new text in the tab (T0263) | a program's hooks run with an event on stdin, next to an open MCP bridge |
| `mcp-show-diff-unsaved.sh` | a line typed in `notes.txt` and not saved, the file changed by another program, then MCP's `show_diff` and `reload_file`: before T0261 the typed line is lost, after it the tab keeps it (T0261) | `_mcp-call.sh`: a call to the run's own MCP server |
| `mcp-reload-file-gone.sh` | MCP's `reload_file` for a deleted file: a message box before T0261, a notice after it (T0261) | as `mcp-show-diff-unsaved.sh`, with a shot while the call runs |
| `mcp-reload-file-gone-min.sh` | the same for a file with a long name, in the smallest window, 364 x 271: the notice whole, its name shortened (T0261) | a fixture under a long name |
| `mcp-reload-file-gone-rtl.sh` | the same for an Arabic name: the notice starts with its words, at the left (T0261) | as `mcp-reload-file-gone-min.sh`, with another name |
| `session-unread-discard.sh` | closing a tab whose unsaved edits could not be read back: the question, answered Keep Edits, then Discard Edits, with the temp files left in the log (T0213) | a session file's effect checked in the log |
| `save-to-a-fifo.sh` | File → Save when a FIFO took the file's place: refused with a message (T0213) | a special file put in place of a fixture |
| `lines-past-end.sh`, `lines-partly-past-end.sh` | Open Lines wholly and partly past the end of a 200,000-line log: the refusal with the line count, and the tab named up to the last line (T0215) | the File Too Large dialog's two fields filled in; shared steps in `_lines-past-end-steps.sh` |
| `lines-reversed.sh`, `lines-from-zero.sh` | Open Lines 10-5 and 0-5 of the same log: the refusals (T0215) | as `lines-past-end.sh` |
| `lines-with-commas.sh`, `lines-not-numbers.sh` | Open Lines 199,990-200,000 and 199.990-200.000 of the same log: the lines asked for, and the refusal (T0215) | as `lines-past-end.sh` |
| `lines-past-end-reload.sh` | the last lines of the same log open, then the log cut to 5,000 lines and the focus back: the refusal, and the tab that keeps its lines (T0215) | as `reload-over-limit.sh` |
| `arabic-rows.sh` | `fixtures/arabic-dots.txt`, whose first two lines name the dots of their letters: as opened, selected in part, and the last rows of a full window (T0234) | `_rtl-arabic-font.sh`; `ctrl+c` and `ctrl+v` to fill the window |
| `arabic-marks.sh` | `fixtures/arabic-marks.txt` and `fixtures/arabic-everyday.txt`, Arabic with vowel marks above and below the letters; then an Arabic line pasted into `fixtures/numbered-lines.txt`, whose cursor row stays in place (T0234) | text copied from one tab to another |
| `arabic-nastaliq.sh` | `arabic-dots.txt` in Noto Nastaliq Urdu, a very tall font (T0234) | another font put in `_rtl-arabic-font.sh`'s place |
| `fallback-fonts.sh` | `fixtures/fallback-fonts.txt`, Chinese, Japanese, Korean, Hindi, Thai, emoji and Hebrew: alone, which must be pixel-identical to the build before, then in a second tab under Arabic lines, then the first tab again (T0234) | two tabs, one of which must not change |
| `arabic-diff.sh` | a diff tab with Arabic letters on its right side only: the rows of the two sides stay level (T0234) | a small plugin that opens a diff, `plugins/arabic-diff-demo` |
| `notice-time.sh` | a second notice and a second "All checks passed" bar 3 s after the first ones, shot 3 s later, then when their time is over (T0268) | a shot at a set time after an action; a plugin's shortcut |
| `git-diff-revert-tail.sh` | the published Git Diff plugin in a real git repository, with the last ten lines of `notes.log` open and one changed: Show Git Diff, Revert to HEAD, File → Save. Before T0262 the tab gets the whole file and the save writes its first lines twice; after it the tab is as at HEAD (T0262) | a repository made in `$work/files`, an official plugin from `tests/fixtures/` or `GIT_DIFF_PLUGIN`, the file's line count and `git diff` in the log |
| `git-diff-revert-tail-refused.sh` | the same, with the file's first line changed too: nothing changes, and a message (T0262) | as `git-diff-revert-tail.sh` |
| `git-diff-revert-tail-narrow.sh` | the refusal in the smallest window, 316x400: the message shows whole (T0262) | as `git-diff-revert-tail.sh` |
| `git-diff-revert-other-tab.sh` | the published Git Diff plugin, in tabs, with two changed files: the diff of `notes.txt`, the tab of `todo.md`, the diff's tab, Revert to HEAD, a letter typed, then both tabs. Before T0274 `todo.md` is reverted; after it `notes.txt` is, in front, and the letter is in it (T0274) | a repository whose HEAD has the fixtures without their last line; `focus_main` after a dialog, as a window manager does |
| `git-diff-revert-closed.sh` | the same with the tab of `notes.txt` closed, in the smallest window: a notice says why nothing changed (T0274) | as `git-diff-revert-other-tab.sh` |
| `save-hook-tail.sh` | a plugin whose `on_document_save` returns the whole file, with the last ten lines of `notes.log` open and one changed: File → Save. Before T0267 the file has its first lines twice and nothing is said; after it the file has the tab's text, and a notice (T0267) | the plugin `plugins/save-hook-demo`, the file's line count in the log |
| `save-hook-tail-narrow.sh` | the same in the smallest window, 316x400: the notice shows whole (T0267) | as `save-hook-tail.sh` |
| `go-to-the-last-line.sh` | a click on a diagnostic of line 3 in `fixtures/last-line.txt`, which has no newline at its end: the cursor and the status bar are on line 3; before T0272 on line 2 (T0272) | a click on a row of the diagnostics panel |
| `save-hooks.sh` | three plugins with an `on_document_save`, two that add a line and one between them that fails, and `notes.txt` with a line changed: File → Save. Before T0271 the file has one added line and nothing is said; after it both, and the failure is shown (T0271) | several plugins, `plugins/save-hooks/`, the file after the save in the log |
| `save-hooks-narrow.sh` | the same in the smallest window, 316x400: the message shows whole (T0271) | as `save-hooks.sh` |

Since T0229 Left and Right go by the screen in right-to-left lines. The older
`rtl-*` scenarios count presses of Right in the file's order, so they stop at
other places there now than on the pages of T0222 to T0227.

Scenarios in `windows/` run in the Windows test VM, not with `shoot.sh`:
`.claude/skills/winvm/winvm.sh scenario <scenario.sh> <outdir> --app <FerrisPad.exe>`
(the helpers are in the winvm skill's *GUI* section).

| Scenario | Shows | Model for |
|---|---|---|
| `windows/single-instance.sh` | FerrisPad chosen as the `.txt` handler in the "Select an app" dialog, a.txt from Explorer, minimized, b.txt from Explorer, c.txt typed into cmd, with the window list after each step (T0136, #276) | a Windows scenario: the default-app choice made through the system dialog, Explorer opens, a cmd window given the keyboard with `focus` and driven by keys |
| `windows/store-screenshots.sh` | the Microsoft Store screenshots: the whole 1920x1080 screen with FerrisPad centred on the Bloom wallpaper, the welcome file, Rust highlighting, the tab bar with groups (T0184; `assets/screenshots/store/README.md`) | a Windows scenario that sets up the desktop (`store-desktop.ps1`, run with `launch`: resolution, wallpaper, light/dark, no icons, no pointer) and starts the app from its own `settings.json` and session per shot; needs `WINVM_SCREEN=1920x1080` |
| `windows/save-as-name.sh` | Save As in the native dialog: the preset `Untitled.txt` (shown as `Untitled`, Explorer hides the extension), Notepad's "Text Documents (*.txt)" and "All Files (*.*)" filters, then six saves listed over SSH: `Untitled.txt`, `notes` → `notes.txt`, `Makefile` with All Files, a quoted name, `a.rs`, and the question before `.txt` replaces an existing file; FerrisPad narrow and maximized (T0202) | a file dialog driven by keys (`alt+t`, `F4` for its filter list), results read back with `run 'dir /b …'`, the pointer parked on the screen's edge |
| `windows/rtl-layout.sh` | the same steps as `rtl-layout.sh`, on Windows, with `FONT` and `THEME` (T0232) | `_rtl-helpers.sh`: the app started on fixtures, and keys and clicks sent in the desktop session (`press`), with a held key's repeats and the right-hand Shift |
| `windows/reading-order-keys.sh` | Ctrl + Right Shift and Ctrl + Left Shift, quick, held, with a click or the wheel in between, with both Shifts (T0232) | - |
| `windows/task-manager-keys.sh` | Ctrl + Shift + Esc, and a Ctrl + Shift + key that another program registered, with either Shift: the reading order stays (T0257) | a second program with a registered key; Task Manager closed from outside |
| `windows/rtl-click.sh` | clicks between letters, an `x` typed there, the saved bytes (T0232) | - |
| `windows/rtl-allah.sh` | the cursor inside the word "الله", one ligature in Courier New (T0232) | - |
| `windows/bidi-signs.sh` | the signs of the bidi control characters (T0228), and their names in a line over 16 KB (T0232) | - |
| `windows/ltr-unchanged.sh` | the same steps as `ltr-unchanged.sh`, on Windows (T0232) | - |
| `windows/save-as-replace.sh` | Save As in the native Windows dialog onto `a.rs` (the name as typed) and `notes.txt` (`.txt` added), both there: a question, or the file already replaced, and what each holds (T0251) | reading a file back while a question is up |

Commit a ticket's scenario with its PR. The next change to that UI can
then be compared against it.
