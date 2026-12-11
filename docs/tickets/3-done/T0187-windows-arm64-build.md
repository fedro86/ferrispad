---
id: T0187
title: Build, sign and package FerrisPad natively for Windows on ARM64
status: done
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

## What was done

FLTK, mlua's Lua and the other C/C++ parts build natively for
`aarch64-pc-windows-msvc` on `windows-11-arm` with no change, so the
ticket's stop point was not hit. It stayed one ticket; the split in the
Notes was not needed.

- **Updater** (`updater.rs`): `("windows", "aarch64")` maps to
  `windows-arm64.exe`. The updater picks the release asset with
  `ends_with(platform)`, and `…-windows-arm64.exe` does not end with
  `windows-x64.exe`, so neither build can take the other's binary. The
  "no binary" test now uses 32-bit Windows (`x86`).
- **C runtime** (`.cargo/config.toml`): `+crt-static` applies to every
  MSVC target (`cfg(all(windows, target_env = "msvc"))`), x64 and ARM64,
  as T0148 does for x64.
- **Build** (`release.yml`, `build-windows`): a matrix like
  `build-linux`'s, `windows-latest` (x64) and `windows-11-arm` (arm64),
  `fail-fast: false`. Each leg:
  - runs `check-windows-imports.ps1` with the new `-Machine` check (the
    PE header must say `8664` or `AA64`);
  - runs `FerrisPad.exe --version` and compares it with Cargo.toml;
  - uploads `windows-bin-<arch>` and `windows-zip-<arch>`.
  `check-windows-imports.ps1` now finds `dumpbin` for the runner's own
  architecture first (`Hostarm64\arm64` on ARM64).
- **Signing** (`sign-binaries`): downloads `windows-bin-*` like the Linux
  binaries, and signs `windows-x64.exe` and `windows-arm64.exe`. A failed
  leg still lets the other be signed.
- **MSIX** (`packaging/msix/`, new job `package-msix`):
  - `render-appx-manifest.sh <version> <x64|arm64> <out>` writes the
    architecture into the identity, and refuses any other.
  - `package-msix` runs on `windows-latest` after `build-windows`, and
    also after a failed build leg (`!cancelled()`). Packing needs no
    ARM64 machine. It packs the x64 package first, from the x64
    executable alone, and a stable tag uploads it at once
    (`windows-msix-x64`). Then it packs the arm64 package, and
    `build-msixbundle.ps1` combines both with `makeappx bundle` into
    `FerrisPad-vX.Y.Z-windows.msixbundle` (`windows-msixbundle`).
  - So a failed ARM64 build costs only the bundle: the job shows red, and
    the release still gets the x64 `.msix`, as since T0159. The
    orchestrator asked for this in review, over documenting the loss.
  - A test run (`msix_test_version`) signs the bundle with the throwaway
    certificate (`windows-msix-test`).
  - The SDK tool lookup, copied in two scripts before, is one shared
    `sdk-tool.ps1`.
  - `create-release` waits for `package-msix`.
- **Docs:** `RELEASE_PROCESS.md` (runners, assets, the platform
  identifiers, §8 with the bundle and Partner Center's single-package to
  bundle note, the test package) and `.claude/CLAUDE.md` (the CI summary
  and the identifier list).

### Verification

- **Red tests first.**
  - `asset_name_for_published_platforms` failed with `left: None, right:
    Some("windows-arm64.exe")` (`T0187.saved/red-test.log`).
  - `msix_architecture_is_the_builds_own` failed, and with it every
    render test, because the script took no architecture
    (`red-msix.log`).
  - Both are green after the change (`green-test.log`, `green-msix.log`).
    The saved logs are in `~/Code/personal/ferrispad-wt/T0187.saved/`.
- **CI dry run 1** (run 48797839625, at `025ffcc`, before the bundle):
  every build job green.
  - The ARM64 leg logged "No Visual C++ runtime import.", "Machine: AA64
    machine (ARM64)" and `FerrisPad 0.9.11`.
  - The x64 leg logged the same with `8664`.
  - Artifacts: `windows-bin-arm64` (5.2 MB) and `windows-zip-arm64`,
    next to the x64 ones.
- **CI dry run 2** (run 48799405306, at `2b777cb`,
  `msix_test_version=0.9.12`): every build job and `package-msix` green.
  The bundle, checked on the host with `7z`, holds
  `…-windows-x64.msix` and `…-windows-arm64.msix`. Its
  `AppxBundleManifest.xml` lists `Architecture="x64"` and `"arm64"`, both
  `0.9.12.0`, and it carries `AppxSignature.p7x`. Each package's manifest
  says its own `ProcessorArchitecture`, and its `FerrisPad.exe` is PE32+
  x86-64 or ARM64 to match.
- **x64 regression in winvm** (one throwaway boot, with the user's OK
  given through the orchestrator):
  - the guest was Windows 11 25H2, build 26200.8037;
  - the test certificate was trusted, and the bundle installed from the
    desktop session;
  - `Get-AppxPackage` shows `0.9.12.0`, `X64`, `SignatureKind
    Developer`, family `FedericoConticello.FerrisPad_wbmbt0catp90t`;
  - started from its Start-menu entry (AUMID), it opens the start page
    and runs from `WindowsApps\…_x64__…\FerrisPad.exe`. Its `--version`
    is the branch's Cargo.toml version, 0.9.11; the package's 0.9.12.0
    is only the test version;
  - screenshot: `T0187.saved/bundle/package-start.png`.
- **Not verified:** no tag was pushed, so the `.sig` of
  `windows-arm64.exe` and the release's asset list are checked only by
  reading `sign-binaries` and `create-release`. The first real check is
  the 0.9.12 release. The ARM64 UI was not run on a real ARM machine (see
  *Out of scope*); the ARM runner ran `--version` only.

## Acceptance criteria

- [x] A dry run produces `windows-arm64.{zip,exe}` and a
      `windows.msixbundle` holding x64 and arm64 packages. The `.sig`
      appears only on a tag; it is not verified until the first release.
- [x] The ARM64 `.exe` is native (`AA64`) and `--version` runs on the
      ARM runner.
- [x] The updater maps Windows/aarch64 to `windows-arm64.exe`; unit test
      green, red before the change.
- [x] The x64 assets keep their names, and the x64 package still installs
      and starts in `winvm`.
- [x] `cargo test`, `cargo clippy --all-targets --all-features` and
      `cargo fmt --check` pass with zero warnings.

## Affected files

- `.github/workflows/release.yml`: the ARM64 build, signing, the bundle,
  the release assets.
- `src/app/services/updater.rs`: the `aarch64` mapping and its test.
- `.cargo/config.toml`: the static C runtime for every MSVC target.
- `scripts/check-windows-imports.ps1`: `-Machine`, and `dumpbin` on ARM64.
- `packaging/msix/AppxManifest.xml.in`, `render-appx-manifest.sh`,
  `build-msix.ps1`, `sign-test-msix.ps1`, new `build-msixbundle.ps1` and
  `sdk-tool.ps1`: the architecture as a parameter, the bundle step.
- `tests/msix_manifest.rs`: the architecture test.
- `CHANGELOG.md`: an `[Unreleased]` → Added line.
- `docs/guides/RELEASE_PROCESS.md`, `.claude/CLAUDE.md`: the new assets
  and platform identifier.
- Not changed: `README.md`, which describes the latest published
  release. It gets the ARM64 download when 0.9.12 is released.

## User verification

2026-12-11: the user approved PR #385 at `761ca09` ("ok 385"). The
reviewer (f5) approved the same head; CI 4/4, gates 1081 passed, test
release run 48809168385 green (x64 `.msix`, then arm64 and the bundle).
The user knows two things are not verified yet: the ARM64 UI on real ARM
hardware, and `windows-arm64.exe.sig`, which only a tag produces (first
check at the 0.9.12 release).

## Notes

- Raised by the user while preparing the first Microsoft Store submission
  of 0.9.11 (x64 only). The 0.9.11 x64 MSIX is submitted as is; Windows 11
  on ARM installs and runs it under emulation.
- Before the first bundle submission, check Partner Center's rules for
  moving from a single `.msix` to a `.msixbundle` (later submissions may
  have to stay bundles and keep the same architectures).
- If the work grows past one sitting, split it: (a) the ARM64 build,
  signing and updater; (b) the MSIX bundle.
