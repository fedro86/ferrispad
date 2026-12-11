---
id: T0159
title: Each stable release builds an MSIX package for the Microsoft Store
status: done            # todo | review | done
created: 2026-12-01
severity: ~
area: process
release: 0.9.11
depends-on: [T0158]
issue: 325
---

## Goal

Windows users who download FerrisPad from the website or GitHub see a
SmartScreen warning: the .exe has no Authenticode signature, and SignPath
declined the project (2026-12-01).

The Microsoft Store signs an MSIX package itself after its review. The
account is free for individual developers. So a Store listing gives
Windows users a signed install with no warning, and the project gets the
visibility of the Store.

This ticket makes `release.yml` build that package for every stable
release, starting with 0.9.11. The user submits it in Partner Center.

## In scope

- An MSIX manifest under `packaging/msix/`. It holds:
  - the identity Partner Center gave the reserved name (2026-12-10):
    `Name="FedericoConticello.FerrisPad"`,
    `Publisher="CN=406FBC67-0F1F-47C3-8A41-B5C10F8BBA84"`,
    `PublisherDisplayName` "Federico Conticello". The Store rejects a
    package whose identity differs by one character, so these are copied,
    not retyped;
  - the version `X.Y.Z.0` (the Store requires a revision of 0, so release
    candidates don't get a package);
  - `runFullTrust`;
  - an app execution alias `FerrisPad.exe`, so `FerrisPad file.txt` and
    `git config core.editor` work from a terminal;
  - file type associations for the extensions the .exe already offers in
    "Open with";
  - the logos, made from the app's icon.
- A step in `release.yml`'s Windows job, on stable tags only (as the
  `flatpark` job does). It packs the release's `.exe` and
  `THIRD-PARTY-NOTICES.md` with `makeappx` from the Windows SDK on the
  runner, and attaches `FerrisPad-vX.Y.Z-windows-x64.msix` to the release,
  unsigned. The Store signs it.
- A test package on a branch: the same step, with a version passed by hand,
  signed with a throwaway self-signed certificate made in the job. It is
  never attached to a release.
- In winvm, from that test package (see *How to test*):
  - install, start, open a file from Explorer and from the alias;
  - the single-instance hand-over (T0136);
  - Help → Check for Updates names the Store (T0158);
  - where settings and sessions land;
  - uninstall.

## Out of scope

- Signing the .exe and .zip on GitHub (Authenticode): a separate decision
  (Certum, or nothing).
- Submitting through the Store's API from CI (`msstore` CLI). For now the
  user uploads by hand in Partner Center.
- winget and Scoop: a separate ticket.

## How to test

The VM has no network, by design (`restrict=on` in winvm), so it cannot
install from the Store. It installs **the same package file** by hand:

1. **Build.** Run the workflow on the branch with a test version. It gives
   the `.msix` and the test certificate's public `.cer`.
2. **Install in winvm.** Trust the certificate over SSH, then add the
   package from the desktop session: over SSH, `Add-AppxPackage` fails
   with "Failed to initialize PLM" (0x80070005). `add.ps1` holds
   `Add-AppxPackage C:\t\fp.msix`.
   ```bash
   W=.claude/skills/winvm/winvm.sh
   $W up && $W put FerrisPad-test.msix 'C:\t\fp.msix' && $W put test.cer 'C:\t\test.cer' && $W put add.ps1 'C:\t\add.ps1'
   $W run powershell -NoProfile -Command "Import-Certificate -FilePath C:\t\test.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople"
   $W launch 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File 'C:\t\add.ps1'
   ```
   Expect `Get-AppxPackage FedericoConticello.FerrisPad` (over SSH) to
   list the package, version `0.9.11.0`, `SignatureKind` `Developer`.
3. **Run it.**
   - Start it from the Start menu entry (`$W launch` with its AUMID), then
     open a `.txt` from Explorer, then a second one.
   - Expect both files as tabs of the one window (T0136).
   - Run `FerrisPad C:\t\c.txt` from a cmd window: the alias starts the
     package. A launch from a console gets a window of its own (T0136's
     console rule), so expect a second window here.
   - Expect Help → Check for Updates to name the Microsoft Store.
   - Take shots of each.
4. **Settings.** Change one setting, then quit.
   - Record in the ticket where `settings.json` landed. Windows may
     redirect it under `%LOCALAPPDATA%\Packages\<family>\LocalCache\Roaming`.
   - Check that the next start reads it back.
   - Check that a plain .exe on the same account keeps its own settings.
5. **Uninstall.** Run `Get-AppxPackage FedericoConticello.FerrisPad |
   Remove-AppxPackage` from the desktop session (`$W launch`, as in step
   2). Expect no package, nothing in `WindowsApps`, no package data folder
   and no `FerrisPad.exe` alias left.
6. **Gates.** `scripts/gates.sh` green, and the release workflow's
   Windows job green on the branch.

### The real Store (the user, after the first submission)

To try the Store's own install and update before the public release,
publish the first submission to a private audience (Partner Center → a
hidden listing, or a package flight).

On a real Windows:

1. Install FerrisPad from the Store.
2. Expect no SmartScreen warning, and the publisher shown as your
   Partner Center name.
3. Open a file from Explorer.

## Acceptance criteria

- [x] A stable tag attaches an unsigned `.msix` to the release; a tag
      with `-` attaches none. (Ticked by T0182: the 0.9.11 tag attached
      `FerrisPad-v0.9.11-windows-x64.msix`, 5,697,921 bytes. No tag with
      `-` has run this job yet: 0.9.11-rc.1 and rc.2 came before T0159 and
      have no `.msix`. For such a tag the job's "MSIX mode" step chooses
      `none`.)
- [x] The test package installs, runs, opens files (Explorer, alias,
      running window) and uninstalls cleanly in winvm, with shots.
- [x] Where settings live in the package is recorded in the ticket, and
      the app reads its settings back after a restart.
- [x] `scripts/gates.sh` green; the release workflow green on the branch.

## As built

- `packaging/msix/AppxManifest.xml.in`: the Partner Center identity,
  `@VERSION@`, `runFullTrust`, the alias `FerrisPad.exe`, and one file
  type association ("Text document") with the extension list of
  `packaging/macos/Info.plist.in`. Windows 10 1809 (17763) or later.
- `packaging/msix/render-appx-manifest.sh <X.Y.Z> <out>`: refuses anything
  but three numeric fields (no leading zero, each at most 65535) and writes
  `X.Y.Z.0`.
- `packaging/msix/make-logos.sh`: the 20 logo PNGs in `Assets/`, from
  `icons/hicolor/512x512/apps/ferrispad.png` (scale-100/200, and
  targetsize-16/24/32/48/256 with their `altform-unplated`). They are
  committed; the script is for when the icon changes.
- `packaging/msix/build-msix.ps1`: stages the `.exe`, the notices, the
  manifest and the logos, builds `resources.pri` with `makepri`, and packs
  with `makeappx` from the runner's Windows SDK.
- `packaging/msix/sign-test-msix.ps1`: a self-signed certificate whose
  subject is the manifest's Publisher, valid 7 days, in the job's own
  store. It signs with `signtool`, exports only the public `.cer`, and
  removes the `.pfx` and the certificate in a `finally`.
- `release.yml`: `build-windows` needs `release-gate`. Its "MSIX mode" step
  picks `release` (publish and no `-` in the tag), `test` (no publish and
  the `msix_test_version` input) or `none`. A release package is uploaded
  as `windows-msix` and attached by `create-release`. A test package and
  its `.cer` are uploaded as `windows-msix-test`, kept 7 days, never
  attached.
- `tests/msix_manifest.rs` (6 tests): the identity, the version and its
  refusals, `runFullTrust` and the alias, the file types against the macOS
  list, and every logo the manifest names.
- `RELEASE_PROCESS.md` step 8: the Partner Center steps and the test
  package.
- T0158's branch is merged in (`b1648b7`), for the updates check in the
  package.

## Verification

- `cargo test --test msix_manifest`: 6 passed. `scripts/gates.sh` green
  (pre-commit hook on `b1648b7`).
- Release workflow on the branch with `msix_test_version=0.9.11`: run
  48579662498 (`ceecc46`) and run 48596634516 (`b1648b7`). `release-gate`,
  the Linux, Windows and macOS builds succeeded; `sign-binaries`,
  `create-release` and `flatpark` were skipped, so nothing was published.
  (The macOS job was cancelled by the runner before any step, twice, and
  re-run.)
- Not run: a stable tag. The `release` mode and the attachment are the
  same steps as the test mode, gated like `flatpark`; the first stable tag
  (0.9.11) is their first run.
- winvm, package `ceecc46`:
  - installed: `FedericoConticello.FerrisPad` 0.9.11.0, family
    `FedericoConticello.FerrisPad_wbmbt0catp90t`, installed under
    `C:\Program Files\WindowsApps\`;
  - the Start entry starts it, with the package logo in the taskbar;
  - a `.txt` from Explorer offers FerrisPad in "Select an app"; a second
    file from Explorer opened as a tab of the running window;
  - `FerrisPad c.txt` from cmd started the package through the alias, in
    its own window (T0136's console rule).
- winvm, package `b1648b7` (with T0158):
  - no update check at start-up; Help → Check for Updates says the
    package came from the Microsoft Store; Settings → Updates has the two
    update boxes greyed out and the Store note;
  - **Where settings live:** the app's `%APPDATA%\ferrispad` is
    redirected by Windows to
    `%LOCALAPPDATA%\Packages\FedericoConticello.FerrisPad_wbmbt0catp90t\LocalCache\Roaming\ferrispad\`
    (`settings.json`, `recent_files.json`, `mcp-port`). The real
    `%APPDATA%\ferrispad` stays absent;
  - Show Line Numbers off and Save wrote `"line_numbers_enabled": false`
    there; after a quit and a start from the Start entry, the new file had
    no line numbers;
  - the same `FerrisPad.exe`, copied out of the package and run plain,
    used the real `%APPDATA%\ferrispad` with line numbers on: the two
    keep separate settings;
  - uninstall left no package, no `WindowsApps` folder, no package data
    folder and no alias. The plain `.exe`'s settings stayed.

## Affected files

- `packaging/msix/` — the manifest and logos (new).
- `.github/workflows/release.yml` — the MSIX step in `build-windows`,
  attaching the asset in `create-release`.
- `docs/guides/RELEASE_PROCESS.md` — the Store upload, step by step.

## Notes

The user does these steps in Partner Center. They are not code:

1. Create the free individual developer account (done 2026-12-10).
2. Reserve the name "FerrisPad" (done 2026-12-10). This gave the
   identity and publisher for the manifest (see *In scope*).
3. Fill in the listing: description, screenshots, category, age rating.
4. Give a privacy policy URL. The Store asks for one when an app connects
   to the internet (the plugin registry), and SignPath asked for one too.
5. Upload the `.msix` of each stable release.

Also:

- The Store re-signs the package; the throwaway certificate exists only for
  the VM test.
- Depends on T0158: without it, the Store build would offer GitHub's
  updates.

## Review

- ferrispad-3a approved the branch at d09fef1 and again at 76325dd (docs only: the four nits in RELEASE_PROCESS.md step 8). CI 5/5 green on 76325dd.

## User verification

- 2026-12-10: the user verified the PR ("ok 327, 329 e 330").
- Still open: the first stable tag (0.9.11) must show the unsigned `.msix` on the release page; that box is ticked then.
