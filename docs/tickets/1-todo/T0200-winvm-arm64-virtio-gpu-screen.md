---
id: T0200
title: Give the macOS winvm guest a real screen size with virtio-gpu and viogpudo
status: todo
created: 2026-12-13
severity: ~
area: process
release: 0.9.12
depends-on: [T0198]
issue: ~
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
  VirtioGpuDxe, so Setup and the boot screens stay visible to `shot`.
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

- [ ] The macOS profile boots with `virtio-gpu-pci` and no `ramfb`.
- [ ] Windows uses the viogpudo driver (not the basic display adapter),
      installed from the pinned, hash-checked virtio-win ISO, with no
      driver-signing prompt.
- [ ] The logged-on desktop is 1280x800 by default and 1920x1080 under
      `WINVM_SCREEN=1920x1080`, as shown by both the WMI query and `shot`.
- [ ] `shot` still works: Setup's screens during `build-base`, and the
      desktop after logon.
- [ ] The existing base gets the driver without a full rebuild, or the
      ticket says why it cannot and records the rebuild time.
- [ ] `SKILL.md` and the selftest are updated, and the selftest is green.
- [ ] `scripts/gates.sh` is green.

## Affected files

- `.claude/skills/winvm/winvm.sh` — `qemu_args_arm64`, the unattend CD's
  driver files, a base upgrade step, the selftest.
- `.claude/skills/winvm/` `.ps1` / `autounattend.xml.in` — the viogpudo
  install during `build-base`.
- `.claude/skills/winvm/SKILL.md` — the screen, `WINVM_SCREEN`, the
  barriers.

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
