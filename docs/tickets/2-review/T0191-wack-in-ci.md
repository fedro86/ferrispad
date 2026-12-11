---
id: T0191
title: Run the Windows App Certification Kit on the Store packages in CI
status: review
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

## Acceptance criteria

- [ ] The probe's three answers are recorded in this ticket, with the run
      URL.
- [ ] If the runner works: `package-msix` runs WACK on the built packages,
      uploads the report, and fails on a required test. The deliberate-break
      run showed the failure, and the clean run is green.
- [ ] If it does not: the ticket says why, and the CI is unchanged.
- [ ] No third-party action is added to `release.yml`.
- [ ] The gates pass (`scripts/gates.sh`).

## Affected files

- `.github/workflows/release.yml`: the `package-msix` job.
- `packaging/msix/` (a new script, if the step is not inline).
- `docs/guides/RELEASE_PROCESS.md`: one line on the WACK report, if the
  step lands.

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
