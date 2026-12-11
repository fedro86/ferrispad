---
id: T0187
title: Build, sign and package FerrisPad natively for Windows on ARM64
status: review
created: 2026-12-11
severity: ~
area: process
release: 0.9.12
depends-on: []
issue: 381
---

## Goal

FerrisPad ships Windows builds for x64 only: `build-windows` in
`.github/workflows/release.yml` runs on `windows-latest` and produces
`FerrisPad-vX.Y.Z-windows-x64.{zip,exe,msix}`. On a Windows 11 ARM64 PC
(Snapdragon laptops, Surface Pro on ARM) the x64 build runs under emulation,
so it works but starts slower and costs more battery than a native build.
This ticket adds a native ARM64 build, signs it for the auto-updater, and
ships both architectures to the Microsoft Store in one package.

## In scope

- `release.yml`: a Windows ARM64 build on GitHub's `windows-11-arm` runner
  (a matrix next to x64, or a second job), producing
  `FerrisPad-vX.Y.Z-windows-arm64.{zip,exe}`. The same steps as x64: the
  import check (`scripts/check-windows-imports.ps1`, T0148), the
  THIRD-PARTY-NOTICES in the zip. If FLTK or another C/C++ dependency does
  not build for `aarch64-pc-windows-msvc`, stop and report back before
  working around it.
- Signing: `sign-binaries` signs the ARM64 `.exe` with the platform
  identifier `windows-arm64.exe`, and the release attaches the `.sig`.
- Updater: `asset_name_for("windows", "aarch64")` in
  `src/app/services/updater.rs` returns `Some("windows-arm64.exe")`, with a
  unit test next to the existing x64 one. Today it returns `None`, so an
  ARM64 build would never find its update.
- MSIX: `packaging/msix/` builds an `arm64` package too
  (`ProcessorArchitecture` from a parameter instead of the fixed `x64` in
  `AppxManifest.xml.in`), and the job combines both into
  `FerrisPad-vX.Y.Z-windows.msixbundle` for Partner Center. The x64 `.msix`
  stays as an asset, for side-loading.
- Docs: `docs/guides/RELEASE_PROCESS.md` (assets, platform identifiers, the
  bundle to upload) and the CLAUDE.md platform-identifier list.

## Out of scope

- Windows on ARM32 or x86 (32-bit): not supported by Windows 11.
- A test of the ARM64 UI on a real machine: `winvm` is an x86 VM and cannot
  run Windows on ARM. See *How to test* for what replaces it.
- Changing the x64 asset names: existing installs update from
  `windows-x64.exe` and must keep finding it.
- The Store submission itself (the user does it in Partner Center).

## How to test

### Unit test

```bash
scripts/gates.sh
```

- `asset_name_for("windows", "aarch64") == Some("windows-arm64.exe")`;
  before the change it is `None` (the new assertion fails).

### CI dry run (no tag)

1. Run `release.yml` by hand (`workflow_dispatch`) on the ticket branch.
2. Expect the `windows-arm64` build green, and the artifacts
   `...-windows-arm64.zip`, `...-windows-arm64.exe` and the
   `...-windows.msixbundle` (test-signed, as the x64 test MSIX is today).
3. In the ARM64 job, a smoke step runs `FerrisPad.exe --version` and checks
   that `dumpbin /headers` reports machine `AA64`, so the binary is native
   and starts.
4. On the Linux host: unpack the bundle (`7z l`) and check that it holds one
   x64 and one arm64 `.msix`, each with its `ProcessorArchitecture`.

### x64 regression (winvm)

Install the bundle's x64 package in a throwaway `winvm` copy, as for T0159.
It must install, start, and show the same version.

## Acceptance criteria

- [ ] A tag produces `windows-arm64.{zip,exe}` plus `.sig`, and a
      `windows.msixbundle` holding x64 and arm64 packages.
- [ ] The ARM64 `.exe` is native (`AA64`) and `--version` runs on the
      ARM runner.
- [ ] The updater maps Windows/aarch64 to `windows-arm64.exe`; unit test
      green, red before the change.
- [ ] The x64 assets keep their names, and the x64 package still installs
      and starts in `winvm`.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features` and
      `cargo fmt --check` pass with zero warnings.

## Affected files

- `.github/workflows/release.yml`: the ARM64 build, signing, the bundle,
  the release assets.
- `src/app/services/updater.rs:294`: the `aarch64` mapping and its test.
- `packaging/msix/AppxManifest.xml.in`, `render-appx-manifest.sh`,
  `build-msix.ps1`, `sign-test-msix.ps1`: the architecture as a parameter,
  the bundle step (`makeappx bundle`).
- `docs/guides/RELEASE_PROCESS.md`, `.claude/CLAUDE.md`: the new assets
  and platform identifier.

## Notes

- Raised by the user while preparing the first Microsoft Store submission
  of 0.9.11 (x64 only). The 0.9.11 x64 MSIX is submitted as is; Windows 11
  on ARM installs and runs it under emulation.
- Before the first bundle submission, check Partner Center's rules for
  moving from a single `.msix` to a `.msixbundle` (later submissions may
  have to stay bundles and keep the same architectures).
- If the work grows past one sitting, split it: (a) the ARM64 build,
  signing and updater; (b) the MSIX bundle.
