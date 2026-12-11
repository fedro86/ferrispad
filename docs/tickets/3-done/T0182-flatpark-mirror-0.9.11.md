---
id: T0182
title: The FlatPark files name 0.9.11, and the FlatPark page lists the Markdown preview
status: done          # todo | review | done
created: 2026-12-11
severity: minor
area: process
release: 0.9.12
depends-on: []
issue: 371
---

## Goal

0.9.11 is released, but the FlatPark mirror in `packaging/flatpark/` still
names 0.9.10: the manifest downloads the 0.9.10 binaries, and the metainfo's
newest release entry is 0.9.10. The FlatPark app page also doesn't list the
Markdown preview, which works in the Flatpak since T0119 (0.9.11). Bring
the mirror up to the 0.9.11 release, and prepare the description update for
the FlatPark registry.

## In scope

- `com.ferrispad.FerrisPad.yml`: the `extra-data` URLs, sizes and sha256 of
  `FerrisPad-v0.9.11-linux-amd64` and `-linux-arm64`. Take them from the
  published release assets (download, `sha256sum`, `stat -c %s`), never from
  memory.
- `com.ferrispad.FerrisPad.metainfo.xml`: a `<release version="0.9.11"
  date="2026-12-11">` entry above 0.9.10, with its details URL and a short
  description in the style of the existing entries, and the feature line
  "Markdown preview in your browser (Ctrl+M)" in the description list.
- The mirror matches the FlatPark registry (`flatpark/flatpark`,
  `registry/com.ferrispad.FerrisPad/`) apart from these changes. Record any
  other difference found in the ticket.
- Tick the last acceptance box of `docs/tickets/3-done/T0159-msix-package-for-microsoft-store.md`
  ("A stable tag attaches an unsigned `.msix` …"): 0.9.11 attaches
  `FerrisPad-v0.9.11-windows-x64.msix` and the release candidates had none.

## Out of scope

- Opening the pull request on `flatpark/flatpark`. That is a separate step,
  and it needs the user's explicit OK. Prepare the diff for it and put it in
  the ticket.
- Any change to the app code or to `release.yml`.

## How to test

1. `appstreamcli validate --no-net packaging/flatpark/com.ferrispad.FerrisPad/com.ferrispad.FerrisPad.metainfo.xml`
   Expect no errors.
2. For each architecture, download the URL in the yml and check it:
   `curl -sL <url> | sha256sum`, and the byte size, must equal the yml's
   `sha256` and `size`.
3. `git diff` against the registry copy shows only the 0.9.11 changes.
4. `scripts/gates.sh` is green. The change is docs and packaging only.

## Acceptance criteria

- [x] The yml downloads 0.9.11 for both architectures, with checked sha256
      and sizes.
- [x] The metainfo has the 0.9.11 release entry and the Markdown preview
      line, and it validates.
- [x] T0159's last box is ticked, with the asset name.
- [x] The diff for the FlatPark registry PR is in the ticket. The PR waits
      for the user's OK.

## What was done (2026-12-11)

- **What FlatPark already did.** The `flatpark` job of the 0.9.11 release
  run (48772463498) notified hooks.flatpark.org, which answered
  `{"ok":true,"app_id":"com.ferrispad.FerrisPad","tag":"0.9.11"}`. Within a
  minute FlatPark's bot opened and merged flatpark/flatpark#2013, "Update
  com.ferrispad.FerrisPad to 0.9.11" (commit 8d966313). It changed two
  registry files:
  - `com.ferrispad.FerrisPad.yml`: the managed extra-data block, with the
    0.9.11 URLs, sha256 and sizes;
  - `com.ferrispad.FerrisPad.metainfo.xml`: a `<release version="0.9.11"
    date="2026-12-11">` entry with its details URL and an empty
    `<description>`, as in the 0.9.10 and 0.9.9 entries (also the bot's).

  So the registry PR does not need to touch the version.
- **The sha256 and sizes, checked three ways** (`T0182.saved/assets-0.9.11/sums.txt`):
  the two binaries downloaded from the release, `sha256sum` and
  `stat -c %s`, equal both the release API's `digest`/`size` and the
  registry's yml:
  - amd64: `68ab291c94fa93aa5fc3db93559da1eab7ff33b8368af31702ae28f8b06f9ae2`,
    16,154,896 bytes;
  - arm64: `ed1e4b356d54b707b1efb5f1debbf081da9721ed5bc2f17e088538198ed385af`,
    15,506,152 bytes.
- **The mirror** (`packaging/flatpark/com.ferrispad.FerrisPad/`), against
  the registry at 8d966313 (copies in `T0182.saved/registry/`):
  - `com.ferrispad.FerrisPad.yml` is now byte-identical to the registry's,
    0.9.11 for both architectures.
  - `com.ferrispad.FerrisPad.metainfo.xml` has the bot's 0.9.11 entry,
    byte for byte, and the new line "Markdown preview in your browser
    (Ctrl+M)", after "Regex find and replace".
  - `flatpark.yml` is now the registry's too. Two registry changes, made
    by FlatPark's maintainers after the mirror was last synced, had never
    come back to it:
    - `upstream.manifest`, which points at this repository's own yml for
      FlatPark's upstream-manifest check (flatpark/flatpark feadfb50);
    - the new `dangerous_permissions` form, which gives `--filesystem=home`
      a written reason (flatpark/flatpark#1829).
  - `apply_extra.sh`, `ferrispad-wrapper`, `resolve-update.sh` and the
    icon were already identical.
- **What the mirror still has that the registry lacks.** These are the
  three lines of the registry PR, all already true in 0.9.11:
  - `.desktop` `Exec=FerrisPad %F` (registry: `%f`). T0135 (#285, in
    0.9.11) switched both `.desktop` files to `%F`, so opening several
    files at once goes to one FerrisPad, and it never reached the
    registry. The wrapper already passes every argument through
    (`exec /app/extra/FerrisPad "$@"`).
  - The themes line (T0118), held back until now.
  - The Markdown preview line (T0119, which makes it work in the Flatpak).
- **Validation:** `appstreamcli validate --no-net` (AppStream 1.2.3) on the
  new metainfo passes: "Validation was successful: pedantic: 1". The one
  pedantic note is `cid-contains-uppercase-letter`, and master's metainfo
  gives the same note (`T0182.saved/appstream-validate.log`).
- **T0159** (`3-done/`): its last box is ticked. The 0.9.11 tag attached
  `FerrisPad-v0.9.11-windows-x64.msix` (5,697,921 bytes). No tag with
  `-` has run the job yet (rc.1 and rc.2 came before T0159), and the box
  says so.

## The FlatPark registry PR (not opened: it waits for the user's OK)

On `flatpark/flatpark`, from a fork, against `main`. Title:
"feat(ferrispad): open several files at once, and list the Markdown
preview and custom themes (com.ferrispad.FerrisPad)". The diff, against the
registry at 8d966313:

```diff
--- a/registry/com.ferrispad.FerrisPad/com.ferrispad.FerrisPad.desktop
+++ b/registry/com.ferrispad.FerrisPad/com.ferrispad.FerrisPad.desktop
@@ -5,7 +5,7 @@
 GenericName=Text Editor
 Comment=Minimalist text editor written in Rust
 Icon=com.ferrispad.FerrisPad
-Exec=FerrisPad %f
+Exec=FerrisPad %F
 StartupWMClass=FerrisPad
 MimeType=text/plain;text/x-csrc;text/x-chdr;text/x-c++src;text/x-c++hdr;text/x-java;text/x-pascal;text/x-perl;text/x-python;text/x-sh;text/x-tcl;text/x-tex;text/x-makefile;text/sgml;text/xml;text/css;text/javascript;text/x-rust;
 Categories=Utility;TextEditor;Development;
--- a/registry/com.ferrispad.FerrisPad/com.ferrispad.FerrisPad.metainfo.xml
+++ b/registry/com.ferrispad.FerrisPad/com.ferrispad.FerrisPad.metainfo.xml
@@ -20,8 +20,9 @@
       <li>Lua plugin system, sandboxed by default</li>
       <li>Built-in terminal</li>
       <li>Regex find and replace</li>
+      <li>Markdown preview in your browser (Ctrl+M)</li>
       <li>Arbitrary system-font picker</li>
-      <li>Light and dark themes</li>
+      <li>Light and dark themes, plus your own editor themes: create them in the app or import .tmTheme files</li>
       <li>Opens very large files (read-only above ~1.9 GiB)</li>
     </ul>
     <p>
```

Body, in short: FerrisPad 0.9.11 (already in the registry through #2013)
opens several files at once in one window, so the desktop entry passes
`%F`. The wrapper already forwards every argument. The two description
lines name features that work in the Flatpak since 0.9.11: the Markdown
preview in the browser (T0119 fixed it in the sandbox) and the user's own
editor themes. Upstream's mirror is
`packaging/flatpark/com.ferrispad.FerrisPad/` in fedro86/ferrispad.

## Affected files

- `packaging/flatpark/com.ferrispad.FerrisPad/com.ferrispad.FerrisPad.yml`
- `packaging/flatpark/com.ferrispad.FerrisPad/com.ferrispad.FerrisPad.metainfo.xml`
- `docs/tickets/3-done/T0159-msix-package-for-microsoft-store.md`

## User verification

2026-12-11: the user verified PR #372 ("ok 372") from its page, and gave the OK to open the prepared FlatPark registry PR (%F, the Markdown line, the themes line).

## Notes

- The `flatpark` job in `release.yml` notified hooks.flatpark.org on the
  0.9.11 tag (run 48772463498). Check whether the registry has already
  picked up 0.9.11 by itself before you prepare the PR, and write down what
  it did.
- The themes line is already in the mirror (T0118). Until 0.9.11 the mirror
  differed from the registry on purpose by that line; T0119 is what makes
  the Markdown line true.
