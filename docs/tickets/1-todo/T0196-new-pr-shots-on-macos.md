---
id: T0196
title: Take the new-pr screenshots on a macOS host
status: todo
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

## Acceptance criteria

- [ ] `shoot.sh`/`compare.sh` produce the same montages on macOS as on Linux.
- [ ] Self-tests green on both hosts.
- [ ] Gates pass with zero warnings.

## Affected files

- `.claude/skills/new-pr/shoot.sh`, `compare.sh`, `visual_check.sh`,
  their tests, `SKILL.md`

## Notes

- Never hand-write an Xvfb script (CLAUDE.md, 2026-11-27 incident).
