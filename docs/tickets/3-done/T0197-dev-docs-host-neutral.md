---
id: T0197
title: Make CLAUDE.md, the rules and the skills describe the macOS host too
status: done
created: 2026-12-12
severity: ~
area: process
release: 0.9.12
depends-on: [T0194, T0195, T0196]
issue: 405
---

## Goal

Personal development of FerrisPad moves to the Mac; the Fedora machine is
kept for other work. `.claude/CLAUDE.md`, `.claude/rules/*.md` and the
skills still describe a Fedora host: `~/Code/personal/ferrispad-wt/`
worktrees, the VSCode Flatpak terminal and `flatpak-spawn --host`, Nix and
Xvfb on the host. A session that starts on the Mac would follow wrong
instructions. After this ticket they describe the macOS host as the
primary one, and the Linux path where it still applies, with no Fedora-only
path left as the only way.

## In scope

- `.claude/CLAUDE.md`: the gates section, the Commands, the Linux build
  deps note, and how a macOS session runs gates, screenshots and the
  Windows VM.
- `.claude/rules/work-sequence.md`, `engineering-standards.md`,
  `security-fixes.md`: the same, and the worktree/`.saved` location
  (`~/PersonalProjects/ferrispad-wt/` on the Mac) written host-neutrally.
- Skills' SKILL.md files and `docs/tickets/README.md`, `docs/pr/README.md`:
  any remaining Fedora-only path.
- `docs/tickets/_template.md`'s recipe commands work on both hosts.
- A binding **cleanup step** after every merge (user's rule, 2026-12-12:
  the Mac has fewer resources than Fedora): in `work-sequence.md` step 3
  and the `new-pr` skill's §8, as soon as the PR is merged the ticket's
  worktree is removed, its local branch deleted (the remote one is deleted
  by the merge), its Docker target volume (`ferrispad-gates-target-<name>-*`)
  removed, and its worker released; `docker ps` and `pgrep qemu` clean.
  Plus a cheap way to list what is left (stale worktrees, branches, volumes).

## Out of scope

- Script behaviour (T0194–T0196 own it).
- Historical tickets in `3-done/`: they record what was true then.

## How to test

```bash
grep -rnE 'flatpak-spawn|/home/fedro|Code/personal' .claude docs/tickets/README.md docs/tickets/_template.md docs/pr/README.md
```

- Every remaining hit is explicitly the Linux alternative, never the only
  instruction.
- A fresh Claude session on the Mac, given only "run the gates" and "open a
  Windows VM and run `ver`", finds the right commands from CLAUDE.md alone.

## What was done

- **`.claude/CLAUDE.md`:** a new section *Hosts: macOS first, Linux too*:
  a table per task (gates, one test, screenshots, Windows VM, worktrees)
  with the macOS and the Linux command; the "never a window on the
  user's screen" rule for both hosts (a bare `cargo test`/`cargo run` on
  the Mac opens Cocoa windows); the Linux container's mounts and volumes;
  the one-UI-test recipe for the Mac; what this Mac's executors found
  (Docker Desktop serving a stale file right after a host-side rename,
  twice; the cold build vs ~30 s warm; the container's target dir not
  visible on the host); the first `git push` needing gh as git's
  credential helper. *The gates* now name the macOS path first, the
  Flatpak line as Linux only, and the hook's `PreToolUse` wiring, its
  1200 s `timeout` and `"onFailure": "block"`. *Commands* says how an
  agent runs them on each host; the build-deps note has a macOS line.
- **`.claude/rules/work-sequence.md`:** the gates block as in CLAUDE.md;
  a new step 4, **the cleanup after every merge** (the user's rule,
  2026-12-12), only once the PR is `MERGED`: release the worker, check
  `docker ps` / `pgrep -fl 'qemu|swtpm'`, then the worktree, the local
  branch (+ `git fetch --prune`) and the
  `ferrispad-gates-target-<name>-<cksum>` volume by its exact name;
  shared volumes and `sec/` work untouched.
- **`scripts/leftovers.sh` (new, read-only):** the cheap listing of what
  is left: `ticket/*` branches and worktrees whose PR is merged or closed
  (one `gh pr list`), target volumes of no current worktree (by the cksum
  `linux-container.sh` uses), running `ferrispad-gates-*` containers,
  QEMU/swtpm processes. It never lists `sec/*`. bash 3.2 and 5.
- **`.claude/rules/engineering-standards.md`:** the gates block; the
  stale "no CI job" paragraph now says what CI runs (`ci.yml`,
  `macos-gates.yml`) and that the hook gates only Claude Code's commits.
- **`.claude/rules/security-fixes.md`:** the `.saved` folder is
  `<worktrees>/<worktree>.saved/`, `~/PersonalProjects/ferrispad-wt/` on
  the Mac and `~/Code/personal/ferrispad-wt/` on Linux. **Finding:** on
  macOS FerrisPad's folders come from `dirs` (`~/Library/Application
  Support`, `~/Library/Caches`), which ignores `XDG_CONFIG_HOME`; the
  user's throwaway-config recipe there is a fresh `HOME` for the built
  binary (not for `cargo`, which needs rustup's).
- **`new-pr` SKILL.md** (on top of T0196's macOS section, merged in from
  `origin/ticket/T0196`): the preamble per host (no more
  `/home/fedro/...` paths), §0's gates, the outdir example
  `~/.cache/ferrispad-uitest-T<NNNN>`, the leftover check per host,
  the stale-file and `--keep` notes, §7's rendering check per host
  (Chromium's 500 px floor, hence `chrome_shim.py`), the recipes per host,
  and §8 *delete the copy, then clean up*.
- **`winvm` SKILL.md:** the Flatpak line marked Linux-only; the Mac runs
  `winvm.sh` straight; the Windows-tests example says the cross-build is
  the Linux host's and the Mac tests CI's build with `fetch-build`.
- **`docs/tickets/_template.md`:** the regression-test and manual-repro
  commands for both hosts. **`docs/tickets/README.md`:** rule 6, the
  cleanup. **`docs/pr/README.md`, `docs/pr/scenarios/README.md`:** the
  example outdir and the container on macOS.
- Script comments that still name `~/Code/personal/...` as an example
  (`shoot.sh`, `compare.sh`) are in the Linux Flatpak branch; scripts are
  out of scope here.

- **2026-12-13, #403 review round 1** (`16ce406`) merged in again: the
  new-pr conflict keeps T0196's new bullets (per-tool containers, outdir
  check, `test-darwin-container.sh`) next to this ticket's; CLAUDE.md's
  *Hosts* names the per-tool container suffixes.

### Verification (2026-12-13, macOS host)

| Check | Result |
|---|---|
| `grep -rnE 'flatpak-spawn\|/home/fedro\|Code/personal' .claude docs/tickets/README.md docs/tickets/_template.md docs/pr/README.md` | every hit in a `.md` is marked Linux-only or sits next to its macOS form (CLAUDE.md table and gates block, the three rules' gates blocks, security-fixes' worktrees, new-pr preamble/§0/§2, winvm's Flatpak line and `view` guards); the other hits are script code/comments (out of scope) |
| `bash scripts/gates.sh`, cold (new target volume) | exit 0, 1092 passed, 5 min 29 s |
| `scripts/linux-container.sh -- nix develop -c cargo test shorten_middle_keeps_a_short_string` | 1 passed |
| the one-UI-test recipe in CLAUDE.md, `new_dialog_windows_build` | 1 passed, with `FERRISPAD_REQUIRE_UI_TESTS=1` (the test checked the private display) |
| `bash scripts/leftovers.sh`, and `/bin/bash` | 4 sections, 2-4 s; listed this run's gates container and another session's winvm build |

## User verification

- Verified by the user on 2026-12-13, on PR #406 (head `abef2da`, after
  review round 1). The user gave explicit consent to merge it the same
  day.

## Acceptance criteria

- [x] No instruction in the listed files works only on Fedora.
- [x] The macOS instructions match what T0194–T0196 shipped.

## Affected files

- `.claude/CLAUDE.md`, `.claude/rules/*.md`, `.claude/skills/*/SKILL.md`,
  `docs/tickets/README.md`, `docs/tickets/_template.md`, `docs/pr/README.md`
