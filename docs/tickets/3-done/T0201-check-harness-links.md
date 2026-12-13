---
id: T0201
title: Check that every shared skill and rule is linked for every agent
status: done
created: 2026-12-13
severity: ~
area: process
release: 0.9.12
depends-on: []
issue: 412
---

## Goal

Since T0199, skills, rules and instructions exist once, in `AGENTS.md`
and `.agents/`. Each agent reaches them from its own place through links:

- `.claude/skills/<name>` → `.agents/skills/<name>`;
- `.claude/rules/<rule>.md` and `.cursor/rules/<rule>.mdc` → `.agents/rules/<rule>.md`;
- `.claude/CLAUDE.md` imports `AGENTS.md`.

Antigravity reads `.agents/` directly. Claude Code reads only `.claude/`,
so a new skill or rule added to `.agents/` without its link is invisible
to Claude Code, and nothing reports it today. A broken or misdirected
link, or a regular-file copy where a link should be, would split the one
source into two that drift apart.

This ticket adds one check that fails on any of these. It runs before
every commit and in CI, and can also create the missing links.

## In scope

- **A check script:** `scripts/check-harness-links.sh`, read-only by
  default. It fails (exit 1, one line per problem) when:
  - a skill folder in `.agents/skills/` has no `.claude/skills/<name>`;
  - a rule in `.agents/rules/` has no `.claude/rules/<rule>.md` or no
    `.cursor/rules/<rule>.mdc`;
  - one of those paths exists but is not a symlink: a regular file or
    folder, which is a copy;
  - a link is absolute, or points somewhere other than its own
    `.agents/` counterpart;
  - a link is dangling: its target is gone, for example a skill was
    removed from `.agents/` but its link stayed;
  - `.claude/CLAUDE.md` does not import `@../AGENTS.md`;
  - a rule lacks `trigger: always_on` or `alwaysApply: true` in its front
    matter, or a skill's `SKILL.md` has a `name` that differs from its
    folder or no `description`. These are the T0199 conventions listed
    in `AGENTS.md`, under *Agent harness*.

  Other files under `.claude/` or `.cursor/` are left alone: `hooks/`,
  `settings.json` and other Claude-only files are not links by design.
- **`--fix`:** creates the missing relative links and removes dangling
  ones. It never replaces a regular file or folder: it reports it and
  leaves the choice to the person, because that may be the only copy of
  someone's edit.
- **Wiring:**
  - `scripts/gates.sh` runs the check first, before cargo, on both hosts.
    It costs well under a second, and the pre-commit hooks reach it
    through the gates.
  - `ci.yml` runs it in a step of its own, so a PR made without the
    hooks still fails.
  - `scripts/leftovers.sh` lists its result.
- **Tests:** `scripts/test-check-harness-links.sh` builds throwaway trees
  in a temp folder, one per failure above plus a clean one, and checks
  the exit code and message of each. It also checks that `--fix` repairs
  the missing and dangling cases but not the copy. It runs under macOS's
  `/bin/bash` 3.2 and bash 5. CI runs it next to the check. The gates do
  not run it: they run no script tests today.
- **Docs:** in `AGENTS.md`, under *Agent harness*, the steps to add a
  skill or a rule, and the check that enforces them. The same in the
  `new-ticket` skill only if it describes adding skills; otherwise
  nowhere else.

## Out of scope

- Making Claude Code read `.agents/` directly: it does not, which is why
  the links exist.
- Generating `.claude/settings.json` or hooks for other agents.
- Windows checkouts without `core.symlinks`, where links arrive as text
  files. The check runs on macOS, Linux and CI's Linux runner. On such a
  checkout it reports the copies and changes nothing.

## How to test

### The check's own tests

```bash
bash scripts/test-check-harness-links.sh            # bash 5
/bin/bash scripts/test-check-harness-links.sh       # macOS bash 3.2
```

- Expect: every case passes. Before the script exists the test fails with
  "No such file or directory" (red run recorded in the ticket).

### On the real tree

1. `scripts/check-harness-links.sh` on master: exit 0, no output, or one
   "ok" line.
2. `mkdir -p .agents/skills/demo && printf -- '---\nname: demo\ndescription: d\n---\n' > .agents/skills/demo/SKILL.md`,
   then run the check. Expect exit 1 and "`.claude/skills/demo` is
   missing".
3. `scripts/check-harness-links.sh --fix`, then the check again. Expect
   exit 0, and `ls -l .claude/skills/demo` shows
   `-> ../../.agents/skills/demo`.
4. `rm -r .agents/skills/demo`, then the check. Expect exit 1 and
   "`.claude/skills/demo` is dangling". Run `--fix` to remove the link,
   and `git status` is clean again.
5. `git commit` with a missing link staged in a scratch branch: the
   pre-commit hook refuses it, naming the link.

## What was done

### Changes

- **`scripts/check-harness-links.sh`** (new). Read-only by default; takes
  `[--fix] [<checkout>]` (default: the enclosing git checkout). For each
  `.agents/skills/<name>/` it wants `.claude/skills/<name>` →
  `../../.agents/skills/<name>`; for each `.agents/rules/<rule>.md` it
  wants `.claude/rules/<rule>.md` and `.cursor/rules/<rule>.mdc` →
  `../../.agents/rules/<rule>.md`. One line per problem, naming the path:
  `is missing`, `is a regular file, not a link`, `is a folder, not a
  link`, `is an absolute link`, `points to X, not Y`, `is dangling`, a
  link in those folders that is no skill's or rule's (`is not the link of
  any skill or rule in .agents/`), `.claude/CLAUDE.md does not import
  @../AGENTS.md`, a rule without `trigger: always_on` / `alwaysApply:
  true` in its front matter (only the YAML front matter at line 1 counts),
  a `SKILL.md` that is missing, has no `name`, a `name` other than its
  folder, or no `description`. Clean: exit 0 and one line, `harness links
  ok: 3 skills and 3 rules linked for Claude Code and Cursor`. Problems:
  exit 1. A usage error: exit 2. Files under `.claude/` and `.cursor/`
  that are not links (hooks/, settings.json, a Claude-only file) are left
  alone.
- **`--fix`** creates the missing links (relative, creating the parent
  folder if needed) and removes the dangling ones, printing `created …` /
  `removed …`; a regular file, a folder, an absolute or misdirected link
  stays reported (exit 1), untouched.
- **Portability.** Plain bash, no `awk` or `sed`: the front matter is read
  with `read`. Found while testing: the gates' container (`nixos/nix`,
  outside `nix develop`) has no `awk` and no `sed`, and the first version,
  with `awk`, failed every rule there. It needs only `readlink`, `dirname`,
  `basename`, `mkdir`, `ln`, `rm`, `grep`, `tr` and `git`, all in that
  image. bash 3.2 (no `mapfile`, associative arrays or `${v,,}`).
- **`scripts/test-check-harness-links.sh`** (new): 31 cases, 45 checks (52 cases, 92 checks after review round 1), on
  throwaway trees in a temp folder (a clean copy of the T0199 layout plus
  one defect each): the clean tree, every failure above with its message
  and "one line", keys outside the front matter, a quoted `name` and a
  folded `description`, Claude-only files left alone, `--fix` repairing the
  missing and dangling cases (links relative), `--fix` leaving a regular
  file, a folder and an absolute link unchanged, a checkout path with a
  space, the default checkout from a subfolder, an unknown option.
- **`scripts/gates.sh`** runs the check first, before the Darwin branch
  and before cargo: the checkout's own copy, so an older checkout (no
  `scripts/check-harness-links.sh`) is not judged by a layout it does not
  have. On macOS it runs on the host, before the container starts, and
  again inside it (review round 1 removed the variable that skipped the
  second run). Both commit hooks reach it through `gates.sh`.
- **`ci.yml`**: a `harness links` job (ubuntu-latest, no toolchain) that
  runs the check, then its tests.
- **`scripts/leftovers.sh`**: a last section, `== harness links`, with the
  check's output.
- **`AGENTS.md`**, *Agent harness*: "Adding a skill or a rule", three steps,
  and what the check enforces and where it runs. The `new-ticket` skill
  does not describe adding skills, so it is unchanged.
- **master's tree**: green as it is (3 skills, 3 rules); no file of master
  needed a fix.

### Verification (2026-12-13, macOS host)

Red run, before the check existed (`bash scripts/test-check-harness-links.sh`):

```
FAIL 1. a clean tree passes: exit 127, expected 0; output: /opt/homebrew/bin/bash: …/scripts/check-harness-links.sh: No such file or directory
…
15 passed, 30 failed (bash 5.3.20(1)-release)
```

Green:

```
$ bash scripts/test-check-harness-links.sh | tail -1
45 passed, 0 failed (bash 5.3.20(1)-release)
$ /bin/bash scripts/test-check-harness-links.sh | tail -1
45 passed, 0 failed (bash 3.2.57(1)-release)
$ scripts/linux-container.sh -- bash -c 'cd <checkout> && bash scripts/test-check-harness-links.sh | tail -1; bash scripts/check-harness-links.sh'
45 passed, 0 failed (bash 5.3.20(1)-release)
harness links ok: 3 skills and 3 rules linked for Claude Code and Cursor
```

The real tree, *How to test* steps 1–4:

```
$ scripts/check-harness-links.sh                       # 1: rc 0
harness links ok: 3 skills and 3 rules linked for Claude Code and Cursor
$ mkdir -p .agents/skills/demo && printf -- '---\nname: demo\ndescription: d\n---\n' > .agents/skills/demo/SKILL.md
$ scripts/check-harness-links.sh                       # 2: rc 1
.claude/skills/demo is missing: ln -s ../../.agents/skills/demo .claude/skills/demo (or run scripts/check-harness-links.sh --fix)
$ scripts/check-harness-links.sh --fix                 # 3: rc 0
created .claude/skills/demo -> ../../.agents/skills/demo
harness links ok: 4 skills and 3 rules linked for Claude Code and Cursor
$ ls -l .claude/skills/demo
lrwxr-xr-x@ 1 … .claude/skills/demo -> ../../.agents/skills/demo
$ rm -r .agents/skills/demo; scripts/check-harness-links.sh   # 4: rc 1
.claude/skills/demo is dangling (-> ../../.agents/skills/demo): its target is gone; remove it (or run scripts/check-harness-links.sh --fix)
$ scripts/check-harness-links.sh --fix                 # rc 0, git status clean again
removed .claude/skills/demo (dangling, -> ../../.agents/skills/demo)
harness links ok: 3 skills and 3 rules linked for Claude Code and Cursor
```

`gates.sh` through its seams (`FERRISPAD_GATES_OS=Linux
FERRISPAD_GATES_CMD=true FERRISPAD_GATES_XVFB=env`): the ok line and rc 0
on the clean tree; with `.agents/skills/demo` unlinked, the `is missing`
line and rc 1, before any cargo step. The hooks' own tests stay green under
both shells: `.githooks/test-git-hooks.sh` 27 passed,
`.claude/hooks/test-pre-commit-gates.sh` 117 passed.
`scripts/leftovers.sh` ends with `== harness links` and the ok line.

Step 5, a commit with `.agents/skills/demo` staged and unlinked: Claude
Code's hook (`.claude/hooks/pre-commit-gates.sh`, which runs this
checkout's `gates.sh`) refused it before any cargo step:

```
── pre-commit quality gates FAILED in …/T0201 — commit blocked ──
.claude/skills/demo is missing: ln -s ../../.agents/skills/demo .claude/skills/demo (or run scripts/check-harness-links.sh --fix)
```

git's own hook runs the **main checkout's** `gates.sh` (T0199, by
design), which is master's until this ticket lands there, so on this
branch it does not run the check yet; once master carries this
`gates.sh`, it runs each checkout's own `scripts/check-harness-links.sh`,
the same as above. (That run also hit the Docker stale-index glitch
described in `AGENTS.md`, right after a `git reset`.)

The full gates on the branch at 594ce6e, before review round 1 (`scripts/gates.sh`, warm): rc 0 in 32 s; the
first line is the ok line, printed once (on the host: the container gets
`FERRISPAD_GATES_LINKS_DONE=1`), then fmt, clippy and 1092 tests in 35
suites, 0 failed.

Note: *Affected files* below said `gates.sh` "runs the check and its
test"; *In scope* says the gates run no script tests, and that is what was
done: the gates run the check, CI runs the check and its test.

## Review fixes, round 1 (PR #413, changes requested at b3d1496)

Red tests first: 21 new cases (38 new checks) were added to
`scripts/test-check-harness-links.sh` and run before any fix:
`54 passed, 38 failed (bash 5.3.20(1)-release)`. After the fixes:
`92 passed, 0 failed` under bash 5.3, `/bin/bash` 3.2 and the Linux
container.

1. **[blocking] `FERRISPAD_GATES_LINKS_DONE` skipped the check.** Red:
   `FAIL 32. gates.sh on Linux runs the check whatever the environment:
   exit 0, expected 1` (on Darwin the case failed later, in the container,
   because the check had been skipped on the host). Fix, as the reviewer
   preferred: the variable and the skip are gone. On macOS the check runs
   on the host, before the container, and again inside it (about 0.1 s).
   Case 32 runs `gates.sh` with the variable set, on both paths, and
   expects the `is missing` line and rc 1.
2. **[blocking] `--fix` followed a linked harness folder out of the
   checkout.** Red: `FAIL 34. .claude/skills as a link: --fix fails: exit
   0, expected 1; output: removed .claude/skills/stale (dangling, ->
   ../../gone)` and `FAIL 35. … --fix changed …/outside31`; the same for
   `.claude/rules` and `.cursor/rules`, and rc 0 for the other five. Fix:
   before anything else, each of `.agents`, `.agents/skills`,
   `.agents/rules`, `.claude`, `.claude/skills`, `.claude/rules`,
   `.cursor`, `.cursor/rules` that is a link is reported (`<d> is a link
   (…): it must be a real folder of the checkout; nothing was checked or
   changed`) and the script exits 1, for the check and for `--fix`. Cases
   33–35 cover all eight, and check that the folder behind the link is
   unchanged (`ls -laR`).
3. **[blocking] Links in place of real files passed.** Red: `FAIL 37. a
   dangling rule link in .agents: exit 0 …: removed .claude/rules/gone.md`,
   `FAIL 38. --fix removed .claude/rules/gone.md`, the same for a skill
   (40, 41), and rc 0 for a rule or skill linking out (36, 39), a linked
   `SKILL.md` (42), `AGENTS.md` (43) and `.claude/CLAUDE.md` (44). Fix:
   any such entry is reported as `<path> is a link (…)`. Its `.claude/` and
   `.cursor/` links are then protected: they are not checked, created or
   removed, and `--fix` leaves them as they are.
4. **[non-blocking] CI token.** Red: `FAIL 45. ci.yml has no
   workflow-level permissions: contents: read`. Fix: `permissions:
   contents: read` at the workflow level. Every job only checks out,
   caches (the cache uses the runtime token) and uploads an artifact, so
   none needs more.
5. **[non-blocking] Empty or stray.** Red: `FAIL 46. no skill at all: exit
   0 …: 0 skills`, `FAIL 47. no rule at all: … 0 rules`, `FAIL 48. a stray
   file in .agents/skills: exit 0`, `FAIL 49. a stray folder in
   .agents/rules: exit 0`. Fix: `.agents/skills has no skill folder`,
   `.agents/rules has no rule`, `<e> is not a skill folder: …`, `<e> is not
   a rule: …`. Every entry is listed, hidden files aside.
6. **[nit] Front matter.** Red: `FAIL 50. a rule whose front matter never
   closes: exit 0`, `FAIL 51. a description of only '>': exit 0`, `FAIL
   52. a description of only '|': exit 0`. Fix: `fm_value` returns a value
   only once the closing `---` is reached; a block scalar (`>`, `|`, `>-`,
   `|-`, `>+`, `|+`) takes its indented lines, so an empty one is no
   description. A file now reports `has no front matter` (no `---` at line
   1) or `has no closing --- for its front matter`, once, instead of one
   line per missing field. Existing case 14 (keys with no front matter)
   now expects `has no front matter`. New case 53: a `|-` description with
   text passes.

The hooks' own tests stay green under both shells (27 and 117 passed).

## User verification

Verified by the user on 2026-12-13 at `e29b76e` (PR #413, after review
round 1), with explicit consent to merge PR #413 the same day. The
ticket moves to `3-done/` in this commit; the PR is squash-merged with
`--match-head-commit` on the head that carries it.

## Acceptance criteria

- [x] `scripts/check-harness-links.sh` detects every case in *In scope*,
      each with a one-line message naming the path.
- [x] `--fix` creates missing links and removes dangling ones, and never
      overwrites a regular file or folder.
- [x] The check runs in `scripts/gates.sh` (hence in both pre-commit
      hooks) and in `ci.yml`, and its result appears in
      `scripts/leftovers.sh`.
- [x] The tests pass under `/bin/bash` 3.2 and bash 5, and failed before
      the script existed.
- [x] `AGENTS.md` says how to add a skill or a rule and names the check.
- [x] `scripts/gates.sh` is green.

## Affected files

- `scripts/check-harness-links.sh` — new.
- `scripts/test-check-harness-links.sh` — new.
- `scripts/gates.sh` — runs the check and its test.
- `.github/workflows/ci.yml` — a step that runs the check.
- `scripts/leftovers.sh` — a "harness links" section.
- `AGENTS.md` — *Agent harness*: how to add a skill or a rule.

## Notes

- Origin: the user asked (2026-12-13) for one folder that every agent
  draws from, without keeping the same skill in more than one place.
  T0199 delivered the folder. This ticket guards the one manual step it
  left: the link for a new skill or rule.
- The links must stay relative (`../../.agents/...`), as T0199 made them:
  an absolute link breaks in every other clone and worktree.
