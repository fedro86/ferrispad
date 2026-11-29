---
id: T0144
title: settings.json is replaced by the defaults only when it is missing, never after another read error
status: done            # todo | review | done
created: 2026-11-29
severity: moderate
area: robustness
release: 0.9.11
depends-on: []
issue: 288
---

## Goal

`AppSettings::load_from` (`src/app/domain/settings.rs` ~663) handles every
read error the same way. Its comment says "File doesn't exist, use
defaults", but the code matches `Err(_)`: it builds the defaults **and
writes them over `settings.json`**. So any read failure other than "not
found" destroys the user's settings: invalid UTF-8 in the file
(`read_to_string` returns `InvalidData`), a permission error, an I/O error,
or the path being a directory. A file that *parses* badly is already
handled carefully: it is salvaged key by key (T0100) and never written.

Since T0135, launches that hand files to a running window (T0134) read
`settings.json` too, so this path runs more often. Found by ferrispad-90
while reviewing T0135 (#285).

## In scope

- `load_from` writes the defaults only on `io::ErrorKind::NotFound`. Any
  other read error returns the defaults **for this run only**, logs the
  error with the path, and leaves the file untouched.
- Invalid UTF-8: read the bytes and decode lossily (or return the
  defaults without writing). Either way the original file is never
  overwritten on load. Say in the ticket which one, and why.
- The later saves (the Settings dialog's Save, and session or geometry
  writes that save settings) keep working as today. Check whether one of
  them would then overwrite the unreadable file with the run's defaults
  on exit. If so, it must not: an unreadable file stays unreadable until
  the user saves settings explicitly. Document what happens.

## Out of scope

- The salvage of a file that does not parse (T0100), which is unchanged.
- Settings migration or versioning.

## What was done

- **`AppSettings::load_from`** (`src/app/domain/settings.rs`) reads the
  file's bytes:
  - **missing** (`NotFound`): the defaults, written there, as before;
  - **valid UTF-8:** parsed as before, with the T0100 salvage for a file
    that does not parse;
  - **not UTF-8:** decoded lossily, each invalid sequence replaced by
    U+FFFD, then parsed, and logged;
  - **any other read error** (no permission, a directory, an I/O error):
    the defaults for this run only, logged with the path and the error.
  In the last two cases nothing is written, and `file_state` records it
  (`Lossy`, `Unreadable`).
- **Why lossy decoding.** One bad byte, usually in a single string, must
  not cost every other setting. The lossy read keeps all of them, and the
  file stays untouched. The run uses U+FFFD where the byte was; returning
  the defaults instead would lose the user's whole configuration for the
  run, with nothing gained.
- **`file_state: FileState`** is a new field, `#[serde(skip)]`, so it is
  never written. It holds `Ok`, `Lossy` or `Unreadable`, the reason this
  run's settings may or may not be written back. (A first version had a
  single `file_unreadable` flag; see *Review* below.)
- **Saves after such a load.** All the settings saves were checked:
  - **The close-time geometry save** (`save_window_geometry_to`) already
    re-reads the file and writes nothing when the read fails: no change,
    now covered by a test.
  - **Saves nobody asked for** now go through `save_automatic`, which
    writes only for `Ok`. These are the time of
    the startup update check (`dispatch.rs`, twice), the time of a manual
    update check (`update.rs`), and the time of the plugin update check
    (`plugin.rs`). Without this, the startup update check, on by default,
    wrote the run's defaults over a file it could not read, for example a
    `0000` file in a writable folder: `write_atomic` renames over it.
  - **Saves from a user action** (`save()`): the Settings dialog's Save,
    the theme manager, a font or size change, a menu toggle, a plugin or
    shortcut change, "Skip this version".
    - **`Ok`:** they write, as before.
    - **`Lossy`:** they write too. The settings in memory are the user's
      own, so only the damaged value changes, to U+FFFD.
    - **`Unreadable`:** the settings in memory are the defaults, so an
      incremental save would write defaults plus one change over the real
      file. They write nothing, and the change holds for this session
      only.
    - **The Settings dialog's Save** (`save_from_dialog`): after an
      unreadable read the dialog shows defaults, not the user's settings,
      so it asks first, with the themed choice "Replace settings.json?".
      The question names the read error and the consequence ("your
      earlier settings in that file are lost").
      - **"Keep for this session"** is the default button, and Escape:
        nothing is written, the change holds in memory, the state stays
        `Unreadable`, and later incremental saves stay skipped.
      - **"Replace file":** the shown settings are written, the file is
        made `0600` so the next run can read it (the atomic write keeps
        the old mode, which may be `0000`), and the state becomes `Ok`.
      - For `Ok` and `Lossy` it writes as before; a lossy file becomes
        `Ok` once written back.
    - **The Settings dialog itself**, in the `Unreadable` state, shows a
      one-line notice at its top, in the theme's error colour: "settings.json
      could not be read: these settings start from the defaults."
  - **A one-time notice** for `Unreadable`: a warning toast at startup
    (4 s, not a modal) says "settings.json could not be read: changes
    are kept for this session only".
- **User-visible changes:**
  - a damaged byte no longer resets the settings;
  - after a lossy read, a save writes U+FFFD where the bad bytes were, so
    only that one value changes;
  - an unreadable file is never written, except by the Settings dialog's
    Save after the user confirms "Replace file"; the toast and the
    dialog's notice say so;
  - after a lossy read, the dialog shows the damaged value with U+FFFD
    (`�`): a font name `Mono\xFF` shows as `Mono�` in the Font field.
- **Tests** (`tests/settings_persistence.rs`):
  - `settings_load_keeps_a_file_with_invalid_utf8`: the file's bytes
    are unchanged and its settings are read (`font_size` 21, word wrap
    off, `Mono\u{FFFD}`).
  - `settings_load_keeps_a_file_it_may_not_read` (Unix, skipped as
    root): a `0000` file is unchanged after a load and an automatic save.
  - `settings_load_keeps_an_unreadable_path`: a directory at the path.
  - `settings_load_writes_defaults_when_missing`: unchanged behaviour.
  - `settings_load_unreadable_file_is_not_saved_over_automatically`
    (lossy): neither an automatic save nor the geometry save writes; a
    user-action save does, with only the damaged value changed, and the
    file is then readable.
  - `settings_load_unreadable_file_takes_only_the_dialog_save`: after an
    unreadable load, an incremental user-action save writes nothing; the
    dialog's save writes nothing on Keep, and writes on Replace.
  - `settings_dialog_save_keeps_an_unreadable_file_on_keep` (Unix, skipped
    as root): a `0000` file, the dialog's save answered Keep. The file is
    byte for byte the same, the question carried the error, and a later
    incremental save stays skipped.
  - `settings_dialog_save_replace_leaves_a_readable_file` (Unix, skipped
    as root): answered Replace, the next `load_from` is `Ok` with the
    shown settings.
  - The `0000` test also makes an incremental user-action save (a font
    size), and the file is unchanged.
- **In the real app:** the scenario `docs/pr/scenarios/settings-invalid-utf8.sh`
  puts one `0xFF` byte into the run's `settings.json`.
  - On master the run shows the defaults (light, a small window), and
    the log says "rewritten (the 0xFF byte is gone)".
  - On the branch the run keeps its settings (dark, its window size),
    and the log says "the 0xFF byte is still there".
- **In the real app, unreadable:** the scenario
  `docs/pr/scenarios/settings-unreadable.sh` makes `settings.json` `0000`,
  then starts a second FerrisPad with `--new-window`.
  - On master the second instance replaces the file ("settings.json:
    replaced").
  - On the branch it shows the warning toast, logs "cannot read …:
    Permission denied", and the file is unchanged.
  - The scenario then opens the second instance's Settings dialog (the
    notice shows on the branch), presses Save, answers the confirm with
    Escape (Keep), and quits with Ctrl+Q, so the close-time saves run too.
    Master: no confirm, "settings.json: replaced". Branch: "confirm:
    answered Keep for this session", "settings.json: unchanged".

### The user's test, and ferrispad-90's re-review

The user's test of #289 found a real gap:
1. dark theme saved;
2. `chmod 000`;
3. start, where the toast shows;
4. change the font in the Settings dialog and Save;
5. quit, `chmod 644`, start.

The file then held the defaults plus Courier 18, and the dark theme was
gone. The dialog built `FileState::Ok`, so its Save wrote the run's
defaults over the real file, and the atomic write kept mode `000`, so
the file still looked untouched. The orchestrator: "the Settings
dialog's Save always writes" was its call from the round before, and
wrong for `Unreadable`. Hence the confirm, the notice, the `0600` and
the tests above.

Red first, on ef78da7 with the two new tests
(`T0144.saved/red2-run.txt`):

```
test settings_dialog_save_replace_leaves_a_readable_file ... FAILED
test settings_dialog_save_keeps_an_unreadable_file_on_keep ... FAILED
assertion `left == right` failed: not readable next run
assertion `left == right` failed: the file was replaced
test result: FAILED. 0 passed; 2 failed
```

`master` (T0135) was then merged in (bf8f7e3), so the screenshots line
up with the Settings dialog's "Opening Files" section.

### Review (ferrispad-90, changes requested)

The first version counted any user-action save as explicit. That is
right after a lossy read, where the settings in memory are the user's
own. It is wrong after an unreadable read, where they are pure
defaults: every incremental save would have written defaults plus one
change over the real file, and `write_atomic`'s rename replaces even a
`0000` file. These saves are the current-line toggle, the font and its
size, the shortcut dialog, the theme manager, the plugin toggles and
approvals, and "Skip this version". The flag became the `FileState`
reason above, with the toast and the incremental-save test.

### Red run (before the fix)

`cargo test --test settings_persistence settings_load` on master
(a088771), saved in `~/Code/personal/ferrispad-wt/T0144.saved/red-run.txt`:

```
test settings_load_keeps_an_unreadable_path ... ok
test settings_load_writes_defaults_when_missing ... ok
test settings_load_keeps_a_file_it_may_not_read ... FAILED
test settings_load_keeps_a_file_with_invalid_utf8 ... FAILED
assertion `left == right` failed: the file was replaced
assertion `left == right` failed: the file was rewritten
  (left: the pretty-printed defaults; right: the original bytes)
test result: FAILED. 2 passed; 2 failed
```

The directory case passed on master too: the atomic rename onto a
directory fails, so nothing was destroyed there.

## How to test

### Regression test

```bash
nix develop -c cargo test settings_load
```

- `settings_load_keeps_a_file_with_invalid_utf8`: write a `settings.json`
  with a valid JSON object and one invalid UTF-8 byte in a string, then
  call `load_from`. Before the fix the file's bytes have been replaced by
  the defaults (red). After it they are unchanged.
- `settings_load_keeps_an_unreadable_path`: the path is a directory. Load
  returns the defaults, and the directory is still there, with nothing
  written.
- `settings_load_writes_defaults_when_missing`: the old behaviour for a
  missing file is kept.
- On Unix, a `0000` file is skipped when the tests run as root, since
  root can read it.

### Manual check

1. With a throwaway config, put an invalid byte in `settings.json`
   (`printf '\xff' >> settings.json` inside a string value), and note its
   checksum.
2. `cargo run`, then quit. Expected: FerrisPad starts with defaults, logs
   the read error, and the file's checksum is unchanged. Before: the file
   is rewritten with the defaults.

## Acceptance criteria

- [x] No read error other than NotFound ever writes `settings.json`
      during load.
- [x] No automatic save writes it after such a load.
- [x] Regression tests added and green; the invalid-UTF-8 one failed
      before the fix.
- [x] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `src/app/domain/settings.rs`: `load_from`, `file_unreadable`,
  `save_automatic`/`save_automatic_to`.
- `src/dispatch.rs`, `src/app/controllers/plugin.rs`,
  `src/ui/dialogs/update.rs`: the check times saved with
  `save_automatic`.
- `src/ui/dialogs/settings_dialog.rs`: the dialog's save clears the flag.
- `tests/settings_persistence.rs`: the tests.
- `docs/pr/scenarios/settings-invalid-utf8.sh` and the scenario README.

## Notes

- Origin: ferrispad-90's review of T0135 (#285), 2026-11-29.

## User verification

ferrispad-90 approved c2b432e. The user repeated the test: dark theme
saved, settings.json made unreadable, the Settings dialog's notice and
its "Replace settings.json?" question answered with Keep, then the
file's permissions restored and the dark theme back. "ok 289"
(2026-11-30).
