---
id: T0198
title: Build and verify the winvm ARM64 base on the Apple Silicon Mac, then run FerrisPad's windows-arm64 build in it
status: done
created: 2026-12-12
severity: ~
area: process
release: 0.9.12
depends-on: [T0195]
issue: 404
---

## Goal

T0195 ported `.claude/skills/winvm/winvm.sh` to an Apple Silicon macOS host
(the `darwin-arm64` profile: `qemu-system-aarch64 -M virt -accel hvf`, an
ARM64 Windows 11 guest). Everything that did not need Windows was checked
there. The Windows 11 ARM64 ISO was not available, so the end-to-end run
is this ticket's work: build the base, pass the verification boot, use a
run, and see FerrisPad's `windows-arm64` build on it.

## In scope

- `build-base --iso <Windows 11 ARM64 ISO>` on the Mac, through the
  verification boot (SSH, no BitLocker, `password_scan`, password check,
  Winlogon check, console session). Fix in `winvm.sh`,
  `autounattend.xml.in` or `winvm-setup.ps1` whatever the ARM64 install
  needs. These were written but never run against Windows: Setup booting
  from the USB CD-ROMs (`usb-bot` + `scsi-cd`), the unattend found on
  them, NetKVM from virtio-win 0.1.302 installed by `pnputil`, and the
  ARM64 OpenSSH MSI.
- The smoke run: `up`, `run ver`, `run "echo %PROCESSOR_ARCHITECTURE%"`,
  `put`, `get`, `shot`, `down`, `status`.
- FerrisPad's `windows-arm64` build in a run: the 0.9.11 release asset
  `FerrisPad-…-windows-arm64.exe` (downloaded on the host) or `fetch-build`,
  then `put`, `launch`, `wait-window FerrisPad`, `shot`.
- SKILL.md's *macOS host* section: replace "the size Windows keeps is
  measured in T0198" (under *The screen*) with the screen size Windows
  keeps on ramfb, and the *Cost* paragraph's "Not measured yet" with the
  Windows build used and the measured figures: the base's disk size,
  `build-base`'s time, `up`'s time to SSH and `down`'s time.

## Out of scope

- The Linux x86_64 profile (unchanged by T0195; its base on Fedora is not
  touched).
- Downloading Windows: the user provides the ISO.
- `view`: agents never call it.

## How to test

On the Mac, from the checkout, with the user's ISO:

```bash
W=.claude/skills/winvm/winvm.sh
$W --selftest                                       # exit 0, every line "ok"
$W build-base --iso ~/Downloads/<Win11 ARM64>.iso   # ends "base ready: …"
$W up && $W run ver                                 # Microsoft Windows [Version 10.0.2xxxx…], exit 0
$W run "echo %PROCESSOR_ARCHITECTURE%"              # ARM64
echo hi > /tmp/winvm-mac/in.txt && $W put /tmp/winvm-mac/in.txt 'C:\t\in.txt' && $W get 'C:\t\in.txt' /tmp/winvm-mac/out.txt && cmp /tmp/winvm-mac/in.txt /tmp/winvm-mac/out.txt
$W shot /tmp/winvm-mac/desktop.png                  # the logged-on desktop
$W put <FerrisPad-…-windows-arm64.exe> 'C:\app\FerrisPad.exe' && $W launch 'C:\app\FerrisPad.exe' && $W wait-window FerrisPad 60 && $W shot /tmp/winvm-mac/ferrispad.png
$W down && $W status                                # "down"; pgrep -fl 'qemu|swtpm' prints nothing
```

No window appears on the Mac's screen at any point.

## Acceptance criteria

- [x] `build-base` on the Mac ends "base ready", with the verification
      boot's checks logged.
- [x] `up`/`run`/`put`/`get`/`shot`/`down` work against the ARM64 base;
      `%PROCESSOR_ARCHITECTURE%` is `ARM64`.
- [x] FerrisPad's `windows-arm64` build shows its window in the shot.
- [x] SKILL.md's macOS screen size and cost figures are measured values,
      with no "measured in T0198" or "Not measured yet" left.

## Affected files

- `.claude/skills/winvm/SKILL.md`
- `.claude/skills/winvm/winvm.sh`, `autounattend.xml.in`,
  `winvm-setup.ps1` (only if the ARM64 install needs it)

## Notes

- Mac: M1 Pro, 10 cores, 16 GB RAM; the guest gets 4 vCPU and 6 GB.
- The pinned downloads (ARM64 OpenSSH MSI, virtio-win ISO) are already
  cached in `~/.local/share/winvm/cache` on the Mac.
- ramfb boots at 800x600 in the firmware. The size Windows keeps is to be
  seen, and goes into SKILL.md.

## What was done

- **No script changes needed.** T0195's `darwin-arm64` profile in
  `winvm.sh`, `autounattend.xml.in`, `winvm-account.ps1`,
  `winvm-setup.ps1` and `winvm-scan.ps1` ran end to end against real
  Windows 11 ARM64 on the first attempt with zero fixes. Setup booted
  from the USB CD-ROM (`usb-bot` + `scsi-cd`), read `autounattend.xml`
  from the second USB CD, installed to NVMe, created the `winvm`
  administrator with a random password, installed the signed NetKVM
  driver from `virtio-win-0.1.302.iso` via `pnputil` (`Red Hat VirtIO
  Ethernet Adapter (Up)`), installed `OpenSSH-ARM64-v10.4.0.0.msi`
  (`status: 0`, `sshd: Running`), confirmed BitLocker `Fully Decrypted`,
  removed the unattend copies/logs, shut down, and passed every
  verification-boot check (`password_scan` hit only the canary across
  630 read / 57 skipped files, `password_check` returned
  `password=True empty=False/1326`, `winlogon_check` returned
  `DefaultUserName=winvm AutoLogonCount=0x0 AutoAdminLogon=1
  DefaultPassword=absent`, console session active).
- **Windows build recorded.** The ISO
  `Windows11_Client_arm64_en-us_26300_9457.iso` (8.5 GB, volume
  `CCCOMA_A64FRE_EN-US_DV9`) installed **Windows 11 Pro 26H2**, `ver` =
  `Microsoft Windows [Version 10.0.26300.9457]` (`DisplayVersion=26H2`,
  `CurrentBuild=26300`, `UBR=9457`,
  `BuildLabEx=26100.1.arm64fre.ge_release.240331-1435`,
  `OSArchitecture: ARM 64-bit Processor`). On the guest,
  `reg query "HKLM\SOFTWARE\Microsoft\WindowsSelfHost\Applicability"`
  exits 0 with empty output: the key exists, with no flighting values
  (no `EnablePreviewBuilds`, `BranchName` or `Ring`), and there is no
  Insider watermark on the desktop. Together with `DisplayVersion=26H2`,
  `CurrentBuild=26300`, `UBR=9457` and
  `BuildLabEx=26100.1.arm64fre.ge_release.240331-1435`, this confirms
  the General Availability (GA) retail Windows 11 26H2 release (shipped
  September 2026), not an Insider/preview build. It matches what
  Windows 11 26H2 users run — one annual release ahead of the Fedora
  x64 base's 25H2 build `26200` on the same `ge_release` servicing
  branch.
- **Smoke run and FerrisPad `windows-arm64`.** Verified `up`, `run ver`,
  `run "echo %PROCESSOR_ARCHITECTURE%"` (`ARM64`), `put`/`get`/`cmp`,
  `shot` (desktop at `800x600`, `Program Manager 0,0,800,600`), `down`
  and `status`. Because the `0.9.11` GitHub release shipped only
  `windows-x64` (Windows ARM64 packaging landed after `0.9.11`, for
  `0.9.12`), fetched the `master` CI release artifact
  `FerrisPad-v0.9.11-dev.88df2f7-windows-arm64.exe` (`PE32+ executable
  (GUI) Aarch64, for MS Windows`) via `winvm.sh fetch-build`
  (`WINVM_FETCH_WORKFLOW=release.yml`,
  `WINVM_FETCH_ARTIFACT=windows-bin-arm64`, run `48896682466` for
  `88df2f7e3bb67a4cdd1e17f692c4c32be42d181d`,
  `sha256:0dc063a2fc8eb2f6609f93a758282f2e773f897ef20b7101f79ae8e4bcf61d76`).
  `put`, `launch`, `wait-window FerrisPad 60` (`win FerrisPad
  92,41,748,560`), `shot` (Start page cleanly rendered at `800x600` with
  menu bar, buttons, cards, status bar and taskbar icon), `focus
  FerrisPad` (`active=FerrisPad:FerrisPad focus=FerrisPad:FerrisPad`)
  and `close '^FerrisPad$'` all succeeded.
- **Measured figures added to `SKILL.md`.** Replaced both T0198
  placeholders under *macOS host (Apple Silicon)*: screen size `800x600`
  on `ramfb`, Windows build `10.0.26300.9457` (26H2 GA), base disk size
  `12.4 GiB` (`13,294,960,640` bytes; `sha256: 8be7c96a…`), `build-base`
  `46 min` (`46m 54s` wall with `WINVM_MEM=4G` on M1 Pro), `up` `21 s`
  to SSH (`21.10–21.82 s` wall across two runs), `down` under `1 s`
  (`0.06–0.10 s`), run overlay `~110 MB` (short SSH run) to `~1.0 GB`
  (GUI run).
- **Homebrew packages installed:** none (all required formulae were
  already present).

## Verification recipe (as run)

On the Apple Silicon Mac (M1 Pro, 10 cores, 16 GB RAM, `WINVM_MEM=4G`):

```bash
W=.claude/skills/winvm/winvm.sh
$W --selftest                                       # 71 "ok" lines, exit 0
WINVM_MEM=4G $W build-base --iso ~/Downloads/Windows11_Client_arm64_en-us_26300_9457.iso
                                                    # booted from ISO (55177216 bytes),
                                                    # NetKVM + OpenSSH 10.4.0.0 installed,
                                                    # password scan/check + winlogon + console ok,
                                                    # "base ready: ~/.local/share/winvm/base (46 min)" (2814 s)
$W verify-base                                      # base unchanged: 8be7c96a6d14c733e3242a5a54f10121cf3dcee7c40f06b8db6fe90b24a67d32
WINVM_FETCH_WORKFLOW=release.yml WINVM_FETCH_ARTIFACT=windows-bin-arm64 \
  $W fetch-build 88df2f7e3bb67a4cdd1e17f692c4c32be42d181d /tmp/winvm-mac/arm64-build
                                                    # run 48896682466, PE32+ executable (GUI) Aarch64
WINVM_MEM=4G $W up                                  # ssh on 127.0.0.1:22200 (21 s)
$W run ver                                          # Microsoft Windows [Version 10.0.26300.9457]
$W run "echo %PROCESSOR_ARCHITECTURE%"              # ARM64
echo hi > /tmp/winvm-mac/in.txt && $W put /tmp/winvm-mac/in.txt 'C:\t\in.txt' \
  && $W get 'C:\t\in.txt' /tmp/winvm-mac/out.txt && cmp /tmp/winvm-mac/in.txt /tmp/winvm-mac/out.txt
$W shot /tmp/winvm-mac/desktop.png                  # 800x600 logged-on desktop
$W put /tmp/winvm-mac/arm64-build/windows-bin-arm64/FerrisPad-v0.9.11-dev.88df2f7-windows-arm64.exe 'C:\app\FerrisPad.exe'
$W launch 'C:\app\FerrisPad.exe' && $W wait-window FerrisPad 60
                                                    # win FerrisPad 92,41,748,560
$W shot /tmp/winvm-mac/ferrispad.png                # 800x600 Start page, taskbar icon visible
$W focus FerrisPad 10 && $W foreground              # fg FerrisPad active=FerrisPad:FerrisPad focus=FerrisPad:FerrisPad
$W close '^FerrisPad$' && $W down && $W status      # down in 0.10 s; status "down"; pgrep qemu/swtpm empty
```

Second `up` / `down` cycle: `up` `21 s` (`21.10 s` wall, overlay `112M`),
`down` `0.06 s`, `status` `down`, `pgrep -fl 'qemu|swtpm'` empty. No
window opened on the Mac's screen at any point.

## User verification

Verified by the user on 2026-12-13, on PR #407, who gave explicit
consent to merge it the same day.
