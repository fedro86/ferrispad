---
id: T0196
title: Take the new-pr screenshots on a macOS host
status: done
created: 2026-12-12
severity: ~
area: process
release: 0.9.12
depends-on: [T0194]
issue: 402
---

## Goal

The `new-pr` skill's `shoot.sh` and `compare.sh` build FerrisPad (master or
a ref, and the branch), launch it on a private Xvfb, drive it and make
labelled before|after montages, light and dark. They assume a Linux host
with Nix and Xvfb. On the macOS host they must work the same way, never on
the Mac's own screen, through the Linux container T0194 sets up.

## In scope

- `shoot.sh`, `compare.sh` and `visual_check.sh` run inside the T0194
  container on a Darwin host (same build cache volumes), with their
  outputs written back to the host paths the caller gave.
- Their self-tests (`test-shoot-errors.sh`, `test-page-dir.sh`) pass on
  macOS and on Linux.
- Linux behaviour unchanged.
- SKILL.md says how they run on macOS.

## Out of scope

- The gates and the hook (T0194). The Windows VM (T0195).
- Native macOS screenshots of FerrisPad's Cocoa build.

## How to test

On the Mac, from a checkout of this branch:

```bash
.claude/skills/new-pr/compare.sh <args as SKILL.md documents>   # master vs branch, light and dark
bash .claude/skills/new-pr/test-shoot-errors.sh
bash .claude/skills/new-pr/test-page-dir.sh
```

- The montages exist, are labelled before|after and show FerrisPad's
  window (read them).
- Nothing appears on the Mac's screen during the run.
- On Fedora, the same `compare.sh` call still works.

## What was done

- **`scripts/linux-container.sh` (new):** the container of T0194, now one
  helper that `gates.sh` and the three new-pr tools share. It runs
  `COMMAND` in `docker run --rm --init --platform linux/arm64` with:
  - the checkout and the shared `.git` at their host paths (`.git`
    read-only, or read-write with `--git-rw`);
  - T0194's volumes: the Nix store and, new, its fetcher cache
    `ferrispad-gates-nix-2.36.0-cache`, the cargo registry, and the
    checkout's target volume;
  - `-v` / `-e` for more mounts and variables, `--with PKG` for
    `nix shell nixpkgs#PKG`, `--name` for a container of its own;
  - the image pinned by digest; the container named per checkout,
    removed before a run and on INT/TERM/HUP (T0194 review);
  - `nixpkgs#` pinned to the checkout's `flake.lock` revision. The
    container's user registry points `nixpkgs` at it, with its narHash,
    and `flake-registry =` turns the global registry off. So nothing
    downloads a floating nixpkgs on every run. On a second run the only
    nix output is the store paths it already has.
- **`scripts/gates.sh`:** its Darwin branch is now a call to the helper,
  with the same mounts and seams as T0194's inline `docker run` (the hook
  tests' stand-in docker sees the same arguments).
- **`shoot.sh`:** on Darwin (and not already in the container), it
  re-runs itself through the helper. The outdir and the scenario's
  folder are mounted at their physical paths (macOS's `/var` and `/tmp`
  are links). It runs `--with util-linux procps gawk gnused fontconfig`:
  the image has no `flock`, `setsid`, `ps`, `pgrep`, `awk`, `sed` or
  `fc-match`. `<binary>` is a path in the container, a Linux build.
  - **Finding (fixed):** without `flock`, the outer half's display loop
    took every display as busy and never ended. On the Mac,
    `test-shoot-errors.sh` hung there. The loop now fails at once with
    "flock not found (util-linux)".
- **`compare.sh`:** on Darwin, the whole comparison runs through the
  helper (`--git-rw`, the outdir and the scenario's folder mounted). The
  "before" worktree and the shared target live in the volume
  `ferrispad-gates-compare` (`COMPARE_WT_ROOT=/ferrispad-compare`). The
  "after" binary is `${CARGO_TARGET_DIR:-$top/target}/debug/FerrisPad`:
  in the container that is the checkout's target volume, the one the
  gates build. The `$HOME` check runs on the host, before the container.
- **`visual_check.sh` and `chrome_shim.py` (new):** on Darwin the four
  renders run in the container. A full Chromium, headless or not and on
  Linux or the Mac, will not make a window narrower than 500 px: the
  "390 px" render was really 500 px. `chrome_shim.py` speaks the few
  Chrome flags the script uses over Playwright
  (`python3.withPackages [playwright]` and `playwright-driver.browsers`
  from nixpkgs), and Playwright sets a true 390 px viewport. The page's
  fonts (Open Sans, JetBrains Mono) and Noto come from nixpkgs through
  a `fonts.conf`. The Linux path is unchanged.
- **`SKILL.md`:** a section *On a macOS host: the same tools, in the
  Linux container*, plus a pointer in the preamble.

### Verification (2026-12-12)

| Where | Check | Result |
|---|---|---|
| macOS, `0a87773` | `bash test-page-dir.sh`, and with `/bin/bash` | all ok |
| macOS | `bash test-shoot-errors.sh` | all ok (54 s; before the fix it hung) |
| macOS | `shoot.sh --selftest` | exit 0, 21 ok, 0 FAIL (every isolation barrier, in the container) |
| macOS | `compare.sh docs/pr/scenarios/editor.sh ~/.cache/ferrispad-t0196-compare` (at `2309ee8`) | exit 0 in 2 min 12 s; 6 montages, labelled "before · origin/master (801f9f3)" / "after · 2309ee8", light and dark, read edge by edge: the real FerrisPad window, menu and Find dialog, identical before/after, nothing clipped |
| macOS | `visual_check.sh` on PR #400's page | scrollWidth = innerWidth at 1280 and **390** px, light and dark |
| macOS | `/bin/bash scripts/gates.sh` | exit 0, 1092 passed, 28.7 s warm |
| macOS | hook tests, `/bin/bash` and `bash` | 110 passed, 0 failed each |
| Fedora, fresh clone of `0a87773` | `test-page-dir.sh`, `test-shoot-errors.sh`, `shoot.sh --selftest`, hook tests | all ok; selftest 21 ok, 0 FAIL; 110 passed |
| Fedora | the same `compare.sh` call | exit 0 in 239 s, the same 6 montages: same sizes (1600×569, 860×234), same pixels except the "after" label; no Xvfb left |

Nothing appeared on the Mac's screen: every run was inside the container,
whose only display is its own Xvfb.

### Findings

- **Docker Desktop's file sharing can serve a stale entry for a file just
  replaced by rename.** Twice, a container right after a host-side
  rename did not see the new file:
  - `compare.sh`, rewritten by `sed -i`, gave "No such file or
    directory";
  - nix's git fetcher gave "failed to read index: '…/worktrees/T0196/index'
    no longer exists" during a merge commit, so the hook blocked that
    commit.

  Both went away on the next run. This is not a fix here: noted for
  T0197.
- **`--keep` on the Mac** keeps the before worktree in the compare
  volume, where the host cannot see it.

## Review round 1 (2026-12-13)

Verdict on `52a114c`: changes requested. Fixed in `daad61a` and
`197ee76`.

**Red first.** `.claude/skills/new-pr/test-darwin-container.sh` (new)
takes the macOS path on any host (`FERRISPAD_GATES_OS=Darwin`, now a seam
of the three tools as of `gates.sh`). A stand-in docker
(`FERRISPAD_GATES_DOCKER`) records the `docker run` arguments, so no
container starts. Run against `52a114c`'s tools on the Mac, it failed
12 cases under `/bin/bash` and 11 under bash 5 (the no-argument case only
breaks on 3.2):

```
FAIL names: two tools share a container name: ferrispad-gates-T0196-1075748129 (x4)
FAIL name of compare / shoot / visual-check: 'ferrispad-gates-T0196-1075748129' does not end in -<tool>
FAIL shoot no args: exit 1, no docker run; stderr: shoot.sh: line 109: args[@]: unbound variable
FAIL outdir ..: exit 1 ... mkdir: /Users/f.conticello/../ferrispad-escape-90541: Permission denied
FAIL outdir link: exit 0, docker run: .../run.1          (created and mounted outside $HOME)
FAIL compare outdir = scenario folder: mounted twice: .../out
FAIL compare outdir = checkout: mounted twice: .../T0196
FAIL shoot outdir = scenario folder: mounted twice: .../out
FAIL visual_check outdir = page folder: mounted twice: .../out
FAIL chrome shim: python3 got '', not '.../new pr/chrome_shim.py'
12 failed
```

| # | Item | Fix |
|---|---|---|
| 1 | The four tools shared `ferrispad-gates-<base>-<key>`: a gates run's `docker rm -f` killed a running `compare.sh` | `compare.sh`, `shoot.sh`, `visual_check.sh` pass `--name compare` / `shoot` / `visual-check`. The helper's header says why. Two runs of the *same* tool in one checkout still replace each other, as stated in SKILL.md |
| 2 | `shoot.sh` with no argument, bash 3.2: "args[@]: unbound variable", exit 1 | `${args[@]+"${args[@]}"}`. In the real container: the usage, exit 2 |
| 3 | `compare.sh` on macOS checked the raw outdir: `$HOME/../x` escaped | `physical()` resolves the existing part of the path (links included) and appends the rest, refusing `..` and a link among the missing parts. The `$HOME` check runs on that, against `$HOME`'s physical path, before `mkdir` |
| 4 | "Duplicate mount point" when a folder is given twice | `linux-container.sh` keeps one mount per container path, read-write if any of its specs is (fixed for every caller, not per tool); `visual_check.sh` lists the outdir first |
| 5 | (nit) the shim's paths unquoted | single-quoted for `sh` (`'` becomes `'\''`) |

`197ee76` routes the self-test's "outdir = checkout" case through
`shoot.sh`: `compare.sh` rightly refuses a `/tmp` clone as outdir, which
failed that case on Fedora only.

### Verification, round 1

| Where | Check | Result |
|---|---|---|
| macOS, `52a114c` | `test-darwin-container.sh`, `/bin/bash` and `bash` | 12 and 11 failed (above) |
| macOS, `197ee76` | `test-darwin-container.sh`, `test-page-dir.sh`, hook tests, each under `/bin/bash` and `bash` | all ok, all ok, 110 passed / 0 failed |
| macOS | `test-shoot-errors.sh`, `/bin/bash` and `bash` | all ok (12-14 s) |
| macOS | `shoot.sh --selftest` | exit 0, 21 ok, 0 FAIL |
| macOS | `/bin/bash shoot.sh` (no argument, real container) | the usage, exit 2 |
| macOS | `compare.sh docs/pr/scenarios/editor.sh` with `visual_check.sh` on this PR's page started 25 s later, same checkout | both exit 0 (218 s, 101 s); `docker ps` showed `…-compare` up throughout; 6 montages read (before origin/master bade2c3, after the branch), correct; 4 page checks ok, 390 = 390; no compare worktree left, no container of ours left |
| macOS | gates (hook on commit, then `/bin/bash scripts/gates.sh`) | exit 0, 1092 passed, 0 warnings |
| Fedora, fresh `/tmp` clone of `197ee76` | `test-darwin-container.sh` and `test-page-dir.sh` (`/bin/bash`, `bash`), hook tests, `test-shoot-errors.sh`, `shoot.sh --selftest` | all ok; 110 passed; 21 ok, 0 FAIL |
| Fedora | the same `compare.sh` call | exit 0 in 236 s, 6 montages (read one: correct); no Xvfb or FerrisPad left; clone and outputs removed |

## User verification

- Verified by the user on 2026-12-13, on PR #403 (head `16ce406`, after
  review round 1). The user gave explicit consent to merge it the same
  day.

## Acceptance criteria

- [x] `shoot.sh`/`compare.sh` produce the same montages on macOS as on Linux.
- [x] Self-tests green on both hosts.
- [x] Gates pass with zero warnings.

## Affected files

- `.claude/skills/new-pr/shoot.sh`, `compare.sh`, `visual_check.sh`,
  `SKILL.md` (the existing tests needed no change)
- `.claude/skills/new-pr/chrome_shim.py`, `test-darwin-container.sh` (new)
- `scripts/linux-container.sh` (new), `scripts/gates.sh` (calls it)

## Notes

- Never hand-write an Xvfb script (CLAUDE.md, 2026-11-27 incident).
