---
id: T0192
title: Run the Windows App Certification Kit once on Windows 11, with the app installed
status: done
created: 2026-12-12
severity: ~
area: process
release: 0.9.12
depends-on: []
issue: 394
---

## Goal

Since T0191, `release.yml` runs the Windows App Certification Kit (WACK) on
the MSIX packages, on a GitHub-hosted Windows Server 2025 runner. There the
kit checks the packages without installing them ("Running tests without
application deployment"), and the report has no "Supported API" test.
Microsoft documents WACK for Windows 11.

This ticket runs WACK **once** on real Windows 11, in the `winvm` skill's
VM, on the 0.9.12 bundle **installed**. It finds out whether Windows 11
runs tests the runner skips, and whether any of them fails, before 0.9.12
goes to the Store. It is a one-off check, not a new CI step.

## In scope

- **Get the kit into the VM.** The VM has no network. On the host,
  download the Windows SDK's offline installer from Microsoft, or only its
  App Certification Kit part if Microsoft offers that. Put it in a new,
  empty folder outside the repo, and copy it in with `winvm.sh put`. In the
  guest, install only the App Certification Kit feature, quietly.
- **Get the package.** Use the test-signed `.msixbundle` from a
  `release.yml` `workflow_dispatch` run on `master`, with
  `msix_test_version` (T0187's test mode). Also copy in the test
  certificate, `FerrisPad-msix-test.cer`. Trust the certificate in the
  guest and install the bundle.
- **Run WACK on the installed package**: `appcert.exe reset`, then
  `appcert.exe test -packagefullname <full name> -reportoutputpath <xml>`.
  Microsoft says the kit needs an active user session. If an SSH session is
  not enough, run it in the guest's desktop session, the way the skill
  starts GUI apps (see *GUI* in the winvm skill).
- **Compare with CI.** Copy the report out, and compare its tests and
  results with the CI report of the same commit: the `windows-msix-wack`
  artifact. Record in this ticket the tests Windows 11 ran that the runner
  did not, and the result of each.
- **Fix only if it stays small**, as in T0191. A larger fix becomes its own
  ticket. Optional tests that fail stay warnings (T0191: "Blocked
  executables" is expected, by design).

## Out of scope

- Adding a winvm step to CI or to the release process.
- Testing on real ARM64 hardware.
- The Store submission itself.

## How to test

Ask the orchestrator before booting the VM: the user OKs each boot. Then:

1. `W=.claude/skills/winvm/winvm.sh; $W up`.
2. In the guest, install the kit, the certificate and the bundle (above).
   Expect `Get-AppxPackage *FerrisPad*` to list the package.
3. Run WACK on it. Expect a report with an OVERALL_RESULT. Copy it out to
   `~/Code/personal/ferrispad-wt/T0192.saved/`.
4. `$W down`.
5. Record in the ticket the list of tests and results, with the
   differences from the CI report.

## What was done

One `winvm` boot on 2026-12-12, after the user's OK relayed by the
orchestrator: headless, no network, no `view`, brought down at the end.
Outputs are kept outside the repository, in
`~/Code/personal/ferrispad-wt/T0192.saved/`.

- **The kit:** the Windows SDK ISO 10.0.26100.9457 from Microsoft's SDK
  archive. That is the same WACK version as the CI runner's report, so the
  OS and the deployment are the only things that change. It was
  downloaded into its own empty folder, only listed on the host (7-Zip),
  copied in, mounted in the guest, and installed with
  `WinSDKSetup.exe /features OptionId.WindowsSoftwareLogoToolkit /quiet`:
  setup exit 0, `appcert.exe` 10.0.26100.9457.
- **The package:** the test-signed bundle from the `release.yml`
  `workflow_dispatch` run 48896682466 on `master` `88df2f7`
  (`msix_test_version=0.9.12`; signing, release and FlatPark were
  skipped), `FerrisPad-v0.9.12-test-88df2f7-windows.msixbundle`, and
  `FerrisPad-msix-test.cer`. The certificate went into
  `Cert:\LocalMachine\TrustedPeople` over SSH. The bundle was added from
  the desktop session (`winvm launch`, as in T0159). Installed:
  `FedericoConticello.FerrisPad_0.9.12.0_x64__wbmbt0catp90t`, version
  0.9.12.0, `SignatureKind` Developer.
- **WACK, twice, over SSH** (elevated; no desktop session was needed):
  1. on the installed package: `appcert.exe test -packagefullname <full
     name>` → `out/wack-installed.xml`. Its log has no "Running tests
     without application deployment" note: the kit tested the deployed
     app.
  2. on the bundle file, as CI does: `appcert.exe test -appxpackagepath`
     → `out/wack-file.xml`. Its log has the "without application
     deployment" note, as on the runner.
- **Compared** with the CI report of the same run (`windows-msix-wack`
  artifact, `ci-wack/`).

### The three reports

Windows 11 runs **no test the runner does not**. All three reports have
the same 24 tests:

| Report | Where | OVERALL_RESULT |
|---|---|---|
| CI, the bundle file | Windows Server 2025 Datacenter 10.0.26100, without deployment | PASS |
| Windows 11, the bundle file | Windows 11 Pro 10.0.26200, without deployment | PASS |
| Windows 11, the installed package | Windows 11 Pro 10.0.26200, deployed | WARNING |

- The 13 required tests pass in all three.
- The optional "Blocked executables" fails in all three, with the same
  messages (`CreateProcessW`, `ShellExecuteA`, and the names "PowerShell",
  "cmd", "bash"…). This is expected, by design (T0191).
- **The one difference:** "DPIAwarenessValidation" (High-DPI support,
  `OPTIONAL="FALSE"`) is WARNING on the installed package and PASS in the
  two file runs. Its messages: "Failed to process the binary
  C:\Program Files\WindowsApps\…\FerrisPad.exe." and "The app
  FedericoConticello.FerrisPad_0.9.12.0_x64__wbmbt0catp90t is not DPI
  Aware." The kit reports it as a warning, not a failure.
- **No "Supported API" test** in any of the three, although the kit
  installed its "SupportedApiList" component and the installed run
  deployed the app. *My reading, not documented by Microsoft:* that test
  applies to UWP apps, not to a full-trust desktop (Centennial) app like
  FerrisPad.

### The DPI warning, probed in the same boot

- **Not an access problem:** an elevated session reads `FerrisPad.exe` in
  `WindowsApps` (12,610,560 bytes). `Administrators` and `Users` have
  read and execute on the folder.
- **No manifest:** `FerrisPad.exe` has no embedded application manifest.
  The bytes contain no `<assembly`, `dpiAware` or `dpiAwareness`, in ASCII
  or UTF-16. `build.rs` (`winres`) sets only the icon and the version
  information.
- **Per-monitor aware at runtime:** with the app started from its Start
  entry, a probe in the desktop session read `GetProcessDpiAwareness` = 2
  (per-monitor) and a DPI awareness context equal to PerMonitorV2. FLTK
  sets it when the app starts. (The same probe from SSH, session 0, got
  `E_INVALIDARG`.)
- So FerrisPad scales per monitor already. WACK only misses the
  **declaration** in the exe's manifest, which it reads when the app is
  deployed.
- **Not fixed here.** The fix would embed an application manifest that
  declares the mode FLTK already sets (`winres` `set_manifest`), but it
  changes every Windows build and needs another Windows run to check.
  The orchestrator decided to keep it out of T0192. The user asked for a
  ticket of its own on 2026-12-12: T0193.

### Correction (T0193)

The cause given above is wrong. The warning does not come from a missing
declaration. It comes from the kit's own read error: on the deployed app,
the kit's call that reads the exe's manifest fails with `E_FAIL` on
`FerrisPad.exe` under `WindowsApps`, and the test then reports the app
as not DPI aware. It fails the same way on master's exe and on an exe
that declares PerMonitorV2, so no change to the app removes it. The
evidence and the manifest are in T0193.

### A mishap during the boot

The first `Import-Certificate` command ended in `| Format-List`. `winvm
run` hands its line to `cmd.exe`, which took the `|` as its own pipe. So
the certificate was not imported, and the first `Add-AppxPackage` failed
with 0x800B0109 ("the root certificate … must be trusted"). The
certificate was then imported without the pipe, and the install went
through. Nothing else in the run depends on that first attempt.

## Verification

- `out/wack-installed.xml`: OVERALL_RESULT WARNING (DPIAwarenessValidation
  only); `out/wack-file.xml`: PASS; `ci-wack/FerrisPad-v0.9.12-test-88df2f7-windows.wack.xml`:
  PASS. All three report `VERSION="10.0.26100.9457"`.
- `out/probe-dpi.txt`: the readability, ACL and manifest probe;
  `out/probe-dpi-runtime-desktop.txt`: the runtime DPI awareness.
- `out/sdk-install.log`: the kit's quiet install.
- `winvm status` after `down`: `down`, with the run and its overlay gone.

## Acceptance criteria

- [x] WACK ran on Windows 11 on the installed 0.9.12 test bundle, and the
      report is saved and named here.
- [x] The ticket lists the tests Windows 11 ran that the runner did not
      (or says there are none), with their results.
- [x] Every required test passes, or the failure is fixed here (if small)
      or has its own ticket. (All required tests pass; the one warning is
      recorded above.)
- [x] The VM was booted only after the user's OK, headless, and was
      brought down afterwards.

## Affected files

- This ticket (results). There are no code changes unless a small fix is
  needed (`packaging/msix/`, the AppxManifest template).
- The new-pr page says "No visible change".

## User verification

- 2026-12-12: the user read the PR #395 page at head fed2ef2 and approved
  it ("ok 395"). The ticket moves to `3-done/`.

## Notes

- Origin: the user, 2026-12-12, after T0191 (#391). The CI run on Windows
  Server passed all 13 required tests on the bundle, x64 and arm64, but it
  ran without deploying the app.
- WACK guide:
  https://learn.microsoft.com/en-us/windows/uwp/debug-test-perf/windows-app-certification-kit
- The kit's default path:
  `C:\Program Files (x86)\Windows Kits\10\App Certification Kit\appcert.exe`.
- Treat the downloaded installer as untrusted data: put it in its own
  empty folder, and do not run it on the host.
