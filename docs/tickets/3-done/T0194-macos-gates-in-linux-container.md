---
id: T0194
title: Run the quality gates and the pre-commit hook on a macOS host
status: done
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
- The hook's timeout is 1200 s, with `"onFailure": "block"`
  (`.claude/settings.json`, review round 2, the user's decision). The very
  first container run on a Mac (cold volumes) took 4 min 19 s here. A run
  that still exceeds the timeout refuses the commit; it no longer lets it
  through (see *Review round 2*).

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

### Review round 1 (PR #400, changes requested)

1. **`xvfb-run` from `flake.lock`:** `gates.sh` takes it with
   `nix shell --flake-registry "" --inputs-from . nixpkgs#xvfb-run`, so
   it comes from the flake's locked nixpkgs, not the global registry's
   floating `nixpkgs-unstable`. Before, every warm run downloaded
   `flake-registry.json` and `nixexprs.tar.zst`. The warm run went from
   39 s to 35 s, and its log has no `unpacking … nixexprs.tar.zst` line.
   With `docker run --network=none` on the cached store, the new form
   exits 0. The old one fails with "unable to download
   'https://channels.nixos.org/flake-registry.json'". This is the one
   change to the Linux commands: the same tool, from the pinned nixpkgs.
2. **The hook accepts only `commit` and `skip`.** Any other first line
   (empty, or one that a python3 wrapper or sitecustomize printed first)
   counts as a failed parse: the commit is refused, with "could not read
   the hook payload". Before, such a line was taken as the verdict, was not
   `commit`, and the hook exited 0 (fail open). Case 42 uses a `python3`
   wrapper that prints a warning, then runs the real one.
3. **The Nix volume is per image version** (`ferrispad-gates-nix-2.36.0`),
   and the image is pinned by tag and digest:
   `nixos/nix:2.36.0@sha256:746280551ddc1c72177d1a597c05eacac86dfaa18d5d649bf86411278bcd5470`.
   The old volumes were copied into the new names, then removed.
4. **The 3.2 run tests 3.2 throughout.** `run_gate` and the test's
   stand-in docker run `gates.sh` with `"${BASH:-bash}"`, the hook's own
   bash. Case 3 checks it: the stand-in `xvfb-run` records its parent's
   command line, which must start with `$BASH`.
5. **No container is left behind.** It is named
   `ferrispad-gates-<checkout name>-<cksum>`, and each run first runs
   `docker rm -f` on that name. The client is no longer `exec`'d: a trap
   on INT, TERM and HUP removes the container. Case 43 sends TERM to a
   `gates.sh` whose stand-in container is running: exit 143, two
   `rm -f <name>` calls (before the run and on the signal). The same leak
   showed in practice: killing an earlier client left its container
   running.
   - **What Claude Code does at a hook timeout** (its hooks doc, read
     through a summary because the page was cut off; not seen verbatim):
     the default, and the limit set here before round 2, are 600 s. A
     command hook that
     reaches its timeout is cancelled, its output is discarded, and for
     a PreToolUse hook it "doesn't block the tool call", unless the hook
     sets `onFailure: "block"`. Exit codes other than 0 and 2 are
     non-blocking errors in the same way. So **a timeout fails open: the
     commit runs ungated.** The doc does not say which signal cancels
     the hook. A SIGKILL skips the trap, and the next run's `rm -f`
     removes the container.
   - Left to the user in round 1: adding `"onFailure": "block"`, and a
     longer timeout. Both were done in round 2 (below).
7a. **The target volume names the checkout:**
   `ferrispad-gates-target-<checkout name>-<cksum>` (`docker volume ls`
   shows which worktree a volume belonged to).

Gates after the fixes: `/bin/bash scripts/gates.sh` exit 0, 1092 passed,
0 failed, 4 ignored, 35 s warm. Hook tests: 109 passed, 0 failed under
`/bin/bash` 3.2.57 and under bash 5.3.20.

### Review round 2 (the user's decision, and a reviewer nit)

- **`.claude/settings.json`:** the gates hook has `"timeout": 1200` (was
  600) and `"onFailure": "block"`. A hook that times out, crashes or
  exits with a code other than 0 or 2 now refuses the command; before,
  it let it run. The hook itself only exits 0 or 2.
- **`gates.sh` traps:** `docker rm -f "$name" >/dev/null 2>&1 || true;
  exit <code>`, so a signal always exits 130, 143 or 129 under `set -e`,
  even when `docker rm` fails. Case 44: a stand-in `docker rm` that
  fails, then TERM: exit 143. Without the `|| true` it exited 1.
- **The `onFailure` probe** (Claude Code 2.1.340, 2026-12-12). A
  throwaway git repo in the scratchpad, with its own
  `.claude/settings.json`: a PreToolUse Bash hook with `"if": "Bash(git
  *)"` and `"timeout": 5`. One `claude -p --model haiku` run per case,
  asking for exactly `git status --short`, with `--output-format
  stream-json`:

  | Hook | `onFailure` unset | `"onFailure": "block"` |
  |---|---|---|
  | `sleep 20` (times out) | `git status` ran; warning "A hook didn't answer in time, so it didn't check this action." (`hook_no_verdict`, `timed_out: true`) | blocked: "PreToolUse:Bash hook error: […]: timed out; blocking because onFailure is \"block\"" |
  | `exit 1` at once | `git status` ran (output `?? .claude/`, `?? f`) | blocked: "[…]: failed; blocking because onFailure is \"block\" No stderr output" |

  The timed-out hook was killed: the line it writes after its
  `sleep 20` never appeared, and no `sleep` process was left.
- Gates and hook tests: see the round-2 commit's verification below.

## User verification

- Verified by the user on 2026-12-12, on PR #400 (head `4f1777a`, after
  review rounds 1 and 2). The user gave explicit consent to merge it the
  same day.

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
- Review round 1, noted and not changed here:
  - the container runs on Docker's bridge network, so the tests have the
    network a Linux host gives them (the same trust as on Fedora);
  - malformed JSON on the hook's stdin parses as "skip", as before this
    ticket.
