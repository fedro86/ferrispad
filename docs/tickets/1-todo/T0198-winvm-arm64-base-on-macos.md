---
id: T0198
title: Build and verify the winvm ARM64 base on the Apple Silicon Mac, then run FerrisPad's windows-arm64 build in it
status: todo
created: 2026-12-12
severity: ~
area: process
release: 0.9.12
depends-on: [T0195]
issue: ~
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

- [ ] `build-base` on the Mac ends "base ready", with the verification
      boot's checks logged.
- [ ] `up`/`run`/`put`/`get`/`shot`/`down` work against the ARM64 base;
      `%PROCESSOR_ARCHITECTURE%` is `ARM64`.
- [ ] FerrisPad's `windows-arm64` build shows its window in the shot.
- [ ] SKILL.md's macOS screen size and cost figures are measured values,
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
