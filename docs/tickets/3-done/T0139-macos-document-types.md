---
id: T0139
title: The released macOS app declares the file types it opens, from one Info.plist template
status: done            # todo | review | done
created: 2026-11-29
severity: ~
area: process
release: 0.9.11
depends-on: [T0137]
issue: 280
---

## Goal

The `.app` that CI ships builds its `Info.plist` inline in
`.github/workflows/release.yml` (step "Create .app bundle"), and that plist
has **no `CFBundleDocumentTypes`**. So Finder offers FerrisPad in
"Open With" for no file type unless the user picks "All Applications",
and the Dock icon probably refuses dropped files. The local packaging
script `scripts/build-releases.sh` builds its own, different plist, which
does declare text types (txt, md, rs, toml, yml, yaml, `public.text`,
`public.plain-text`). The two copies have drifted. T0137 makes the running
app handle the open-document events; this ticket makes macOS send them.

## In scope

- **One template**: a committed `packaging/macos/Info.plist.in` with
  placeholders for the executable name and version, used by both
  `release.yml` and `build-releases.sh`, which fill it the same way. The
  inline heredocs are removed.
- **Document types**: `CFBundleDocumentTypes` with role `Editor`,
  `LSHandlerRank` `Alternate` (FerrisPad is offered, never forced on
  the user as the default), `LSItemContentTypes` `public.text`,
  `public.plain-text`, `public.source-code`, `public.script`,
  `public.shell-script`, `public.json`, `public.xml`, `public.yaml`,
  `net.daringfireball.markdown`, plus extensions for the languages FerrisPad
  highlights that have no system UTI (for example `toml`, `rs`, `ps1`,
  `lua`), under one "Text Document" entry.
- **A test** in `tests/` that renders the template the way the scripts do
  (no macOS needed), parses it with the `plist` crate (already in the tree
  through syntect), and checks: the executable, identifier, version
  substitution, `CFBundleDocumentTypes` present, rank `Alternate`, and the
  extensions list containing every extension of the bundled extra
  syntaxes (`assets/syntaxes/`).
- **Check the CI change without a tag**: run the template step of the
  workflow locally (or a `workflow_dispatch` dry run on a branch, if one
  exists) and `plutil -lint` it in the macOS CI job.

## Out of scope

- Making FerrisPad the default app for any type (`Owner` rank).
- A Uniform Type Identifier of our own (`UTExportedTypeDeclarations`).
- Windows file associations and the Linux `.desktop` `MimeType=` list
  (the latter was noted in T0132).

## How to test

### Tests

```bash
nix develop -c cargo test info_plist
```

- Before: the test cannot find the template (red). After: it passes, and
  removing `CFBundleDocumentTypes` from the template makes it fail.

### Manual check (pending the user, on a Mac)

1. Build the `.app` on a Mac with `./scripts/build-releases.sh`, option 3.
   CI builds no `.app` for a branch: `release.yml` runs only on a tag.
   Both paths fill the same template.
2. Right-click a `.md` file → Open With: FerrisPad is listed without "All
   Applications". Before: it is not.
3. Drag a `.txt` onto the FerrisPad Dock icon: the icon accepts it and the
   file opens (with T0137). Before: the drop is refused.
4. A file type that already has a default app (for example `.txt` →
   TextEdit) keeps its default.

## Acceptance criteria

- [ ] `release.yml` and `build-releases.sh` fill one committed template;
      no inline plist is left.
- [ ] The shipped plist declares the document types with rank `Alternate`.
- [ ] The test guards the template and the bundled syntaxes' extensions.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `packaging/macos/Info.plist.in` (new).
- `.github/workflows/release.yml`: the "Create .app bundle" step.
- `scripts/build-releases.sh`: the macOS bundle part.
- `tests/`: the plist test.

## Notes

- Origin: T0137 (PR #279) found that the `.app` declares no document
  types, so the open-document handler it adds is reached only through
  "All Applications".
- Part of #268.

## What was done

Branched from `ticket/T0137` (it depends on T0137, PR #279), and brought
up to T0137's review fixes. Master is merged in once #279 lands.

### One template, one way to fill it

- **`packaging/macos/Info.plist.in`** (new): the app's whole
  `Info.plist`, with `@EXECUTABLE@` (name and executable) and `@VERSION@`
  (both version keys). The identifier, package type, icon and
  `NSHighResolutionCapable` are the same as before in both paths.
- **`packaging/macos/render-info-plist.sh <executable> <version> <out>`**
  (new) fills it with `sed`. It refuses an executable name or version
  outside `[A-Za-z0-9._-]` / `[A-Za-z0-9.+-]`, because the values land in
  XML and in a sed expression, and it fails if any `@…@` placeholder is
  left.
- **`release.yml`** ("Create .app bundle") and
  **`scripts/build-releases.sh`** (macOS bundle) call the script. Their
  inline heredocs are gone. `release.yml` then runs `plutil -lint` on the
  result; `build-releases.sh` does when `plutil` exists.
- **`macos-gates.yml`**: the macOS job that runs on every PR to master now
  also renders the template and runs `plutil -lint`. So macOS's own parser
  checks it without a tag.

### The document types

Two `CFBundleDocumentTypes` entries, both role `Editor` and
`LSHandlerRank` `Alternate`, so FerrisPad is offered, and never takes a
type's default from another app. (There was one entry at first; see
"Review fixes".)
- "Text Document", by content type (`LSItemContentTypes` only):
  `public.text`, `public.plain-text`, `public.source-code`,
  `public.script`, `public.shell-script`, `public.json`, `public.xml`,
  `public.yaml`, `net.daringfireball.markdown`;
- "Text Document (by extension)", by extension
  (`CFBundleTypeExtensions` only): txt, text, log, md, markdown, rs, toml,
  tml, yml, yaml, json, ini, cfg, conf, lua, ps1, psm1, psd1.

This replaces the local build's narrower list (txt, md, rs, toml, yml,
yaml; `public.text`, `public.plain-text`; no rank). The released `.app`
had none.

### Tests (`tests/info_plist.rs`, unix)

Each test renders the template with `render-info-plist.sh`, as the
workflows do, and parses it with the `plist` crate (already in the tree
through syntect):
- `info_plist_fills_name_identifier_and_version`: executable, name,
  identifier, both versions (`9.8.7-rc.6`), package type, icon; no `@`
  left;
- `info_plist_offers_ferrispad_as_an_alternate_text_editor`: one entry,
  "Text Document", Editor, `Alternate`, the nine content types;
- `info_plist_lists_every_bundled_syntax_extension`: every
  `file_extensions` entry of `assets/syntaxes/*.sublime-syntax` that is an
  extension is in `CFBundleTypeExtensions`. Whole file names such as
  `Cargo.lock` or `Pipfile` are skipped: they contain a dot or a capital
  letter;
- `info_plist_has_one_source`: `release.yml` and `build-releases.sh` call
  the script, and neither contains `<plist` or `CFBundleExecutable`.

**Red** (before the template, `T0139.saved/red.txt`): all four fail. The
script is missing (`exit status: 127`), and `.github/workflows/release.yml
does not render the template`.
**Mutation** (`red-no-doctypes.txt`): with `CFBundleDocumentTypes` removed
from the template, the two document-type tests fail (`CFBundleDocumentTypes
is an array`).

Also checked: `shellcheck -S warning` on both scripts and `actionlint` on
`release.yml` and `macos-gates.yml` report nothing.

## macOS recipe (pending the user)

**Which build.** The released `.app` is made by `release.yml` on a tag, and
CI builds no `.app` for a branch. Both paths now fill the same template,
so the local build, `./scripts/build-releases.sh` on the Mac, option 3,
has exactly the released `Info.plist` (only the version differs). Check it
once with `plutil -p FerrisPad.app/Contents/Info.plist | grep -A3
LSHandlerRank`, which should show `"Alternate"`. This build also contains
T0137's open-document handler. As with any app started by Finder, it uses
`~/Library/Application Support/ferrispad`: back it up first.

1. **Open With.** Move the built `FerrisPad.app` to `/Applications` and
   open it once, so LaunchServices registers it. Then right-click a `.md`
   file → Open With.
   Expected: FerrisPad is in the list, without "Other…" or "All
   Applications". Before: it was not (released `.app`).
2. **Dock.** Drag a `.txt` file onto FerrisPad's Dock icon.
   Expected: the icon highlights and accepts it, and the file opens in a
   tab (T0137). Before: the drop was refused (released `.app`).
3. **Defaults stay.** Double-click a `.txt` file that opened in TextEdit
   before.
   Expected: it still opens in TextEdit. FerrisPad is an alternate,
   it never takes a type's default from another app.
4. **A highlighted type.** Right-click a `.ps1` or `.toml` file → Open
   With.
   Expected: FerrisPad is listed.
5. **By extension.** Select a `.toml` file → File → Get Info → "Open
   with:", then the same for a `.ps1`.
   Expected: FerrisPad is in each pop-up list, without "Other…". These
   types come only from the by-extension entry.

## Review fixes (ferrispad-90 on acce0a9)

1. **Two entries.** LaunchServices ignores `CFBundleTypeExtensions` in an
   entry that also has `LSItemContentTypes`. With one entry, only the nine
   UTIs counted, and toml, rs, ps1, lua, ini, cfg, conf and log were never
   offered.
   - The template now has "Text Document", with the UTIs only, and "Text
     Document (by extension)", with the extensions only. Both are Editor,
     rank `Alternate`.
   - `entry_with` in the test reads each list from its own entry, and
     asserts that no entry has both keys.
   - Mutation (`red-mixed.txt`): adding `CFBundleTypeExtensions` to the
     UTI entry fails both document-type tests with "an entry has both
     LSItemContentTypes and CFBundleTypeExtensions".
2. **Wording:** "never takes a type's default from another app", in the
   template, here and in the test. How to test step 1 now builds locally,
   since CI builds no `.app` for a branch.
3. **The UTIs' reach** (on the page): `public.text` also covers RTF and
   HTML, which FerrisPad opens as raw markup. UTF-16 text is refused by
   the UTF-8 open, as it already is today.
4. **`CFBundleVersion`** is up to three dot-separated integers.
   `render-info-plist.sh` derives it by dropping any pre-release or build
   suffix (`0.9.11-rc.1` → `0.9.11`, `1.2.3+build.5` → `1.2.3`), fails if
   what is left isn't 1–3 integers, and fills it as `@BUNDLE_VERSION@`.
   `CFBundleShortVersionString` keeps the full version.
   - Test: `info_plist_bundle_version_drops_the_build_suffix`.
5. **Mac recipe:** a new step, Get Info → "Open with" on a `.toml` and on a
   `.ps1`: FerrisPad is listed (the by-extension entry).

## Review

ferrispad-90 approved a6fd5d8 after one round: the extensions in an
entry of their own (LaunchServices ignores CFBundleTypeExtensions next to
LSItemContentTypes), the wording, and a numeric CFBundleVersion.

## User verification

The user checked a local `build-releases.sh` build of this branch on
their Mac (Open With without "All Applications", .toml and .ps1 by
extension, a Dock drop, existing defaults kept) and approved: "ok 281"
(2026-11-29).
