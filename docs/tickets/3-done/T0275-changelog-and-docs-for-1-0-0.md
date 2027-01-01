---
id: T0275
title: The changelog, the README and the guides say what 1.0.0 brings
status: done
created: 2027-01-01
severity: ~
area: process
release: 1.0.0
depends-on: []
issue: 569
---

## Goal

`CHANGELOG.md`'s *Unreleased* section has the changes of the first weeks only. Most PRs of
1.0.0 left their text on their own page, in `docs/pr/1.0.0/`. The release notes of the release
candidate and of 1.0.0 come from that file, so it has to be complete and readable before the tag.

## In scope

- `CHANGELOG.md`, *Unreleased*: every change since 0.9.11 that a user can notice has its entry,
  under Added, Changed or Fixed, in plain words and in the form of the entries before it. An
  opening paragraph says what the release is about. One subject is one entry, also when
  several PRs made it (right-to-left text, the status bar, parts of large files).
- The README names what is new for a user and says nothing that is not true any more.
- The guides in `docs/guides/` are right for 1.0.0: the fork of FLTK's crate, the
  platforms, the commands.
- A list in this ticket: each PR of 1.0.0, and its entry or the reason it has none.

## Out of scope

- The version, the date and the tag.
- `SECURITY.md`, the wiki, the website, the plugins' own repositories.
- Any change of the program.

## How to test

1. `git log 0.9.11..origin/master --oneline`: each line with a PR number is in the ticket's list.
   The check is a command in the ticket that prints the numbers that are missing: none.
2. Read *Unreleased* from top to bottom without the PR pages: it can be understood.
3. Each shortcut, menu name and number named in an entry is found in the code
   (the ticket says where), or was seen in the app.

## Acceptance criteria

- [x] No PR since 0.9.11 is missing from the list.
- [x] No entry says more than the code does, and the known limits that a user meets are named.
- [x] README and guides agree with the code and with the changelog.
- [x] `scripts/gates.sh` green, zero warnings; CI green on every platform.

## Affected files

- `CHANGELOG.md`, `README.md`, `docs/guides/*.md`

## Notes

- `release.yml` takes the release notes from the section whose title is the tag's version.

## What was done

**`CHANGELOG.md`, *Unreleased*.** Two opening paragraphs and 37 entries: 7 under Added, 8 under
Changed, 22 under Fixed. The 10 entries that were there are kept, joined or corrected:

- "Open Tail and Open Lines" and "Saving Part of a Large File" are one entry now, "Parts of
  Large Files". It no longer says that Open Lines past the end opens an empty part, since T0215
  refuses such lines.
- It no longer says that a whole file that is not UTF-8 is refused: T0221 opens it.
- "Session Restore of Large Files" became "Session Restore", with T0213, T0216 and T0253.

The second opening paragraph is a warning. The restart that installs 1.0.0 is done by the version
that the user has, when that is 0.9.11 or earlier, without the question of T0260, and on Linux it starts the old version again.
T0260's page says the first; its ticket has the second.

No entry claims that the right-to-left look was checked on a real Mac.

**`README.md`.** A section "New in 1.0.0"; the ARM64 Windows download; the keys and the signs of
right-to-left text; CMake and a compiler among the prerequisites; the plugin folder on macOS and
Windows; two more known limits; the source tree and its size (136 files, 92,315 lines; it said 101
and 43,600).

**`docs/guides/`.**

- `BUILD_GUIDE.md`: the path of the build script; CMake; what the fork of FLTK's crate changes
  today (also Undo and long lines); ARM64 in the signing tables. An invented example of a workflow,
  with tags `v*` that this project does not use, gave way to a table of the real ones. The tag in
  the fork's recipe, `1.5.24-ferrispad.46`, is the one that `Cargo.toml` pins.
- `RELEASE_PROCESS.md`: Windows on ARM64, the full list of files, and how *Unreleased* becomes the
  section that `release.yml` reads. A release candidate needs a section of its own.
- `WINDOWS_CROSS_COMPILE.md`: what a cross-built file lacks; the same invented workflow is gone.

The `apt-get` lists of the README and of `BUILD_GUIDE.md` are the same, as `build-deps-check.yml`
asks.

### Each PR and its entry

This prints the numbers of the PRs since 0.9.11 that the list does not have. It printed nothing
with `origin/master` at `6de6cb71` (93 PRs). After this PR lands, it prints this PR's own number.

```bash
comm -23 <(git log 0.9.11..origin/master --format=%s | grep -oE '\(#[0-9]+\)$' | tr -d '()#' | sort) \
         <(grep -ohE '^\| #[0-9]+' docs/tickets/*/T0275-*.md | grep -oE '[0-9]+' | sort)
```

| PR | Ticket | Entry, or why it has none |
|---|---|---|
| #372 | T0182 | none: the FlatPark files of 0.9.11 |
| #375 | T0183 | none: a document (the privacy policy) |
| #377 | T0185 | none: a record, the app did not change |
| #379 | T0186 | Changed, Plugin Update Check |
| #380 | T0184 | none: pictures for the Store listing |
| #383 | several | none: ticket records |
| #384 | T0188 | none: files moved in the repository |
| #385 | T0187 | Added, Windows on ARM |
| #387 | T0189 | none: a document (`SECURITY.md`) |
| #389 | T0190 | Changed, Dependency Updates |
| #391 | T0191 | none: a check in the release workflow |
| #393 | T0165 | Fixed, File Names with "@" |
| #395 | T0192 | none: a record of a check |
| #397 | T0193 | none: the same DPI mode as before, now declared in the file |
| #400 | T0194 | none: development tools |
| #401 | T0195 | none: development tools |
| #403 | T0196 | none: development tools |
| #406 | T0197 | none: development documents |
| #407 | T0198 | none: development documents |
| #409 | T0199 | none: development tools |
| #411 | T0200 | none: development tools |
| #413 | T0201 | none: development tools |
| #415 | T0202 | Changed, Save As |
| #418 | T0203 | none: planning records |
| #419 | T0204 | none: development tools |
| #422 | T0205 | Fixed, Files with NUL Bytes |
| #424 | T0206 | Fixed, UTF-8 Byte Order Mark |
| #426 | T0207 | Fixed, Large Files with Accented Letters or Emoji |
| #428 | T0208 | Fixed, Parts of Large Files |
| #430 | T0209 | Fixed, Parts of Large Files |
| #438 | T0210 | Fixed, Files with Bytes That Cannot Be Read; the viewer's Open is in Changed, Read-Only Viewer |
| #439 | T0212 | Fixed, Popups |
| #441 | T0211 | Fixed, Session Restore |
| #444 | T0217 | Changed, Dependency Updates |
| #445 | T0218 | Changed, Plugins, and Dependency Updates |
| #448 | T0219 | Added, Zoom, and Status Bar |
| #450 | T0222 | none: a study |
| #452 | T0220 | Added, Line Endings, and Status Bar |
| #455 | T0221 | Added, File Encodings, and Status Bar |
| #456 | T0224 | none: a study |
| #467 | T0225 | Changed, Building From Source |
| #468 | T0223 | Added, Status Bar (characters, not bytes) |
| #469 | T0213 | Fixed, Files That Cannot Be Reloaded, and Session Restore; Changed, Save Asks Before It Replaces Another Program's Change |
| #470 | T0214 | Changed, Read-Only Viewer; Fixed, Popups |
| #474 | T0226 | Added, Right-to-Left Text |
| #475 | T0216 | Fixed, Session Restore |
| #476 | T0215 | Fixed, Parts of Large Files |
| #479 | T0231 | Added, Right-to-Left Text, and Status Bar |
| #480 | T0227 | Added, Right-to-Left Text (its limit of 16,384 bytes) |
| #483 | T0230 | Added, Right-to-Left Text |
| #484 | T0229 | Added, Right-to-Left Text |
| #487 | T0234 | Added, Right-to-Left Text |
| #488 | T0228 | Added, Signs for Hidden Direction Characters |
| #491 | T0240 | Changed, Read-Only Viewer |
| #492 | T0238 | Fixed, Split Views and Diffs; Changed, Plugins (`read_only`) |
| #495 | T0239 | Fixed, Your Place in the Text |
| #497 | T0236 | Changed, Save Asks Before It Replaces Another Program's Change, and Plugins (`write_file`) |
| #498 | T0243 | none: the defect came with #474 and was in no release |
| #502 | T0241 | Fixed, Parts of Large Files |
| #503 | T0247 | Fixed, Split Views and Diffs |
| #505 | T0242 | Fixed, Undo and Redo |
| #508 | T0246 | Fixed, Your Place in the Text |
| #509 | T0235 | none: tests only |
| #510 | T0237 | Fixed, Very Long Lines |
| #513 | T0244 | Changed, Read-Only Viewer |
| #514 | T0232 | Added, Right-to-Left Text (the cursor, and the limit on Windows) |
| #517 | T0252 | Fixed, Renaming in the File Explorer; `rename` is in Changed, Plugins |
| #518 | T0248 | Fixed, Undo and Redo |
| #520 | T0250 | Changed, Commands With a Split View or Diff in Front |
| #522 | T0251 | Changed, Save As |
| #524 | T0253 | Fixed, Session Restore |
| #527 | T0255 | Fixed, Split Views and Diffs |
| #528 | T0249 | Fixed, Undo and Redo, and Replace All |
| #530 | T0254 | Fixed, AI Agents (MCP) |
| #534 | T0260 | Fixed, Restart After an Update, and the second opening paragraph |
| #535 | T0245 | Changed, Read-Only Viewer |
| #537 | T0256 | none of its own: tests only. Fixed, Undo and Redo, says that no text stays selected |
| #539 | T0258 | Fixed, Renaming in the File Explorer |
| #540 | T0264 | Fixed, Undo and Redo |
| #542 | T0261 | Fixed, AI Agents (MCP) |
| #544 | T0259 | Changed, Commands With a Split View or Diff in Front |
| #546 | T0262 | Fixed, Plugins and Parts of Files; `api:part_of` is in Changed, Plugins |
| #548 | T0263 | Fixed, AI Agents (MCP) |
| #550 | T0257 | none: the keys are new in 1.0.0, so the defect was in no release |
| #554 | T0268 | Fixed, Notices |
| #556 | T0269 | Fixed, Split Views and Diffs |
| #557 | T0267 | Fixed, Plugins and Parts of Files |
| #558 | T0266 | Changed, Commands With a Split View or Diff in Front |
| #560 | T0270 | Fixed, Split Views and Diffs |
| #562 | T0271 | Fixed, Several Plugins at a Save, and Notices |
| #564 | T0272 | Fixed, Going to the Last Line |
| #567 | T0274 | Fixed, Accept in a Plugin's View. The keyboard after a dialog has no entry: with a window manager the window gets it back anyway |
| #568 | T0273 | Fixed, Split Views and Diffs |

### Where the shortcuts, names and numbers are

| In the entries | In the code |
|---|---|
| Ctrl + Right Shift, Ctrl + Left Shift, Format → Reading Order | `src/ui/menu.rs`, `FIXED_SHORTCUTS`; names in `src/app/domain/reading_order.rs` |
| Ctrl+=, Ctrl+-, Ctrl+0, View → Zoom | `src/ui/menu.rs`, `BUILTIN_SHORTCUTS`, and `RESERVED_SHORTCUTS` for plugins |
| zoom 10%, 10% to 500%, font size 6 to 96 | `src/app/domain/zoom.rs`; `FONT_SIZE_RANGE` in `src/app/domain/settings.rs` |
| the order of the status bar, the last left out first | `src/ui/status_bar.rs`, `StatusInfo::segments` |
| Windows (CRLF), Unix (LF), Macintosh (CR), Mixed | `src/app/services/line_endings.rs` |
| the ten encodings, UTF-8 with a byte order mark, the refused character | `src/app/services/encoding.rs` |
| File → Reopen with Encoding, File → Save with Encoding, Format → Line Endings | `src/ui/menu.rs`, the three `*_path` functions |
| 16,384 bytes | the fork, `BIDI_MAX_LINE` in `Fl_Text_Display_bidi.cxx` |
| 43,680 characters on Windows | the fork, `Fl_GDI_Graphics_Driver_font.cxx`; measured in T0232 |
| 200 KB, a line that is slow to draw | measured in T0237, not in the code |
| Session Restore off, word wrap on, 50 MB, 150 MB | the defaults in `src/app/domain/settings.rs` |
| 4 MiB | `COMPARE_LIMIT` in `src/app/services/disk_state.rs` |
| 100 MB, 1.9 GB | `ChangeLimits` in `src/app/infrastructure/buffer.rs` |
| commas in line numbers | `src/ui/dialogs/large_file.rs` |
| Text Documents (*.txt), All Files (*.*) | `src/ui/file_dialogs.rs`, `WINDOWS_SAVE_FILTERS` |
| Page Up, Page Down, Ctrl+Home, Ctrl+End, Open (editable) | `src/ui/dialogs/readonly_viewer.rs` |
| Find, Replace, Go To Line, Line Endings not available | `src/dispatch.rs`, `handle_find` |
| `show_diff`, `reload_file`, `goto_line` | `src/app/mcp/tools.rs` |
| Lua 5.4.9, the crates | `THIRD-PARTY-NOTICES.md`, `Cargo.lock` |

`scripts/gates.sh` on the first commit: 1672 tests passed, 0 failed, zero warnings. Draft PR #570.

### After the review of #570

Each point was checked against the code before the text was changed.

- **Not true, corrected:** the update warning is for 0.9.11 and earlier, not for a release
  candidate, and says what to do after "Update Failed"; the README counts six more encodings
  (`TextEncoding::ALL` has ten); Save keeps the encoding that the status bar shows, and the entry
  about bytes that cannot be read is for files of any size; the Claude Code plugin often showed
  nothing before 0.9.11 too (two of T0263's four causes are older).
- **Added:** the edits before a change over 100 MB; Undo and a reload; Save As of a part; the
  plugin functions `rename` and `part_of`.
- **Easier to read:** the right-to-left entry has sub-points, and seven sentences are reworded.
- **Guides:** the signing commands have the names of the release files, in `RELEASE_PROCESS.md` too.
- **Worded in another way than proposed:** "Update Failed" is not tied to Linux, because the
  download can fail, or the program's folder refuse the new file, on every system. And "in 0.9.11
  never" could be read as "never showed nothing".

### Not checked

- The entries were checked against the code, the tickets and the pages. The app was not run again
  for this ticket.
- The Windows and macOS steps of the README and the guides were read, not run.

## Approved (2027-01-02)

The user approved the PR and its merge.
