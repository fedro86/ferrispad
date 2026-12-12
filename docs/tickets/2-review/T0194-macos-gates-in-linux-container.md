---
id: T0194
title: Run the quality gates and the pre-commit hook on a macOS host
status: review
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

On the Mac, from the checkout, with Docker Desktop running (`docker info`):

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

## What was done

- **The hook** (`.claude/hooks/pre-commit-gates.sh`): its parse is read
  with plain `read`, not `mapfile`, so it runs under macOS's `/bin/bash`
  3.2. Before, under 3.2 `mapfile` was "command not found", the verdict was
  empty, and the hook refused *every* `git` command as a commit (fail
  closed, but unusable). A parse that fails or prints nothing still leaves
  the verdict empty, so the commit is refused ("could not read the hook
  payload"). No other bash-4 syntax was in the hook.
- **`scripts/gates.sh` on Darwin** re-runs itself in an arm64 Linux
  container (`docker run --platform linux/arm64`, image `nixos/nix:2.36.0`,
  pinned). There the Linux path runs unchanged: `nix develop`,
  `nix shell nixpkgs#xvfb-run --command xvfb-run -a`,
  `FERRISPAD_REQUIRE_UI_TESTS=1`, `FLTK_BACKEND=x11`, a private
  `XDG_RUNTIME_DIR`. The container gets:
  - the checkout, bind-mounted at its own host path, and for a worktree
    the repository's shared `.git` dir, read-only, at its own path: the
    worktree's `.git` pointer resolves and the flake (a git flake) sees the
    tracked files, with no `path:` special case;
  - the `gates.sh` that was called, mounted at `/ferrispad-gates.sh`
    (the hook calls the copy that ships with it, as on Linux);
  - named volumes: `ferrispad-gates-nix` (`/nix`, seeded from the image
    the first time), `ferrispad-gates-cargo` (`/root/.cargo`) and
    `ferrispad-gates-target-<cksum of the checkout path>`
    (`CARGO_TARGET_DIR=/ferrispad-target`). The Linux build never touches
    the host's `target/`;
  - only the environment it is given with `-e`; the test seams
    `FERRISPAD_GATES_CMD` / `FERRISPAD_GATES_XVFB` pass through when set;
  - an FHS `/bin` and `/usr/bin`: links to the image's tools, as a
    distribution has them, and `/usr/bin/true` as a script of its own (see
    *Findings*).
  - If Docker is not running, gates.sh fails with "Docker is not running:
    start Docker Desktop" and the hook blocks the commit.
- **The same on bash 3.2:** gates.sh uses `${a[@]+"${a[@]}"}` for the
  possibly empty `devshell` array (an empty array is "unbound" under
  `set -u` before bash 4.4). On Linux this expands to the same words, so
  the commands run there are the same as before.
- **Hook tests** (`.claude/hooks/test-pre-commit-gates.sh`):
  - the hook runs under the bash that runs the file (`$BASH`), so
    `/bin/bash <file>` tests bash 3.2 and `bash <file>` bash 5;
  - the temp dir is resolved with `pwd -P` (macOS's `/var` is a link to
    `/private/var`; cases 16 and 27 failed on macOS before for that
    reason alone);
  - new seams in gates.sh: `FERRISPAD_GATES_OS` (replaces `uname -s`; the
    suite sets `Linux`, the Darwin cases set `Darwin`) and
    `FERRISPAD_GATES_DOCKER` (replaces `docker`);
  - case 38: a `python3` that fails makes the hook refuse the commit
    without gating anything;
  - cases 39–41: the Darwin path through a stand-in `docker` that records
    its arguments and runs the mounted script as the container would (Linux,
    only the `-e` environment). A clean worktree passes and is the one
    gated; the arm64 platform, the worktree and read-only `.git` mounts, the
    target dir and the two cache volumes are checked; a broken worktree
    blocks; Docker not running blocks, and the log says why.

### Findings

- **Two tests assume FHS paths, not an architecture.** In the bare
  `nixos/nix` image, `plugin_run_accepts_venv_symlink_to_system_binary`
  panicked "a system `true`" (it looks for `/usr/bin/true` or `/bin/true`),
  and `live_resize_relayouts_without_the_main_loop` failed "terminal grid
  still None" because the terminal panel spawns `/bin/cat`. Both pass on
  Fedora and CI, and would fail the same way on a NixOS host. The container
  now has the FHS layout; the tests are unchanged.
- **The image's coreutils is one multi-call binary.** It reads its name
  from argv[0]: linked as `.venv/bin/ruff`, `true` printed nothing and
  exited 1 (`Ok(false)`). So `/usr/bin/true` is a two-line `sh` script.
- No test depended on arm64 vs x86_64: the full suite passed in the arm64
  container.
- The hook's timeout is 600 s (`.claude/settings.json`). The very first
  container run on a Mac (cold volumes) took 4 min 19 s here, under it;
  on a slow network it may not be.

### Verification (2026-12-12)

| Where | Command | Result |
|---|---|---|
| macOS 27, M1 Pro, Docker 28.2.2 | `/bin/bash scripts/gates.sh`, cold volumes | fmt + clippy green, then 1 test failed (the FHS finding); 4 min 19 s |
| macOS | `/bin/bash scripts/gates.sh`, warm, after the FHS fix | exit 0, **1092 passed, 0 failed, 4 ignored**, 35 test binaries; 39 s (25 s on another warm run) |
| macOS | UI suites in that run | `ui_dialogs` 6, `ui_panels` 4, `ui_surfaces` 4, `start_page_layout` 4, `settings_dialog_layout` 4, `ui_layout_label_height` 4, `fltk_main_thread` 37: all passed with `FERRISPAD_REQUIRE_UI_TESTS=1`, which panics instead of skipping without the private display |
| macOS | `/bin/bash .claude/hooks/test-pre-commit-gates.sh` | "hook under /bin/bash (3.2.57(1)-release)", 101 passed, 0 failed |
| macOS | `bash .claude/hooks/test-pre-commit-gates.sh` | "hook under /opt/homebrew/bin/bash (5.3.20(1)-release)", 101 passed, 0 failed |
| macOS | `git commit` of `41bc070` | the hook ran the container gates and let it through |
| macOS | a staged `fn  t0194_fmt_probe( ){}` in `src/lib.rs`, `git commit` | refused: "pre-commit quality gates FAILED … Diff in …/src/lib.rs:3"; reverted, and the next commit went through |
| Fedora (x86_64, Nix), fresh clone of `41bc070` in `/tmp` | `bash .claude/hooks/test-pre-commit-gates.sh` | 101 passed, 0 failed |
| Fedora | `scripts/gates.sh` | exit 0, 1092 passed, 0 failed, 183 s |

No window opened on the Mac's screen: the container has no display but its
own Xvfb, and the UI tests' display check passed.

Disk on the Mac: `ferrispad-gates-nix` 3.7 GB, `ferrispad-gates-cargo`
164 MB, one target volume 5.5 GB per checkout. To start over:
`docker volume rm ferrispad-gates-nix ferrispad-gates-cargo ferrispad-gates-target-<n>`.

Nothing was installed for this ticket (no Homebrew formula, no Nix on the
host); it uses Docker Desktop and the `nixos/nix:2.36.0` image.

## Acceptance criteria

- [x] `scripts/gates.sh` passes on macOS with the UI tests required and run.
- [x] The hook works under `/bin/bash` 3.2 and fails closed when it cannot
      parse.
- [x] Hook tests green on macOS and Linux.
- [x] Linux behaviour unchanged.
- [x] fmt, clippy and test gates pass with zero warnings.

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
