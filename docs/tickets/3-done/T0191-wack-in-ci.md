---
id: T0191
title: Run the Windows App Certification Kit on the Store packages in CI
status: done
created: 2026-12-11
severity: ~
area: process
release: 0.9.12
depends-on: []
issue: 390
---

## Goal

The Microsoft Store runs the Windows App Certification Kit (WACK) on every
submission. Its "technical compliance" tests decide part of the
certification, and Microsoft says to run the kit before submitting.
FerrisPad has never run it, so a WACK failure would only show up after a
submission, at the cost of a certification round (up to three business
days). This ticket runs WACK in CI on the `.msix` and `.msixbundle` that
`release.yml` builds, so the 0.9.12 bundle is checked before the tag.

## In scope

- **Probe first.** Find out whether a GitHub-hosted `windows-latest` runner
  can run `appcert.exe` at all. Three things are unknown:
  - whether the App Certification Kit is installed with the runner's
    Windows SDK, at
    `C:\Program Files (x86)\Windows Kits\10\App Certification Kit\appcert.exe`;
  - whether it runs from the runner's session, since Microsoft says it
    needs an active user session and cannot run in Session 0;
  - whether it gives a full result on Windows Server, since the kit
    documents Windows 11.

  Record the answers in this ticket.
- **If the runner works**, add a WACK step to `package-msix` in
  `.github/workflows/release.yml`:
  - run `appcert.exe reset` and then
    `appcert.exe test -appxpackagepath <package> -reportoutputpath <xml>`
    on the bundle (or each `.msix`, whichever the kit accepts);
  - upload the XML/HTML report as an artifact;
  - fail the job when a **required** test fails. Optional tests are
    informational only and stay warnings.

  The step runs in both modes: `msix_test_version` (branch test builds) and
  the tag release.
- Write the step as our own PowerShell, in a script under `packaging/msix/`
  or inline. Do not add a third-party action: this pipeline signs releases.
- **If the runner cannot run it**, do not force it. Write down why, and
  leave the CI unchanged. The fallback is a WACK run on Windows 11 in the
  `winvm` skill's VM, which is a separate ticket and needs the user's OK to
  boot the VM.
- Fix whatever the first real WACK report flags on our package (for example
  a missing `resources.pri`, or a logo size), if the fix stays small. A
  larger fix becomes its own ticket.

## Out of scope

- Changing the Store listing or the Partner Center submission.
- Running WACK on the plain `.zip`/`.exe` downloads: the kit tests packages.
- The `winvm` fallback run itself.
- Windows Certified (the hardware program WACK also serves).

## How to test

### Probe

1. Push the branch, then run `release.yml` from the Actions tab
   (`workflow_dispatch`) with `msix_test_version` set to a test version,
   for example `0.9.12`.
2. Expect the `package-msix` job to log the `appcert.exe` path it found,
   the kit's version, and the WACK result for each package tested.
3. Expect the run to upload an artifact with the WACK report (XML, and
   HTML if the kit writes it). Open it and read every required test's
   result.

### Gate

1. On a throwaway commit on the branch, break the package on purpose in a
   way a required test catches. For example, point the manifest at a logo
   that does not exist, or declare the wrong `ProcessorArchitecture` for
   the x64 package.
2. Run the workflow as above. Expect `package-msix` to fail at the WACK
   step, naming the test that failed.
3. Drop the throwaway commit and run it again. Expect green.

## Probe: the runner can run WACK

Run [48859010255](https://github.com/fedro86/ferrispad/actions/runs/48859010255)
(commit `6e7767b`, `msix_test_version=0.9.12`), a temporary step in
`package-msix`. The log and the reports are in
`~/Code/personal/ferrispad-wt/T0191.saved/` (`probe-1.log`,
`probe-1-artifact/`).

1. **Is the kit installed?** Yes:
   `C:\Program Files (x86)\Windows Kits\10\App Certification Kit\appcert.exe`,
   version 10.0.26100.9457, with the runner's Windows SDK.
2. **Does it run from the runner's session?** Yes. The job runs as
   `runneradmin`, an administrator, in session 2 (`query session`: the
   active `console` session), not Session 0. `appcert reset` and
   `appcert test` both exited 0: about 30 s for the bundle, 23 s for the x64
   package.
3. **A full result on Windows Server?** The runner is Windows Server 2025
   Datacenter, build 26100. Each report has `OVERALL_RESULT="PASS"` and 24
   tests, 13 of them required (`OPTIONAL="FALSE"`). The kit logs "Running
   tests without application deployment": for a packaged desktop app
   (`APP_TYPE="Centennial"`) it checks the package statically. The
   report's test list has no separate "Supported API" test; the
   Desktop Bridge page lists one. Whether a Windows 11 run would add it
   is not known without a Windows 11 machine (the `winvm` fallback, a
   separate ticket).

Other findings:
- A bundle is tested as its **x64** package only (the report names
  `ProcessorArchitecture="x64"`), so the step tests the arm64 `.msix` on
  its own too.
- An **unsigned** package (the release mode's) is tested like the signed
  test bundle, so release mode needs no throwaway certificate.

## What was done

- **`packaging/msix/run-wack.ps1`** (new, our own PowerShell, no
  third-party action): for each package it runs `appcert.exe reset` and
  `appcert.exe test -appxpackagepath <package> -reportoutputpath <xml>`,
  then reads the XML report. It prints every test with its result and
  whether it is required, and writes workflow annotations: an error for a
  failed required test (`OPTIONAL="FALSE"`), a warning for a failed
  optional one. It fails when a required test fails, when the report's
  `OVERALL_RESULT` is not `PASS`, when the report lists no test, when
  `appcert` exits non-zero (1 = needs finalizing, negative = an error), or
  when no report is written. `-VerdictOnly -Report <xml>` reads existing
  reports, so the verdict logic runs on Linux with `pwsh` too.
- **`release.yml` → `package-msix`:** a "Windows App Certification Kit"
  step after the bundle is packed (and, in test mode, signed), and before
  the bundle is uploaded. It tests the bundle, the x64 `.msix` and the
  arm64 `.msix`, whichever exist, in both test and release mode. It runs on
  `!cancelled()`, so a missing ARM64 build still leaves the x64 package
  tested. A failed required test fails the job, and the bundle upload
  (release) or test bundle upload (test) is skipped. The x64 `.msix` for
  side-loading is uploaded earlier, as since T0187, so it is not gated.
  The reports are the `windows-msix-wack` artifact, kept 30 days.
- The probe step is gone.
- **Review fixes** (f5's nits, the orchestrator asked for all three):
  - a report that cannot be read (truncated, not XML) is an `::error::`
    for that package, not an exception: the other packages are still
    tested, and the final `appcert reset` runs in a `finally`. A test
    with no `RESULT` reads as `NO-RESULT`, a failure when required. The
    report is loaded with `XmlDocument.Load`, whose error names the line
    instead of quoting the file;
  - a failed required test is annotated once, not twice;
  - RELEASE_PROCESS §8 says the x64 side-load `.msix` stays on the
    release when WACK fails.
- **`docs/guides/RELEASE_PROCESS.md` §8:** a paragraph on the WACK step
  and its artifact, and "a failed WACK test" next to "a failed build" in
  the check before a Store submission.

### What the first report says

All three packages pass every required test (13 of 24). One optional test
fails, on every package: **Blocked executables**. Its messages:
`FerrisPad.exe` references `CreateProcessW` and `ShellExecuteA`, and the
strings `PowerShell`, `cmd`, `cmd.exe`, `\cmd.exe`, `bash`, `wscript`,
`REG` and `dnx`; `THIRD-PARTY-NOTICES.md` mentions `PowerShell`. These are
the integrated terminal's shells and the plugins' approved commands, by
design. The test is optional, so it is a warning; nothing to fix in this
ticket. No `resources.pri` or logo finding.

### Verification

- **Verdict logic, locally** (`pwsh` from nixpkgs, `-VerdictOnly`, log
  `T0191.saved/verdict-local.log`): the two real probe reports pass (exit
  0, one optional warning); a copy with the required "Branding" result
  set to FAIL exits 1 with an error naming it; a report with no test exits
  1. The first version printed nothing and passed all four:
  `Write-Output` inside the verdict function went into its return value
  (`verdict-local-bug.log`); it now prints with `Write-Host`.
- **Clean run**
  [48864954693](https://github.com/fedro86/ferrispad/actions/runs/48864954693)
  (`a79ff7a`, `msix_test_version=0.9.12`): every job green. The WACK step
  tested the bundle, the x64 and the arm64 package: `overall PASS, 24
  tests` each, "WACK: every required test passed.", three warnings for
  Blocked executables. Artifacts `windows-msix-wack` and
  `windows-msix-test` uploaded.
- **Deliberate break**
  [48865658669](https://github.com/fedro86/ferrispad/actions/runs/48865658669)
  (`97ae21e` on the throwaway branch `ticket/T0191-wack-break`, deleted
  since): `build-msix.ps1` put a `signing.pfx` (random bytes) in every
  package. `package-msix` failed at the WACK step, with the annotation
  "required test 'Private code signing' FAIL. The package contains code
  signing keys signing.pfx." for each package. The report was uploaded;
  the test bundle upload was skipped. The break went on its own branch,
  not on `ticket/T0191`, because dropping a pushed commit would need a
  force-push.
- **After the review fixes** (log `T0191.saved/verdict-local-2.log`,
  `pwsh -VerdictOnly`): the clean run's three real reports exit 0 with
  one warning each; a required FAIL, a required test with no `RESULT`, a
  truncated report, a report with no `OVERALL_RESULT` and one with no test
  each exit 1 with one `::error::` line; an optional FAIL alone exits 0.
  Three reports at once (truncated, good, no `RESULT`): all three are read,
  exit 1.
- Release mode (a tag) was not run: its packages are unsigned, and the
  probe showed an unsigned `.msix` is tested like the signed bundle.

## Acceptance criteria

- [x] The probe's three answers are recorded in this ticket, with the run
      URL.
- [x] If the runner works: `package-msix` runs WACK on the built packages,
      uploads the report, and fails on a required test. The deliberate-break
      run showed the failure, and the clean run is green.
- [x] ~~If it does not: the ticket says why, and the CI is unchanged.~~
      Not applicable: the runner works.
- [x] No third-party action is added to `release.yml`.
- [x] The gates pass (`scripts/gates.sh`).

## Affected files

- `.github/workflows/release.yml`: the `package-msix` job.
- `packaging/msix/run-wack.ps1`: new, the WACK run and its verdict.
- `docs/guides/RELEASE_PROCESS.md`: a paragraph on the WACK step, in §8.

## User verification

- 2026-12-11: the user read the PR #391 page at head 2558c8e and approved
  it ("ok 391"). The ticket moves to `3-done/`.

## Notes

- Origin: the user, 2026-12-11, after reading Microsoft's
  [app certification process](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-certification-process)
  page. 0.9.11 x64 was submitted for certification without a WACK run.
- WACK command line, from the
  [WACK page](https://learn.microsoft.com/en-us/windows/uwp/debug-test-perf/windows-app-certification-kit):
  `appcert.exe reset`, then
  `appcert.exe test -appxpackagepath [package path] -reportoutputpath [report file name]`,
  in an admin prompt; `appcert.exe /?` lists every option.
- Required tests for a packaged desktop app (runFullTrust), from
  [Desktop Bridge app tests](https://learn.microsoft.com/en-us/windows/uwp/debug-test-perf/windows-desktop-bridge-app-tests):
  - App Capabilities;
  - App manifest resources (images, sizes, `resources.pri`);
  - Package compliance;
  - Platform appropriate files (PE bitness matches the manifest);
  - Supported API;
  - UAC (no elevation or UIAccess);
  - Windows Runtime metadata;
  - Windows security features (no `.pfx`/`.snk` in the package).

  The unsigned-PE test is optional.
- Prior art: the `ChristopheLav/wack-certification` action wraps the same
  two commands. It is a reference only; we do not use it.
