---
id: T0194
title: Run the quality gates and the pre-commit hook on a macOS host
status: todo
created: 2026-12-12
severity: ~
area: process
release: 0.9.12
depends-on: []
issue: 398
---

## Goal

Development moves from the Fedora host to an Apple Silicon Mac (macOS 27,
M1 Pro, 16 GB). There, the gates cannot run as they do on Linux: no Nix, no
Xvfb, and a bare `cargo test` would open the UI tests' FLTK windows on the
user's real screen, which T0122 forbids. The pre-commit hook also breaks:
macOS's `/bin/bash` is 3.2, which has no `mapfile`, so the hook cannot read
its own parse and refuses every `git` command it inspects as a commit.

After this ticket, `scripts/gates.sh` and the hook work the same on macOS
as on Linux: fmt, clippy `-D warnings` and the full test suite, UI tests
required, on a private X display that only exists inside a Linux container.

## In scope

- `.claude/hooks/pre-commit-gates.sh` runs under bash 3.2 (no `mapfile`,
  no other bash-4-only syntax), or re-execs itself under a newer bash when
  one is on `PATH`; either way it never fails open.
- `scripts/gates.sh` on a Darwin host runs the same three gates inside a
  Linux (arm64) container, through Docker (Docker Desktop is installed):
  the checkout bind-mounted, the project's flake dev shell (`nix develop`)
  and `xvfb-run -a` inside it, `FERRISPAD_REQUIRE_UI_TESTS=1`. Cargo's
  registry and the container's `target/` are cached in named volumes, so a
  second run is incremental, and the container's `target/` never mixes with
  the host's.
- On Linux hosts `gates.sh` behaves exactly as today (same commands).
- The hook's test suite (`.claude/hooks/test-pre-commit-gates.sh`) passes
  on macOS and on Linux; add cases for the Darwin path through the existing
  test seams (`FERRISPAD_GATES_CMD`, `FERRISPAD_GATES_XVFB`) or a new one.

## Out of scope

- The new-pr screenshots (`shoot.sh`, `compare.sh`): T0196.
- The Windows VM: T0195.
- Rewording CLAUDE.md and the rules for macOS: T0197 (only the comments in
  the files touched here change).
- Installing Nix on the macOS host itself.

## How to test

On the Mac, from the checkout:

```bash
scripts/gates.sh                          # fmt, clippy, cargo test in the container; exit 0
bash .claude/hooks/test-pre-commit-gates.sh   # all cases ok, with /bin/bash 3.2 and with bash 5
/bin/bash .claude/hooks/test-pre-commit-gates.sh
```

- No window appears on the Mac's screen during the run (UI tests open their
  windows only on the container's Xvfb; the UI tests' own display check
  passes).
- A second `scripts/gates.sh` run with no change finishes much faster than
  the first (cached volumes): record both times.
- A deliberate fmt error makes `git commit` refused by the hook; reverting
  it lets the commit through.
- On Fedora (`ssh fedora`, a checkout of this branch), `scripts/gates.sh`
  still passes unchanged.

## Acceptance criteria

- [ ] `scripts/gates.sh` passes on macOS with the UI tests required and run.
- [ ] The hook works under `/bin/bash` 3.2 and fails closed when it cannot
      parse.
- [ ] Hook tests green on macOS and Linux.
- [ ] Linux behaviour unchanged.
- [ ] fmt, clippy and test gates pass with zero warnings.

## Affected files

- `.claude/hooks/pre-commit-gates.sh`
- `.claude/hooks/test-pre-commit-gates.sh`
- `scripts/gates.sh` (and possibly a `scripts/` container helper / Dockerfile)

## Notes

- `brew install bash` was done on the Mac (2026-12-12), so `bash` on PATH is
  5.3; `/bin/bash` stays 3.2. The hook is started as `bash "<path>"`.
- The flake's `forAllSystems` must include `aarch64-linux` for the
  container's dev shell.
- CI is x86_64 Linux; the container is arm64. A test that depends on the
  architecture is a finding to report, not to paper over.
