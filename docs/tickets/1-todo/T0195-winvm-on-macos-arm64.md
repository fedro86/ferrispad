---
id: T0195
title: Run the winvm Windows test VM on an Apple Silicon macOS host
status: todo
created: 2026-12-12
severity: ~
area: process
release: 0.9.12
depends-on: []
issue: 399
---

## Goal

`.claude/skills/winvm/winvm.sh` gives a session a throwaway, headless
Windows 11 machine (`up`, `run`, `put`, `get`, `shot`, `launch`, `focus`,
`scenario`, `montage`, `fetch-build`, ...). It assumes a Linux x86_64 host
with KVM. On the Apple Silicon Mac that development moves to, x86_64
Windows would be fully emulated (QEMU TCG) and unusable. Windows 11
**ARM64** under QEMU with Apple's Hypervisor framework (`-accel hvf`) runs
at near-native speed, runs FerrisPad's `windows-arm64` build natively and
its x64 build through Windows' own emulation.

After this ticket, `winvm.sh` works on a macOS arm64 host with an ARM64
base, keeping every command and every barrier it has on Linux.

## In scope

- A host profile picked from `uname -s`/`uname -m`: on Darwin/arm64,
  `qemu-system-aarch64 -M virt -accel hvf`, the edk2 aarch64 firmware,
  ramfb (or another display QMP `screendump` can read), the absolute
  pointer and keyboard, NVMe or virtio storage, a NIC Windows ARM64 can
  drive (virtio-net with the virtio-win ARM64 driver on the unattend CD,
  if needed), swtpm TPM 2.0. The Linux x86_64 profile is unchanged.
- macOS host gaps: no `setsid` (one process group must still hold swtpm
  and QEMU, and `down` must still kill all of it), no GNU `timeout`,
  BSD `stat`/`sed`/`mktemp`/`sha256sum`, bash 3.2 (use the bash on PATH,
  5.3 from Homebrew, or stay 3.2-safe). Tools come from Homebrew or nix;
  say which and how a fresh Mac gets them.
- The unattend path for the ARM64 ISO (`build-base --iso <arm64 iso>`):
  edition by name, no product key, the same account, OpenSSH (an ARM64 or
  x64 MSI, pinned by version and sha256), no BitLocker, the same
  verification boot and `password_scan`.
- `--selftest` green on macOS, every barrier checked there too (no display
  except `up --view`'s Unix-socket VNC, cleared environment, one process
  group, `restrict=on` network, overlay deleted on `down`).
- SKILL.md documents the macOS host: requirements, the measured cost
  (build time, `up` time, disk), and what differs from x86_64 Windows.

## Out of scope

- Building the ARM64 base end to end needs the user's Windows 11 ARM64 ISO.
  If the ISO is not at hand when the port is done, the build-and-verify run
  and the FerrisPad smoke scenario become the follow-up ticket's work; the
  ticket says which.
- The Linux x86_64 path's behaviour.
- Agents still never call `view`.

## How to test

On the Mac, from the checkout:

```bash
W=.claude/skills/winvm/winvm.sh
$W --selftest                     # every barrier "ok"; exit 0
$W print-cmd up                   # qemu-system-aarch64 ... -accel hvf ..., no display
$W build-base --iso ~/Downloads/<Win11 ARM64>.iso   # unattended, then the verification boot
$W up && $W run ver && $W shot /tmp/winvm-mac/desktop.png && $W down
$W status                         # down, nothing left (pgrep qemu/swtpm empty)
```

- `run ver` prints `Microsoft Windows [Version 10.0.2xxxx...]` and exits 0;
  `run "echo %PROCESSOR_ARCHITECTURE%"` prints `ARM64`.
- The shot shows the logged-on desktop.
- The FerrisPad `windows-arm64` release build runs: `put` it in, `launch`
  it, `wait-window FerrisPad`, `shot`.
- On Fedora (`ssh fedora`), `$W --selftest` still passes.

## Acceptance criteria

- [ ] `--selftest` green on macOS arm64 and on Linux x86_64.
- [ ] A macOS run never shows a window on the Mac's screen.
- [ ] `up`/`run`/`put`/`get`/`shot`/`down` work on macOS against an ARM64
      base (or the follow-up ticket is named, with the reason).
- [ ] SKILL.md updated for the macOS host.

## Affected files

- `.claude/skills/winvm/winvm.sh`
- `.claude/skills/winvm/autounattend.xml.in`, `winvm-setup.ps1` (if the
  ARM64 install needs it)
- `.claude/skills/winvm/SKILL.md`

## Notes

- Mac: M1 Pro, 10 cores, 16 GB RAM. Give the guest 4 vCPU and 4–6 GB.
- The existing x64 base lives on Fedora at `~/.local/share/winvm/` and is
  not moved: an x64 base is useless under HVF.
- Windows 11 ARM64 may want TPM 2.0 and Secure Boot; if Secure Boot with
  Microsoft's keys is not available for the aarch64 firmware, say what the
  install needed instead.
