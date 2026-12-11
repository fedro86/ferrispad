---
id: T0193
title: Declare per-monitor DPI awareness in FerrisPad.exe's application manifest
status: review
created: 2026-12-12
severity: minor
area: process
release: 0.9.12
depends-on: []
issue: 396
---

## Goal

T0192 ran the Windows App Certification Kit (WACK) on Windows 11 on the
installed 0.9.12 test bundle. The 13 required tests passed, but the run
ends in an overall WARNING. The one test that warns is
"DPIAwarenessValidation" (High-DPI support): "The app … is not DPI Aware".

At runtime FerrisPad **is** per-monitor DPI aware. FLTK sets it at
startup: in T0192's probe, `GetProcessDpiAwareness` returned 2, with the
context PerMonitorV2. But `FerrisPad.exe` carries no application manifest:
`build.rs` (winres) embeds only the icon and the version info. So nothing
declares that awareness, and WACK warns on the missing declaration.

This ticket declares in the manifest the same mode FLTK already sets. The
Store package's WACK run then has no warning, and Windows knows the mode
before the first window opens.

## In scope

- In `build.rs`, embed an application manifest with winres
  (`res.set_manifest(...)` or `set_manifest_file`). It declares only DPI
  awareness:
  - `<dpiAware>true/pm</dpiAware>` (Windows 8.1/10 before 1607);
  - `<dpiAwareness>PerMonitorV2</dpiAwareness>` (1607 and later).
  The mode must be the one FLTK sets at runtime, so behaviour does not
  change.
- Keep the manifest minimal. Do not add `supportedOS`, `requestedExecutionLevel`
  or common-controls entries unless WACK or a test shows they are needed:
  each one changes other behaviour. If one is needed, say why in this
  ticket.
- Check that FLTK's own call to set DPI awareness does not fail or log
  once the manifest has set it (Windows rejects a second, different
  setting). Read the FLTK source that the `fltk` crate builds, and confirm
  in the VM.
- Run WACK on Windows 11 in winvm, on the installed test bundle, the same
  way as T0192 (its steps are in
  `~/Code/personal/ferrispad-wt/T0192.saved/`). It must show no
  DPIAwarenessValidation warning.
- In the same boot, take screenshots of FerrisPad at 100% and at 150%
  scaling, before (the master bundle) and after. The look and the scaling
  must be the same.

## Out of scope

- Any change to how FerrisPad scales, or to its fonts or layout.
- Manifest entries other than DPI awareness (see above).
- The other WACK finding, the optional "Blocked executables" test: it is
  expected, by design (T0191).

## How to test

### Build

1. `release.yml` `workflow_dispatch` with `msix_test_version` on the
   branch. Expect `package-msix` green: the CI WACK step (T0191) still
   passes.
2. On the downloaded `FerrisPad.exe`, check that the manifest is embedded:
   for example, `strings -el FerrisPad.exe | grep -i dpiAwareness` (or
   `7zz l` on the PE resources). Expect `PerMonitorV2`. On master, expect
   nothing.

### On Windows 11 (winvm: ask the orchestrator first; the user OKs each boot)

1. Install the branch's test bundle, as in T0192, and run
   `appcert.exe test -packagefullname <full name>`. Expect no
   DPIAwarenessValidation warning; OVERALL_RESULT is PASS, or WARNING only
   from optional tests that already warn in CI.
2. In the desktop session, start FerrisPad and read
   `GetProcessDpiAwareness`. Expect 2 (per-monitor), as on master.
3. Screenshots at 100% and 150% scaling, master and branch. Expect them
   to be the same.

## Acceptance criteria

- [ ] `FerrisPad.exe` embeds a manifest that declares PerMonitorV2 (plus
      `true/pm`), and nothing else unless justified here.
- [ ] WACK on the installed package, on Windows 11, shows no
      DPIAwarenessValidation warning. The report is saved and named here.
- [ ] The runtime awareness is unchanged (2 / PerMonitorV2), and FLTK
      raises no error.
- [ ] Screenshots at 100% and 150%: no visible change.
- [ ] The CI WACK step (T0191) stays green, and `scripts/gates.sh` passes.

## Affected files

- `build.rs`: the manifest.
- Possibly `packaging/windows/FerrisPad.exe.manifest` (or similar), if the
  manifest lives in its own file.

## Notes

- Origin: T0192 (2026-12-12). The evidence is in
  `~/Code/personal/ferrispad-wt/T0192.saved/`: `out/wack-installed.xml`
  and `out/probe-dpi*.txt`.
- The user asked for this ticket on 2026-12-12. WACK lists the finding as
  a warning, not a failure. Whether it affects Store certification is not
  known.
- `packaging/msix/run-wack.ps1` (T0191) counts a required test that
  ends in WARNING as a failure. DPIAwarenessValidation is required
  (`OPTIONAL="FALSE"`), so if CI ever ran WACK on a deployed package, this
  warning would turn the job red. CI does not see it today because it
  tests the package file without deployment. T0193 removes the warning;
  it does not change `run-wack.ps1`.
- Microsoft: "Setting the default DPI awareness for a process"
  (https://learn.microsoft.com/en-us/windows/win32/hidpi/setting-the-default-dpi-awareness-for-a-process).
