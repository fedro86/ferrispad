---
id: T0200
title: Give the macOS winvm guest a real screen size with virtio-gpu and viogpudo
status: done
created: 2026-12-13
severity: ~
area: process
release: 0.9.12
depends-on: [T0198]
issue: 410
---

## Goal

On the Apple Silicon profile of the winvm skill (T0195), the Windows 11
ARM64 guest is stuck at 800x600. It uses `ramfb`, a fixed framebuffer
whose mode the firmware picks, and Windows' basic display driver keeps
that mode. At 800x600 FerrisPad's window and screenshots are cramped and
do not look like what users run. The Linux x86_64 profile already boots
at 1280x800 and accepts `WINVM_SCREEN` (for example `1920x1080`). This
ticket gives the macOS profile the same: a default of 1280x800 and a
working `WINVM_SCREEN`.

## In scope

- **The display device.** In `qemu_args_arm64` (`.claude/skills/winvm/winvm.sh`),
  replace `-device ramfb` with `-device virtio-gpu-pci`. Size it from
  `WINVM_SCREEN` (`xres`/`yres`, which QEMU 11.1 has; the default is
  1280x800), and drop the `die` that refuses `WINVM_SCREEN` on this
  profile. edk2's aarch64 firmware drives virtio-gpu with its own
  VirtioGpuDxe. **"No ramfb" applies to runs** (`up`, `view`,
  `scenario`): `build-base` keeps `-device ramfb,id=fb0` next to
  virtio-gpu, because the ARM64 install CD's boot loader stops after
  reading 1.4 MB on virtio-gpu alone (see *What was done*), and its
  progress and failure screendumps read `fb0`, where Setup draws
  (decided by the coordinator, 2026-12-13).
- **The guest driver.** Windows has no built-in virtio-gpu driver. Install
  `viogpudo` for Windows 11 ARM64 from the pinned virtio-win 0.1.302 ISO
  (`viogpudo/w11/ARM64`, already in `~/.local/share/winvm/cache/`), the
  same way NetKVM is installed today: put it on the unattend CD and
  `pnputil /add-driver … /install` during `build-base`, with the files
  hash-checked like the rest of the pinned inputs.
- **The existing base.** Add a way to put the driver into a base that
  was built without it, so the user's 12.4 GiB base does not have to be
  rebuilt in 46 minutes. For example, an `upgrade-base` step that boots
  the base itself, not a throwaway copy, installs the driver over SSH and
  shuts down cleanly. If that cannot be made safe, say why in the ticket,
  and do the rebuild instead, recording its time.
- **The screen size under Windows.** Check what size the logged-on
  desktop really has, at the default and with `WINVM_SCREEN=1920x1080`,
  using `shot` and `Get-CimInstance Win32_VideoController`
  (`CurrentHorizontalResolution`/`CurrentVerticalResolution`). If Windows
  does not follow the device's preferred mode by itself, set the mode at
  logon the way the Linux profile does (`ChangeDisplaySettings`).
- **Docs and tests.** Update `SKILL.md` (the screen paragraph, the
  `WINVM_SCREEN` row, the macOS barriers) and the skill's selftest, so that
  the arm64 argument list is checked to contain `virtio-gpu-pci` with the
  right `xres`/`yres` and no `ramfb`.

## Out of scope

- The Linux x86_64 profile: its VGA and OVMF EDID path stay as they are.
- 3D or accelerated graphics (virgl, venus): viogpudo is display-only,
  which is all `shot` and `compare` need.
- More than one monitor (`max_outputs` stays 1).
- Any change to FerrisPad itself.

## How to test

On the Mac, with the T0198 base in `~/.local/share/winvm/base`, and
`WINVM_MEM=4G` because other sessions share the 16 GB. Never `view`,
never a VNC viewer.

### Selftest

```bash
bash .claude/skills/winvm/winvm.sh --selftest
```

- Expect: all cases pass, including the new one that checks the arm64
  arguments contain `virtio-gpu-pci,xres=1280,yres=800` by default and
  `xres=1920,yres=1080` under `WINVM_SCREEN=1920x1080`, and no `ramfb`.

### On the real guest

1. Put the driver into the base (the upgrade step, or `build-base`).
2. `WINVM_MEM=4G .claude/skills/winvm/winvm.sh up`, then `run` the
   `Win32_VideoController` query. Expect `1280` and `800`, and
   `Red Hat VirtIO GPU DOD controller` (or the name viogpudo gives itself)
   as the adapter, not `Microsoft Basic Display Adapter`.
3. `shot`. Expect a 1280x800 PNG of the logged-on desktop, not a black
   image (viogpudo must still feed QMP `screendump`).
4. `down`. With `WINVM_SCREEN=1920x1080`, run `up` again, then the query
   and `shot`: expect 1920x1080.
5. `put` FerrisPad's windows-arm64 build (0.9.11 release asset), `launch`,
   `wait-window FerrisPad`, `shot`: FerrisPad at the new size, readable.
6. `down`. Expect `pgrep -fl 'qemu|swtpm'` to print nothing.

## Acceptance criteria

- [x] The macOS profile's runs boot with `virtio-gpu-pci` and no
      `ramfb` (a build has both, see *In scope*).
- [x] Windows uses the viogpudo driver (not the basic display adapter),
      installed from the pinned, hash-checked virtio-win ISO, with no
      driver-signing prompt.
- [x] The logged-on desktop is 1280x800 by default and 1920x1080 under
      `WINVM_SCREEN=1920x1080`, as shown by both the WMI query and `shot`.
- [x] `shot` still works: Setup's screens during `build-base`, and the
      desktop after logon.
- [x] The existing base gets the driver without a full rebuild, or the
      ticket says why it cannot and records the rebuild time.
- [x] `SKILL.md` and the selftest are updated, and the selftest is green.
- [x] `scripts/gates.sh` is green.

## Affected files

- `.agents/skills/winvm/winvm.sh` (`.claude/skills/winvm` links to it
  since T0199) — `qemu_args_arm64`, the unattend CD's
  driver files, a base upgrade step, the selftest.
- `.agents/skills/winvm/` `.ps1` / `autounattend.xml.in` — the viogpudo
  install during `build-base`.
- `.agents/skills/winvm/SKILL.md` — the screen, `WINVM_SCREEN`, the
  barriers.

## What was done

- **Runs: virtio-gpu.** `qemu_args_arm64` has
  `-device virtio-gpu-pci,xres=W,yres=H`, from `screen_mode`
  (`WINVM_SCREEN`, default 1280x800; the x64 profile's VGA uses the same
  parser now). The `die` on `WINVM_SCREEN` is gone. `up`, `view` and
  `scenario` have no ramfb.
- **Build: ramfb as well.** With virtio-gpu alone, `build-base` never
  got past the CD's boot loader: the CD read stopped at 1,447,936 bytes,
  Enter sent through QMP did nothing, and the screen stayed on the
  firmware's last frame (stopped after 5 min). With
  `-device ramfb,id=fb0` added in build mode, the CD read 230 MB in the
  first minute and Setup drew "Installing Windows 11" on fb0 (800x600),
  while virtio-gpu read "Display output is not active" until Windows had
  viogpudo. The build's `progress.ppm` and `stuck.ppm` now come from
  `build_shot`, which names `fb0` on this profile. A `drvload` of
  viogpudo in Windows PE was tried first and dropped: it did not move
  Setup onto virtio-gpu.
- **The driver in `build-base`.** `virtio_extract` puts
  `viogpudo\w11\ARM64` from the pinned, sha256-checked virtio-win
  0.1.302 ISO on the unattend CD, next to NetKVM. The specialize pass
  runs `pnputil /add-driver …\viogpudo.inf /install`, which binds it to
  the build's virtio-gpu, the device runs boot with.
  `winvm-setup.ps1` checks that the VirtIO GPU drives the screen
  (within 60 s) before it installs sshd, and installs the driver only if
  it does not. **The first full build failed on that check's first
  version**: a second `pnputil /install` of an up-to-date driver exits
  3, the script threw at first logon, and no sshd came up (2 h timeout;
  reproduced on a clone: first run exit 0, second exit 3, "Driver
  package is up-to-date on device").
- **`upgrade-base`** adds viogpudo to a base built without it. It boots
  an overlay on the base (`up`), checks the console session, installs
  the driver over SSH, sets `AutoLogonCount` back (see *Notes*), shuts
  Windows down, commits the overlay into an APFS clone (`cp -c`) of the
  base, renames the clone over the base, writes the new sha256, and
  boots it once more: the VirtIO GPU and the console session must show,
  or the old base is put back. A base with viogpudo already is left as
  it is.
- **Selftest:** the arm64 `up` and `build` command lines, at the default
  and at `WINVM_SCREEN=1920x1080`: one `virtio-gpu-pci` with the right
  `xres`/`yres`; no `ramfb` in `up`; exactly one `ramfb,id=fb0` in
  `build`; a malformed `WINVM_SCREEN` refused. 76 cases, all ok. Red
  check on a copy of `winvm.sh`: `-device ramfb` instead of virtio-gpu
  fails the four virtio-gpu cases; a ramfb added to every command line
  fails all four (`up`: "a ramfb in a run", `build`: "not one -device
  ramfb,id=fb0"); the build's ramfb removed fails the two `build`
  cases.
- **SKILL.md:** the screen and the build's ramfb, `upgrade-base` and
  the autologon trap, `WINVM_SCREEN` on macOS, the devices, barrier 5
  (only `upgrade-base` replaces a base), and the costs.

### Review fixes (PR #411, reviewer's nits at 2583913)

- **`upgrade_cleanup` in the sha256 window.** Stopped after
  `cp base.sha256 base.qcow2.old.sha256` and before the old base moved,
  the cleanup left the copy behind and `base.sha256` writable. It now
  removes the copy and makes `base.sha256` read-only again. New
  self-test case "clean: a stopped upgrade-base leaves the old base,
  read-only, and no stray copy" (both windows: copied, moved). Red
  before the fix: `FAIL  clean: a stopped upgrade-base left the base
  wrong when copied` (exit 1); green after (exit 0).
- **`WINVM_SCREEN` with a leading zero** (`0800x0600`) was accepted, and
  the x64 profile's arithmetic would read it as octal. `screen_mode`'s
  pattern now wants a first digit 1-9. The self-test's malformed case
  covers it: red before (`FAIL  darwin-arm64: a malformed WINVM_SCREEN
  was not refused: accepted`), green after. 78 cases, all ok.
- The page's intro and figure captions agree: the first shot is on the
  fresh base, the second on the upgraded one.

### Verification (Apple M1 Pro, `WINVM_MEM=4G`)

- `bash .agents/skills/winvm/winvm.sh --selftest`: exit 0, every case ok.
- **The user's T0198 base, upgraded** (backed up first with
  `cp -c -R`, the backup removed once the recipe passed):
  `upgrade-base` in 2 min 32 s ("display now: none; installing
  viogpudo", "display: Red Hat VirtIO GPU DOD controller 1280x800",
  "AutoLogonCount set back to 1", verification boot ok). New base
  sha256 `8138ec81cae83b7f36628e48f8e5e3ac7c89924e5573966d92189a3ce7fe2fda`;
  `verify-base` unchanged after the runs below. A second
  `upgrade-base` (on a clone) says "has viogpudo already; nothing to
  do".
- **Runs on it:** `up` 13–21 s to SSH. `Win32_VideoController`:
  `Red Hat VirtIO GPU DOD controller`, `1280` x `800`, `Status OK`;
  `query user`: `winvm console … Active`; `shot`: a 1280x800 PNG of the
  desktop. With `WINVM_SCREEN=1920x1080`: `1920` x `1080` by WMI and a
  1920x1080 `shot`, with no `ChangeDisplaySettings`. No driver-signing
  prompt at any point (pnputil, non-interactive, exit 0).
- **FerrisPad, native ARM64:** 0.9.11 has no `windows-arm64` release
  asset, and current master has no `release.yml` run yet, so the build
  is T0198's: `FerrisPad-v0.9.11-dev.88df2f7-windows-arm64.exe` from
  `release.yml` run 48896682466, artifact `windows-bin-arm64` (exe
  sha256 `6a1e4f0bd58fd1fb8e3abfba862dd8f890f259426d00ebcd786142a79756f2a0`,
  `PE32+ executable (GUI) Aarch64`), downloaded again with
  `gh run download` and the same. `put`, `echo %PROCESSOR_ARCHITECTURE%`
  (`ARM64`), `launch`, `wait-window FerrisPad 90`
  (`win FerrisPad 92,69,748,588`), `shot`: FerrisPad's start page,
  readable, on a 1280x800 and on a 1920x1080 desktop. `down` under 1 s;
  `pgrep -fl 'qemu|swtpm'` empty after each step.
- **A fresh `build-base`** with this layout (scratch `WINVM_HOME`, the
  Windows 11 ARM64 26300.9457 ISO): base ready in 34 min (12:17 to
  12:51), 13.3 GB. Setup's screens on `fb0` every 3 min ("Installing
  Windows 11 … 34% / 77%"), `progress.ppm` 800x600. Its guest log:
  "viogpudo is installed already: Red Hat VirtIO GPU DOD controller",
  "display: Red Hat VirtIO GPU DOD controller, 1280x800", "sshd:
  Running", "Fully Decrypted"; password scan with the canary as the only
  hit; `winlogon: … AutoLogonCount=0x0 AutoAdminLogon=1
  DefaultPassword=absent`. Its first run: `up` 21 s, the VirtIO GPU at
  1280x800, the console session active, the ARM64 FerrisPad shot at
  1280x800. The scratch home was removed afterwards.
- `scripts/gates.sh`: green (the pre-commit hook, on each commit).

### Recipe for the user

```bash
W=.agents/skills/winvm/winvm.sh
bash $W --selftest                                   # every line ok, exit 0
export WINVM_MEM=4G
$W upgrade-base       # on an older base; "has viogpudo already" on one that has it
$W up && $W run 'powershell -NoProfile -Command "Get-CimInstance Win32_VideoController | Format-List Name,CurrentHorizontalResolution,CurrentVerticalResolution"'
#   -> Red Hat VirtIO GPU DOD controller, 1280, 800
$W shot /tmp/t0200/desktop.png && $W down             # a 1280x800 PNG of the desktop
WINVM_SCREEN=1920x1080 $W up && $W run '<the same query>'   # -> 1920, 1080
$W put FerrisPad-…-windows-arm64.exe 'C:\app\FerrisPad.exe' && $W launch 'C:\app\FerrisPad.exe' \
  && $W wait-window FerrisPad 90 && $W shot /tmp/t0200/ferrispad.png && $W down
pgrep -fl 'qemu|swtpm'                                # nothing
```

## Notes

- Origin: the user saw T0198's 800x600 screenshots and asked for more
  (2026-12-13).
- Checked before writing: `qemu-system-aarch64 -device ramfb,help` has no
  `xres`/`yres`, while `virtio-gpu-pci` has `xres` (default 1280), `yres`
  (default 800) and `edid` (on). The virtio-win 0.1.302 ISO contains
  `viogpudo/w11/ARM64`.
- Depends on T0198 (PR #407), which also edits `SKILL.md`'s screen
  paragraph. Branch from `master` and merge `master` in after #407 lands.
- Risk: viogpudo is a display-only (DOD) WDDM driver. If `screendump`
  stops seeing the desktop with it, or Windows ARM64 refuses its
  signature, stop and report before working around it.
- **The autologon trap** (found by `upgrade-base`'s first version): the
  base holds `AutoLogonCount=1`. Each boot from it logs the test user on
  and leaves the count at 0, which is all a throwaway run ever sees.
  A boot from a state with 0 logs nobody on and sets
  `AutoAdminLogon=0` (the LSA secret stays). The first upgrade committed
  its boot's state, so the next `up` stopped at the lock screen
  (`query user`: "No User exists"). The base was restored from its
  backup. Reproduced on a clone: post-logon state
  `AutoAdminLogon=1, AutoLogonCount=0`; after a reboot `AutoAdminLogon=0`;
  with the count set back to 1 before the reboot, the session came up
  `Active`. `upgrade-base` now sets it back and checks the session in a
  verification boot before the old base goes.
- **Windows follows virtio-gpu's preferred mode by itself.** No
  `ChangeDisplaySettings` was needed at logon for 1920x1080, unlike the
  x64 profile's VGA.

## User verification

Verified by the user on 2026-12-13, on PR #411 at `945aa93`, who gave
explicit consent to merge it the same day.

- **The user's note:** when FerrisPad is checked on Windows, it is shot
  both widened (maximized, or a large `WINVM_SCREEN`) and narrowed: at
  the default size the window is a bit narrow and some elements reflow,
  as they should. The winvm skill's SKILL.md now says so, with the ways
  to get both sizes (`WINVM_SCREEN`, `focus` then `key super+Up` /
  `super+Down`), since winvm has no resize command.
