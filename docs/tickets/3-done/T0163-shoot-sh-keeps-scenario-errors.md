---
id: T0163
title: shoot.sh shows why a scenario failed instead of exiting silently
status: done            # todo | review | done
created: 2026-12-10
severity: minor
area: process
release: 0.9.11
depends-on: []
issue: 335
---

## Goal

When a scenario fails, `.claude/skills/new-pr/shoot.sh` exits with status 2
and prints nothing, so the reason is lost. For example, a scenario names a
fixture that is not in the `fixtures/` folder next to it. The script does
write the reason (`no fixture: <path>`, `usage: ...`, `die` messages), but it
writes to a stderr that was closed earlier. The person or agent running it
sees only the exit code and has to read the script to guess what went wrong.

The cause is the first line of the "Inner half", `shoot.sh:119`:

```bash
exec 9>&- 2>/dev/null || true
```

The intent was to close fd 9 and hide any error from closing it. But `exec`
with only redirections applies **all** of them to the shell itself. So
`2>/dev/null` stays in force for the rest of the run, and every later
message to stderr goes to `/dev/null`.

## In scope

- Close fd 9 without redirecting the shell's stderr: either a plain
  `exec 9>&-` (bash does not complain when fd 9 is already closed), or the
  redirection kept local, as in `{ exec 9>&-; } 2>/dev/null`.
- A regression check, `.claude/skills/new-pr/test-shoot-errors.sh` (next to
  `test-page-dir.sh`), that runs shoot.sh on a throwaway scenario naming a
  fixture that does not exist. It asserts that the exit status is 2 and that
  stderr contains `no fixture:`.
- A quick check of the rest of shoot.sh and compare.sh for any other
  `exec ... 2>/dev/null` with the same effect, fixed the same way.

## Out of scope

- Any change to what shoot.sh isolates: the private Xvfb, the D-Bus session,
  the file-dialog shims, the fresh config. `--selftest` must pass unchanged.
- Allowing fixtures somewhere other than `<scenario dir>/fixtures/`. The
  message, once visible, is enough.
- Messages the app itself writes to stderr during a shot.

## How to test

### Regression test

```bash
.claude/skills/new-pr/test-shoot-errors.sh
```

- Before the fix: it FAILS. shoot.sh exits 2, but stderr is empty, so the
  `no fixture:` assertion fails.
- After the fix: it passes and prints the `no fixture: ...` line it caught.

### Manual repro

1. Make a scenario in a scratch folder with `OPEN_FILES="missing.txt"` and no
   `fixtures/` folder next to it.
2. Run `.claude/skills/new-pr/shoot.sh target/debug/FerrisPad <outdir> <that scenario>`.
3. Expect `no fixture: <dir>/fixtures/missing.txt` on the terminal, then
   exit 2. Before the fix: exit 2 and nothing printed.

## Acceptance criteria

- [x] A scenario with a missing fixture prints `no fixture: ...` and exits 2.
- [x] A `usage` error in the inner half is printed too.
- [x] `test-shoot-errors.sh` failed before the fix and passes after it.
- [x] `shoot.sh --selftest <outdir>` passes.
- [x] A normal shot (one existing scenario in `docs/pr/scenarios/`, through
      `compare.sh`) still produces the same montage.
- [x] `scripts/gates.sh` is green.

## Affected files

- `.claude/skills/new-pr/shoot.sh:119`: the `exec` line.
- `.claude/skills/new-pr/test-shoot-errors.sh`: new.
- `.claude/skills/new-pr/SKILL.md`: one line naming the new check, if
  SKILL.md lists the skill's checks.

## Notes

- Found on 2026-12-10, while shooting a scenario placed outside
  `docs/pr/scenarios/`. Its fixture was missing, and shoot.sh exited 2 with
  no message.
- The test must never open a window on the user's desktop. It exits at the
  fixture check, before any app starts, but it runs shoot.sh the normal way
  (through the outer half and its private Xvfb). It must not bypass that.

## As built

- `shoot.sh`, the first line of the inner half: a bare `exec 9>&-`, with
  a comment on why it has no `2>/dev/null`. Closing fd 9 when it is
  already closed is no error, so nothing else is needed.
- The rest of `shoot.sh` and `compare.sh` has no other `exec` with a
  redirection. Every other `2>/dev/null` there belongs to one command
  (`kill`, `ps`, `xdotool`, `grep`, `git worktree remove`) and ends with it.
- `.claude/skills/new-pr/test-shoot-errors.sh`, in the style of
  `test-page-dir.sh`. It runs `shoot.sh` the normal way, through the outer
  half and its private Xvfb, with `/usr/bin/true` as the binary, which no
  case reaches. Two cases, each expecting exit 2 and a message on stderr:
  - `missing-fixture`: a throwaway scenario with `OPEN_FILES=(missing.txt)`
    and no `fixtures/` folder → `no fixture: `;
  - `usage`: an option the inner half doesn't know (`--bogus`) →
    `usage: shoot.sh`.
- Its temp folder is under `$HOME/.cache`, not `/tmp`. From the VSCode
  Flatpak, `shoot.sh`'s inner half runs on the host, which doesn't see the
  sandbox's `/tmp`. The folder is removed on exit.
- `SKILL.md`: the `--selftest` paragraph names the new check.

## Verification

- **Red**, before the fix (`../T0163.saved/red.log`). Both cases exit 2 with
  no message of their own; the first shows only nix's download line:
  ```
  FAIL missing-fixture: stderr 'unpacking 'https://channels.nixos.org/nixpkgs-unstable/nixexprs.tar.zst' into the Git cache...' lacks 'no fixture: '
  FAIL usage: stderr '<empty>' lacks 'usage: shoot.sh'
  2 failed
  ```
- **Green**, after it (`../T0163.saved/green.log`):
  ```
  ok missing-fixture: no fixture: /home/fedro/.cache/ferrispad-test-shoot-errors.o890c2/scen/fixtures/missing.txt
  ok usage: usage: shoot.sh <binary> <outdir> <scenario.sh> [--theme light|dark] [--font N] [--size WxH]
  all ok
  ```
- `shoot.sh --selftest`: exit 0, every check `ok`, no `FAIL`
  (`../T0163.saved/selftest.log`).
- **A real shot**: `compare.sh docs/pr/scenarios/editor.sh`, master
  `0b18ce9` against the branch, light and dark. It produces its three
  montages. The same scenario also ran with master's `shoot.sh` on the same
  binary: all six shots (editor, find-dialog, view-menu × light, dark) are
  pixel-identical to the new `shoot.sh`'s, and to master's build
  (`compare -metric AE` = 0, `../T0163.saved/pixel-diff.txt`).
- After every run the host sweep is clean: no Xvfb, private dbus-daemon or
  zenity left.

## Review

ferrispad-3a approved the head 16f445d with no nits: test-shoot-errors.sh
passes on the branch and fails with empty stderr against master's shoot.sh;
`--selftest` exits 0 and the host sweep is clean. CI 4/4 green on 16f445d.

## User verification

2026-12-10: the user verified the PR ("ok 334 e 336").
