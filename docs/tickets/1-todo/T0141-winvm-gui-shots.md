---
id: T0141
title: Drive and screenshot Windows GUI apps in the test VM, and shoot FerrisPad scenarios on Windows
status: todo            # todo | review | done
created: 2026-11-29
severity: ~
area: process
release: 0.9.11
depends-on: [T0140]
issue: 299
---

## Goal

T0140 gives a headless Windows 11 VM with commands over SSH. But SSH
commands run in a non-interactive session, so a GUI app started from them
never appears on the guest's desktop. This ticket lets a Claude session do
on Windows what `shoot.sh` does on Linux: start an app in the logged-in
desktop session, press keys, click, and take screenshots. It is still
headless on the host, through QEMU's QMP. The first users are the Windows
checks of #268 (T0136): two launches, Explorer double-click, a minimized
window restored.

## In scope

- **Interactive session.** The base image (T0140) logs the test user on
  automatically at boot. `winvm.sh launch <exe> [args…]` starts a program
  in that desktop session (a scheduled task with `/IT`, or an equivalent
  documented in `SKILL.md`). `winvm.sh explorer-open <path>` opens a file
  the way an Explorer double-click does (`explorer.exe <path>`, run in the
  session).
- **Screenshots.** `winvm.sh shot <out.png>` uses QMP `screendump`,
  converted to PNG, at a fixed guest resolution (1280×800 by default).
- **Input.** `winvm.sh key <combo>`, `type <text>`,
  `click X Y`, `dclick X Y`, `rclick X Y`, `move X Y`, through QMP
  `input-send-event` with an absolute `usb-tablet` pointer and screen-pixel
  coordinates. `winvm.sh wait-window <title regex>` asks the guest over SSH
  (PowerShell) for visible window titles until one matches or a timeout
  expires.
- **Scenarios and montages.** `winvm.sh scenario <scenario.sh> <outdir>`
  runs a bash scenario with these helpers, like `shoot.sh`, between `up`
  and `down`. The new-pr skill's `compare.sh` or a small wrapper makes
  before|after montages from two runs, a master build against a branch
  build. The first scenario is `docs/pr/scenarios/windows/single-instance.sh`:
  FerrisPad with `a.txt`, minimize, open `b.txt` from Explorer and then
  from `cmd`, one shot after each step.
- **The Windows builds to shoot.** CI's `build (windows x64)` job in
  `ci.yml` runs `cargo build --release --locked`, the same build as
  `release.yml`, and uploads `FerrisPad.exe` as a short-retention artifact
  (added by T0136 for the user's Windows check). `winvm.sh fetch-build
  <ref>` downloads the build of a branch or of master with
  `gh run download`, so a before|after montage compares two real MSVC
  release builds, with no toolchain on the host or in the guest.
- **The new-pr skill** gets a short section: when a change is visible on
  Windows, shoot it with winvm, and say on the page which shots come from
  the VM.

## Out of scope

- The base image, SSH and the barriers themselves: T0140.
- Pixel-exact comparison between Windows versions or DPI settings.
- macOS: the user tests on their Mac.

## How to test

### Self-test

```bash
.claude/skills/winvm/winvm.sh --selftest
```

- It still passes, and it also checks that `shot` and the input commands
  talk only to the run's own QMP socket.

### Manual run

1. `winvm.sh up`, then `winvm.sh shot /tmp/…/desktop.png`: the guest's
   desktop, logged in, 1280×800. Nothing appears on the host's desktop.
2. `winvm.sh launch notepad.exe`, `wait-window Notepad`,
   `type hello`, `shot`: the Notepad window shows "hello".
3. `winvm.sh scenario docs/pr/scenarios/windows/single-instance.sh <out>`
   with a FerrisPad Windows build: the shots show b.txt as a second tab in
   the first window. That needs T0136. On master it shows a second window.
4. `winvm.sh down`: nothing is left running.

## Acceptance criteria

- [ ] GUI apps start in the guest's desktop session, and `shot` captures
      them.
- [ ] Keys, text and clicks reach the guest at the given coordinates.
- [ ] The Windows single-instance scenario runs end to end and produces
      before|after montages.
- [ ] Still nothing on the host's desktop: `--selftest` covers the new
      commands.
- [ ] `cargo test`, `cargo clippy --all-targets --all-features`, and
      `cargo fmt --check` all pass with zero warnings.

## Affected files

- `.claude/skills/winvm/winvm.sh`, `SKILL.md`, the autounattend template
  (autologon).
- `docs/pr/scenarios/windows/` (new) and its README line.
- `.claude/skills/new-pr/SKILL.md`: the Windows section.

## Notes

- Origin: the user, 2026-11-29, with T0140.
- Autologon stores the test account's password in the guest's registry.
  The account exists only in throwaway VMs and its password is random per
  base image, so that is acceptable here. Say so in `SKILL.md`.
