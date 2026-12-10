---
id: T0159
title: Each stable release builds an MSIX package for the Microsoft Store
status: todo            # todo | review | done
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
2. **Install in winvm.**
   ```bash
   W=.claude/skills/winvm/winvm.sh
   $W up && $W put FerrisPad-test.msix 'C:\t\fp.msix' && $W put test.cer 'C:\t\test.cer'
   $W run powershell -NoProfile -Command "Import-Certificate -FilePath C:\t\test.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople; Add-AppxPackage C:\t\fp.msix"
   ```
   Expect exit 0. `Get-AppxPackage *FerrisPad*` lists the package.
3. **Run it.**
   - Start it from the Start menu entry (`$W launch` with its AUMID), then
     `explorer-open` a `.txt` and run `FerrisPad C:\t\b.txt` from cmd.
   - Expect one window with both files as tabs.
   - Expect Help → Check for Updates to name the Microsoft Store.
   - Take shots of each.
4. **Settings.** Change one setting, then quit.
   - Record in the ticket where `settings.json` landed. Windows may
     redirect it under `%LOCALAPPDATA%\Packages\<family>\LocalCache\Roaming`.
   - Check that the next start reads it back.
   - Check that a plain .exe on the same account keeps its own settings.
5. **Uninstall.** Run `Remove-AppxPackage`. Expect exit 0, with nothing
   left in `WindowsApps`.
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

- [ ] A stable tag attaches an unsigned `.msix` to the release; a tag
      with `-` attaches none.
- [ ] The test package installs, runs, opens files (Explorer, alias,
      running window) and uninstalls cleanly in winvm, with shots.
- [ ] Where settings live in the package is recorded in the ticket, and
      the app reads its settings back after a restart.
- [ ] `scripts/gates.sh` green; the release workflow green on the branch.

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
