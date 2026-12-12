---
id: T0193
title: Declare per-monitor DPI awareness in FerrisPad.exe's application manifest
status: done
created: 2026-12-12
severity: minor
area: process
release: 0.9.12
depends-on: []
issue: 396
---

## Goal

At runtime FerrisPad is per-monitor DPI aware: FLTK sets PerMonitorV2
when the app starts. But `FerrisPad.exe` carries no application manifest
(`build.rs`, with winres, embeds only the icon and the version info), so
nothing declares that mode. Microsoft recommends declaring it in the
manifest, so Windows knows the mode before the first window opens.

This ticket declares in the manifest the same mode FLTK already sets:
PerMonitorV2, plus `true/pm` for older Windows. Nothing a user sees
changes.

What it does and does not do for the Windows App Certification Kit
(WACK):

- **The package file (CI, T0191).** WACK now reads the declaration
  directly ("isDPIAwarenessSetToPerMonitorV2: True"). Before, the
  DPIAwarenessValidation test passed only through its fallback, which
  finds FLTK's `SetProcessDpiAwarenessContext` call in the exe.
- **The installed app (T0192).** The DPIAwarenessValidation WARNING
  stays. T0192 thought it came from the missing declaration; it does
  not. It is the kit's own error: on a deployed app, the kit's call that
  reads the exe's manifest fails with `E_FAIL` on `FerrisPad.exe` under
  `C:\Program Files\WindowsApps`, and the test then reports "not DPI
  Aware" without looking further. It fails the same way on master and
  on this branch, so no change to the app can remove it.

## In scope

- In `build.rs`, embed an application manifest with winres
  (`res.set_manifest(...)`). It declares only DPI awareness:
  - `<dpiAware>true/pm</dpiAware>` (Windows 8.1/10 before 1607);
  - `<dpiAwareness>PerMonitorV2</dpiAwareness>` (1607 and later).
  The mode must be the one FLTK sets at runtime, so behaviour does not
  change.
- Keep the manifest minimal: no `supportedOS`, `requestedExecutionLevel`
  or common-controls entries. Each one changes other behaviour.
- Check that FLTK's own call to set DPI awareness does not fail once the
  manifest has set it. Read the FLTK source that the `fltk` crate
  builds, and confirm in the VM.
- Run WACK on Windows 11 in winvm on the installed test bundle and on the
  bundle file, master and branch, and find where the installed-mode
  warning comes from.
- In the same boot, take screenshots of FerrisPad before (master) and
  after, at 100% and at the highest scale the VM's screen allows.

## Out of scope

- Any change to how FerrisPad scales, or to its fonts or layout.
- Manifest entries other than DPI awareness.
- The installed-mode WACK warning: it is the kit's error (see Goal).
  `packaging/msix/run-wack.ps1` is not changed.
- The other WACK finding, the optional "Blocked executables" test: it is
  expected, by design (T0191).

## How to test

### Locally

```bash
nix develop -c cargo test --test windows_manifest
```

Expect 9 passed: the manifest declares only DPI awareness, the mode is
PerMonitorV2, it has no `<?xml?>` declaration (winres would break it),
`build.rs` embeds it, the manifest is one well-formed element, the DPI
settings sit at the paths and on the namespaces Windows reads, the root
has `manifestVersion="1.0"`, and no comment holds "--". One more test
checks the tag walker itself on broken samples.

Mutants on the manifest, each one restored afterwards, all fail a test:

- `PerMonitorV2` → `PerMonitor`: `the_mode_is_per_monitor_v2` (left
  `"PerMonitor"`, right `"PerMonitorV2"`).
- `</windowsSettings>` deleted (malformed: Windows would refuse to start
  the exe): `the_manifest_is_well_formed` ("`</application>` closes
  `<windowsSettings>`") and `the_dpi_settings_sit_where_windows_reads_them`.
- A second, empty `<application><windowsSettings/></application>`;
  `<dpiAwareness>` moved out of `<windowsSettings>`; `<application>` on
  `asm.v1` instead of `asm.v3` (Windows would ignore the setting):
  `the_dpi_settings_sit_where_windows_reads_them`.
- "--" inside the comment (invalid XML): `the_comments_have_no_double_dash`.
- `manifestVersion="2.0"` (the side-by-side loader takes only 1.0):
  `the_manifest_version_is_1_0` (left `"2.0"`, right `"1.0"`).

### Build

1. `release.yml` `workflow_dispatch` with `msix_test_version` on the
   branch. Expect `package-msix` green: the CI WACK step (T0191) passes,
   DPIAwarenessValidation PASS for the bundle, x64 and arm64.
2. On the downloaded `FerrisPad.exe`, list the PE resources with
   `7zz l FerrisPad.exe`. Expect `.rsrc/MANIFEST/1` (960 bytes), and its
   text has exactly the two DPI entries. On master's exe there is no
   `MANIFEST` resource.

### On Windows 11 (winvm: each boot needs the user's OK)

1. Install the branch's test bundle and run
   `appcert.exe test -packagefullname <full name>`. Expect
   DPIAwarenessValidation WARNING, the same as master, and in the kit's
   trace the `E_FAIL` from its manifest read on the `WindowsApps` path.
2. Run `appcert.exe test -appxpackagepath <bundle>` (file mode, as in
   CI). Expect PASS, and in the trace
   "isDPIAwarenessSetToPerMonitorV2:True" for the branch (False for
   master, which passes through the API-call fallback).
3. In the desktop session, start FerrisPad and read
   `GetProcessDpiAwareness`. Expect 2 and PerMonitorV2, as on master.
4. Screenshots at 100% and 125%, master and branch. Expect the window
   area to be pixel-identical.

## Acceptance criteria

- [x] `FerrisPad.exe` embeds a manifest that declares PerMonitorV2 (plus
      `true/pm`), and nothing else.
- [x] WACK reads the declaration: in file mode (as in CI) the trace says
      "isDPIAwarenessSetToPerMonitorV2:True" for the branch. The
      installed-mode WARNING is shown to be the kit's `E_FAIL`, the same
      on master and branch. The reports and traces are saved and named
      here.
- [x] The runtime awareness is unchanged (2 / PerMonitorV2), and FLTK
      raises no error.
- [x] No visible change: 0 differing pixels in the window area, master vs
      branch, at 100% and 125%.
- [x] The CI WACK step (T0191) stays green, and `scripts/gates.sh` passes.
      The WACK run (48902024206) was on 01426b2; the later commits change
      only the manifest's comment, the tests and docs. The gates are green
      at every commit and in CI on the PR head.

## What was done

- `packaging/windows/FerrisPad.exe.manifest`: the manifest. It has only
  `<dpiAware>true/pm</dpiAware>` and
  `<dpiAwareness>PerMonitorV2</dpiAwareness>`, and a comment that says
  why the list is short. It has no `<?xml?>` declaration: winres writes
  each line into the resource with a space in front, and a declaration
  must be the first bytes.
- `build.rs`: `res.set_manifest(include_str!(...))` in the Windows block,
  and `cargo:rerun-if-changed` on the file.
- `tests/windows_manifest.rs`: nine tests on the file and on `build.rs`
  (see How to test). They run on every platform, since they read text.
  A small tag walker (a stack, comments removed, `<x/>` handled) checks
  that the manifest is well formed and that each element sits at its
  path, once, on its namespace. The Windows CI job only builds, so these
  tests are what catches a broken manifest before a release. This was
  asked for by the reviewer (f5), whose mutants of the structure survived
  the first four tests. Two more checks, the root's `manifestVersion` and
  "--" in a comment, followed f5's second pass; the orchestrator asked
  for them, since either edit would stop the exe from starting.
- **FLTK's own call** (fltk-sys 1.5.24,
  `cfltk/fltk/src/Fl_win32.cxx`, `open_display_platform`): it first reads
  the process's awareness with `GetProcessDpiAwareness`. When that is
  already per monitor (2), as the manifest makes it, FLTK only records it
  and calls no setter. So no second, conflicting call is made. In the VM
  the app started normally with the manifest and reported 2 /
  PerMonitorV2.

### Windows 11 run (one boot, 2026-12-12)

The boot was headless, with no network, and the VM was down at the end.
Windows 11 Pro 10.0.26200, kit 10.0.26100.9457 (the same as CI).

| Run | master (88df2f7) | branch (01426b2) |
|---|---|---|
| WACK, installed package | WARNING (DPIAwarenessValidation) | WARNING (DPIAwarenessValidation) |
| WACK, bundle file | PASS (via the API-call fallback) | PASS ("isDPIAwarenessSetToPerMonitorV2:True") |
| `GetProcessDpiAwareness` | 2, PerMonitorV2 | 2, PerMonitorV2 |
| `GetDpiForWindow` at 100% / 125% | 96 / 120 | 96 / 120 |
| Window pixels, master vs branch | | 0 differ at 100% and at 125% |

- **The installed-mode warning.** The kit's trace for the installed run
  shows an `E_FAIL` "Infrastructure" exception from its manifest-reading
  call on `C:\Program Files\WindowsApps\…\FerrisPad.exe`. The test then
  logs "not DPI Aware" and ends in WARNING. The trace is the same for
  master and branch. In file mode the kit extracts the package to a temp
  folder, the same call works there, and it reads the branch's
  PerMonitorV2.
- **Screenshots.** Only the taskbar clock differs between the master and
  branch shots. The window area (680×530 at +80+60) is pixel-identical at
  100% and at 125%.
- **Why not 150%.** The VM's screen is 1280×800, and Windows offers at
  most 125% on it: asking for one, two, three or four steps above 100%
  all gave 120 DPI (`out/scale-try.txt`). 150% would need a second boot
  with a larger screen; the user decided (2026-12-12) that 125% with
  identical pixels is the evidence.

## Verification

All in `~/Code/personal/ferrispad-wt/T0193.saved/`:

- `manifest-check.txt`: the PE resources of the branch and master exes
  (`MANIFEST/1` on the branch only) and the embedded text.
- `ci-wack/`: CI's WACK reports for run 48902024206 on 01426b2 (bundle,
  x64, arm64): PASS, DPIAwarenessValidation PASS.
- `out/wack-installed.xml`, `out/wack-installed-2.xml` (branch) and
  `out/wack-installed-master.xml`: WARNING, DPIAwarenessValidation only.
  `out/wack-file.xml` (branch) and `out/wack-file-master.xml`: PASS.
- `out/trace-dpi-installed.txt`, `out/trace-dpi-installed-master.txt`:
  the `E_FAIL` from the kit. `out/trace-dpi-file.txt`,
  `out/trace-dpi-file-master.txt`: True for the branch, False plus the
  API-call fallback for master.
- `out/probe-{master,branch}-{100,125}.txt`: runtime awareness and DPI.
- `test-manifest-structure.log`: the 7 tests green;
  `mutants-M8-M11.log`: the four structure mutants, each failing;
  `mutants-M14-M18.log`: the 9 tests green, then the "--" and
  `manifestVersion` mutants, each failing.
- `montage/ferrispad-100-compare.png`, `montage/ferrispad-125-compare.png`:
  master | branch; `montage/diff-100.png`, `montage/diff-125.png`: the
  pixel differences (the clock only).

## Affected files

- `packaging/windows/FerrisPad.exe.manifest` (new): the manifest.
- `build.rs`: embeds it.
- `tests/windows_manifest.rs` (new): its tests.
- `docs/tickets/3-done/T0192-wack-on-windows-11.md`: a short "Correction
  (T0193)" note on the warning's cause (the user's decision, 2026-12-12).

## User verification

- 2026-12-12: the user read the PR #397 page at head 535c37c and approved
  it ("ok 397"). The ticket moves to `3-done/`.

## Notes

- Origin: T0192 (2026-12-12). The user asked for this ticket on
  2026-12-12, and on the same day, after the run above, decided to keep
  it with the goal rewritten to the facts, with no second boot.
- `packaging/msix/run-wack.ps1` (T0191) counts a required test that
  ends in WARNING as a failure. DPIAwarenessValidation is required
  (`OPTIONAL="FALSE"`), so if CI ever ran WACK on a deployed package, the
  kit's `E_FAIL` warning would turn the job red. CI does not see it today
  because it tests the package file without deployment. T0193 does not
  change `run-wack.ps1`.
- `build.rs` embeds the resources under `#[cfg(target_os = "windows")]`,
  which is the build host's OS, not the target's. So the release builds,
  made on Windows runners, get the manifest; the local cross-build from
  Linux in `scripts/build-releases.sh` (`x86_64-pc-windows-gnu`) gets
  neither the manifest nor the icon. That is older than this ticket for
  the icon, and harmless for DPI: FLTK sets the mode at runtime.
- Microsoft: "Setting the default DPI awareness for a process"
  (https://learn.microsoft.com/en-us/windows/win32/hidpi/setting-the-default-dpi-awareness-for-a-process).
