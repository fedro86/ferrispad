---
id: T0195
title: Run the winvm Windows test VM on an Apple Silicon macOS host
status: done
created: 2026-12-12
severity: ~
area: process
release: 0.9.12
depends-on: [T0194]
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

- [x] `--selftest` green on macOS arm64 and on Linux x86_64.
- [x] A macOS run never shows a window on the Mac's screen.
- [x] (follow-up named: T0198) `up`/`run`/`put`/`get`/`shot`/`down` work on macOS against an ARM64
      base (or the follow-up ticket is named, with the reason).
- [x] SKILL.md updated for the macOS host.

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

## What was done

- **Host profile.** `winvm.sh` picks `linux-x86_64` or `darwin-arm64`
  from `uname` (`set_profile`). The x86_64 QEMU command line moved
  unchanged into `qemu_args_x86_64`. `qemu_args_arm64` uses
  `-machine virt,accel=hvf,highmem=on,gic-version=3 -cpu host`. The
  firmware is the edk2 aarch64 build from Homebrew's qemu
  (`share/qemu/edk2-aarch64-code.fd`, `edk2-arm-vars.fd`; no Secure Boot
  keys). The devices: NVMe disk, both CDs as `usb-bot` + `scsi-cd`, a
  USB keyboard and tablet, `ramfb`, swtpm on
  `tpm-tis-device,ppi=off` (hvf refuses the PPI's RAM region, which is
  not 16 KiB-aligned: `HV_BAD_ARGUMENT`), and `virtio-net-pci`. The
  barrier options (`-nodefaults`, `-display none`, QMP on the run's
  socket, the single `127.0.0.1` forward, `restrict=on`) are shared by
  both profiles.
- **The ARM64 guest's downloads**, on the host and pinned. OpenSSH
  `OpenSSH-ARM64-v10.4.0.0.msi` (sha256 `75fa139d…`, GitHub's asset
  digest). virtio-win 0.1.302 (sha256 `303f7ae4…`): its `NetKVM\w11\ARM64`
  folder goes on the unattend CD. It is Microsoft-signed (Windows
  Hardware Compatibility Publisher), and `winvm-setup.ps1` installs it
  with `pnputil` before sshd. `autounattend.xml.in` takes
  `processorArchitecture` from `@ARCH@` (amd64/arm64).
- **macOS gaps.** Under `/bin/bash` 3.2 the script re-runs itself with
  Homebrew's bash. perl stands in for `setsid` (launcher), `timeout`
  (run/put/get) and `flock` (the self-test's QMP stub). `shasum -a 256`
  replaces `sha256sum -c`. BSD `script` is used for the `view` TTY test.
  `$EPOCHREALTIME` replaces `date +%N`. The BOM is stripped
  byte-wise for BSD sed, `ps` stands in for `/proc` in `close_viewer`, and
  `pgrep -a` is replaced. A run folder too long for macOS's 104-byte
  socket paths is refused with a message. `view` takes `vncviewer` from
  PATH (`brew install tiger-vnc`); a Mac shell has a desktop unless it
  came in over SSH.
- **Self-test.** It checks both profiles' QEMU command lines on either
  host. It also checks that the time limit exits 124, and that the pins
  for both OpenSSH MSIs and virtio-win are set.
- **SKILL.md.** The *macOS host (Apple Silicon)* section covers the
  requirements, what differs, and the cost (still to be measured, T0198).

Homebrew formulae installed on the Mac: `qemu`, `swtpm`, `xorriso`, `socat`
(bash was already there).

## Not done here: the follow-up T0198

No Windows 11 ARM64 ISO was available, and agents do not download
Windows. So `build-base`, the verification boot, the smoke run and
FerrisPad's `windows-arm64` build in a run are
`docs/tickets/1-todo/T0198-winvm-arm64-base-on-macos.md`, together with
the measured costs and the screen size in SKILL.md.

## Verification recipe (as run)

On the Mac (`brew install bash qemu swtpm xorriso socat`):

```bash
W=.claude/skills/winvm/winvm.sh
$W --selftest            # 71 "ok" lines, "selftest: all barriers in place", exit 0 (64 before the review fixes)
for m in display fwd disk env net setsid; do WINVM_SELFTEST_MUTATE=$m $W --selftest >/dev/null; echo "$m $?"; done
                         # every seam: exit 1 (display 9 FAIL, fwd 4, disk 2, env 1, net 4, setsid 1)
$W print-cmd up          # "# profile darwin-arm64", env -i … perl -e 'use POSIX …setsid…' bash -c …,
                         # qemu-system-aarch64 … -machine virt,accel=hvf,… -display none …, no -vnc
$W print-cmd build x.iso # plus two usb-bot/scsi-cd CD-ROMs, bootindex=0 on the ISO
```

A firmware-only boot through the real `start_vm`/`stop_group`, with a
1 GB empty disk and a small ISO. The firmware reached the UEFI shell at
800x600 (QMP `screendump`), and its mapping table showed the NVMe disk
and the USB CD-ROM. The CD read 47 KB. The group held qemu and swtpm, and
after `stop_group` nothing was left.

On Fedora (`ssh fedora`, the script copied to a temporary folder, the
checkout and the base untouched):
`--selftest` gives 69 "ok" (the two macOS-only message checks do not
run there) and exit 0; every mutation seam exits 1.
`diff <(master's winvm.sh print-cmd X) <(this one's)` for up, build and
view: the QEMU command line is identical. The only differences are the new
`# profile linux-x86_64` line and the launcher, which is now perl's
`POSIX::setsid` in place of util-linux's `setsid` (review item 4). The rendered
`autounattend.xml` for amd64 differs from master's only in its comment.

Gates: `scripts/gates.sh` on the Mac (T0194's container), green
(fmt, clippy, 1092 tests passed), 42 s warm.

## Review fixes (PR #401, CHANGES REQUESTED)

The reviewer found defects that this branch introduced. Each one got a
`--selftest` check first. On `54fd572` (the reviewed head), that check
failed for the defect's reason (exit 1, 7 FAIL lines):

```
FAIL  build: the OpenSSH pins are unset after set_profile (build-base dies on OPENSSH_SHA256)
FAIL  build: --force removed the old base before a failure (kept only after: openssh)
FAIL  start: under set -m the launched sleep is in group 51517, not the recorded 51515 (left after down: 1)
FAIL  down: a recorded process not yet leading its group is left running
FAIL  run: a TERM to the time limit leaves its command running
FAIL  montage: without magick on macOS: …: line 1162: nix: command not found …
FAIL  view: the no-desktop message names …: no_desktop_msg: command not found
```

(The last one is red because the function it checks did not exist yet.
The message it replaces named `DISPLAY`/`WAYLAND_DISPLAY` on macOS.)

1. **The OpenSSH pins** were set only inside `openssh_msi`'s `$(…)`
   subshell. So `build-base`'s check of the MSI on the CD aborted under
   `set -u` with "OPENSSH_SHA256: unbound variable", on both hosts, after
   the old base was gone. `set_profile` now sets them (`guest_pins`), and
   the self-test checks this after `set_profile` alone, in a subshell
   where they were unset.
2. **`build-base --force`** removed the old base before `firmware` and
   before the virtio-win download. Now the old base goes only after the
   firmware lookup and both pinned downloads have succeeded. The
   self-test runs `cmd_build_base --force` three times, with each of the
   three stubbed to fail, and checks every time that the base survived.
   It runs in the background, not in an `if`, so `set -e` holds.
3. **`montage`** on macOS without `magick` now says
   `brew install imagemagick`, where it used to call nix. SKILL.md lists
   it as optional.
4. **One group, unconditionally.** `HOST_SETSID_PL` no longer forks. When
   the process already leads its own group (a job under `set -m`), it
   execs as it is; otherwise it calls `setsid`. Either way the recorded
   pid leads the group. Linux uses the same perl launcher now: util-linux's
   `setsid` forked away from the recorded pid under `set -m` too. perl is
   in the Linux `TOOLS`, and `nixpkgs#perl` in the nix fallback.
   `stop_group` also TERMs and KILLs the recorded pid itself, and counts
   it as left while it lives (`group_left`). That covers a TERM that comes
   between `group.pid` and the setsid.
5. **view's no-desktop message** on macOS names what it checks:
   `SSH_CONNECTION` (`no_desktop_msg`).
6. **`HOST_TIMEOUT_PL`** passes TERM, INT and HUP on to its command, and
   exits 128+n, as GNU timeout does.
7. **T0198** describes the SKILL.md text to replace, not placeholders that
   do not exist.

After the fixes: `--selftest` gives 71 "ok" and exit 0 on macOS, and 69
"ok" and exit 0 on Fedora. Every mutation seam still fails on both.

## User verification

Verified by the user on 2026-12-12, on PR #401, who gave consent to merge
it the same day. The ARM64 base build, the smoke run and FerrisPad's
`windows-arm64` build in a run remain T0198's work.
