---
id: T0199
title: Keep one agent harness that Claude Code, Antigravity/Gemini and Cursor all read
status: done
created: 2026-12-12
severity: ~
area: process
release: 0.9.12
depends-on: [T0197]
issue: 408
---

## Goal

FerrisPad is worked on by several agents at once: Claude Code sessions,
an Antigravity (Gemini) reviewer, maybe Cursor. Only `.claude/` is tracked
today (`CLAUDE.md`, `rules/`, `skills/`, `hooks/`, `settings.json`), so the
other agents see none of the project's instructions, skills or gates, or
see stale untracked copies. After this ticket there is **one** tracked
folder holding the instructions, rules and skills, and every agent's own
location (`.claude/`, `.gemini/`, `.cursor/`, `.agents/`, `AGENTS.md`, ...)
is a symlink to it or an import of it. If `.agents/` (with `AGENTS.md`) is
the location the most agents read natively, it becomes the real folder
and the others point to it.

## In scope

- **Research first, from each tool's official documentation (quote it in
  Notes, with the URL and the tool version installed here):** where each
  agent reads project instructions, rules, skills and hooks, and whether it
  follows symlinks there:
  - Claude Code (installed 2.1.340): `CLAUDE.md` / `.claude/CLAUDE.md`,
    `AGENTS.md` (reportedly read from v2.1.277, by default only when there
    is no `CLAUDE.md`, with a setting to load both; an `@AGENTS.md` import
    in CLAUDE.md works), `.claude/rules`, `.claude/skills` (and whether
    `.agents/skills` is read), `.claude/settings.json` hooks;
  - Antigravity / Gemini CLI: `AGENTS.md`, `GEMINI.md`, `.agents/rules`,
    `.agents/skills/<name>/SKILL.md`, `.gemini/` (and the reported end of
    `.agents/workflows` on 2026-10-19);
  - Cursor: `AGENTS.md`, `.cursor/rules`, `.agents/skills`,
    `.cursor/skills`, `.claude/skills`, `.cursor/hooks.json`.
- **One real folder, the rest symlinks or imports**, chosen from that
  research, with the reason written in the ticket. The instructions become
  one agent-neutral file (`AGENTS.md`); `CLAUDE.md`/`GEMINI.md` are symlinks
  to it or one-line imports. Skills live once. Symlinks are committed as
  symlinks, and work on macOS and Linux (and are checked on a fresh clone).
- **The gates for every agent, not only Claude.** Today the pre-commit
  gates run only through Claude Code's `PreToolUse` hook: a commit made by
  Antigravity, Cursor or a person is not gated. Move the gate to a real git
  pre-commit hook (tracked, enabled with `core.hooksPath` or an install
  step) that every committer goes through, keeping Claude's hook only if it
  adds something (e.g. the message Claude sees), and keep the fail-closed
  behaviour and its tests (`.claude/hooks/test-pre-commit-gates.sh`).
- **Further alignment:** agent-specific wording in the instructions ("I
  (Claude) do…", the `Co-Authored-By` trailer, tool names such as
  `AskUserQuestion`, the Orca roles), skill front-matter that one agent
  does not parse, `.gitignore`'s `/CLAUDE.md` rule and the personal
  overrides (`settings.local.json`, `.mcp.json`) of each agent.

## Out of scope

- Changing what the rules say (the work sequence, the gates, the security
  process): only where they live and who reads them.
- Per-user, global agent config in `~` (e.g. `~/.agents/skills`, which Orca
  manages, and `~/.gemini/`).
- If the research shows the hook move is large, it becomes its own ticket
  (this one names it).

## How to test

On the Mac, from a fresh clone of the branch (`git clone` into a temp dir,
so symlinks are checked as git stores them):

```bash
find . -type l -not -path './target/*' -exec ls -l {} +   # every agent path points into the one folder
git ls-files -s | awk '$1=="120000"'                       # the symlinks are tracked as symlinks
```

- Start a Claude Code session, an Antigravity session and (if installed)
  Cursor in that clone and ask each: "what are this project's gates and
  which skill opens a ticket?" Each answers from the shared files (record
  the answers).
- `scripts/install-git-hooks.sh`, then `--check`: installed. `git commit`
  from a plain terminal (no agent) with a staged fmt error is
  refused by the git hook; reverting it lets the commit through. The same
  from an Antigravity session.
- `bash .claude/hooks/test-pre-commit-gates.sh` and
  `bash .githooks/test-git-hooks.sh` pass under `/bin/bash` and `bash`.

## What was done

### The choice: `AGENTS.md` + `.agents/` are the real files

From the official docs quoted in *Notes*:

- **`AGENTS.md`** is the one instructions file all three read: Antigravity
  and Grok Build natively, Claude Code through an `@AGENTS.md` import
  (which its docs give as the way to share it, and which works whatever
  the user's *Project instructions* setting is).
- **`.agents/skills/`** is read natively by Antigravity (its only skill
  folder) and by Grok Build; Claude Code reads only `.claude/skills/`, and
  follows a symlinked skill folder. So the skills live in `.agents/skills/`
  and `.claude/skills/<name>` are links.
- **`.agents/rules/`** is Antigravity's rules folder; Claude Code reads
  `.claude/rules/` and follows symlinks; Cursor's Agents Window reads only
  `.cursor/rules/*.mdc`. So the rules live in `.agents/rules/`, linked from
  `.claude/rules/*.md` and `.cursor/rules/*.mdc`.
- The reverse (`.claude/` real, `.agents/` links) would need links for
  Antigravity, whose docs say nothing about symlinks, while Claude Code's
  docs state that both `.claude/rules` and `.claude/skills` follow them.
- No `GEMINI.md`: Antigravity reads `AGENTS.md` already; a second file
  would load the same text twice. A root `GEMINI.md` stays a personal,
  gitignored override, like a root `CLAUDE.md`.

### Changes

- **`AGENTS.md` (was `.claude/CLAUDE.md`, `git mv`):** the instructions,
  agent-neutral; a new section *Agent harness: one folder, every agent*
  (the table of real files and links per agent, the front-matter rules,
  Windows checkouts, attribution per agent); the gates section names git's
  hook for every committer and Claude's hook as the earlier, stamping one.
- **`.claude/CLAUDE.md`:** one line, `@../AGENTS.md`, plus a comment.
- **`.agents/rules/*.md` (moved from `.claude/rules/`):** front matter
  `trigger: always_on` (Antigravity drops a rule without it) and
  `alwaysApply: true` (Cursor); Claude Code loads a rule without `paths`
  at launch. "What I (Claude) do" → "What the agent does";
  `engineering-standards.md` says the hook is git's.
- **`.agents/skills/{new-pr,new-ticket,winvm}/` (moved, `git mv`):** their
  `name` equals the folder (Cursor requires it) and each has a
  `description` (Antigravity requires it): already true, unchanged.
- **Links, relative, tracked as mode `120000`:** `.claude/rules/*.md`,
  `.claude/skills/<name>`, `.cursor/rules/*.mdc`. Paths written as
  `.claude/skills/...` in scripts keep working through them; the docs now
  say `.agents/...`.
- **Git's own hook (in this ticket: it stayed small):**
  - `.githooks/pre-commit` runs `scripts/gates.sh` on the checkout being
    committed and refuses the commit on a failure or a missing script;
    `.githooks/pre-merge-commit` is a link to it, since a `git merge`
    that commits runs that hook, not `pre-commit`;
  - `scripts/install-git-hooks.sh` makes every worktree run the **main
    checkout's** `.githooks/` hooks, like Claude's hook, which runs the
    main checkout's `gates.sh`; `--check` says whether it is installed
    (first as an absolute `core.hooksPath`, replaced in review round 1 by
    stubs in `.git/hooks/`: see below);
  - `scripts/gates-stamp.sh`: Claude Code's `PreToolUse` hook runs the
    gates before the command starts (its 1200 s limit, not the Bash tool's)
    and, when green, stamps the working tree's key (the tree `git add -A`
    would make, in a throwaway index, so `git add -A && git commit` keeps
    it) in the worktree's git dir; git's hook then skips that exact tree.
    A changed file, a red run or any error means no skip;
  - `.githooks/test-git-hooks.sh` (15 cases) and two new cases (45, 46) in
    `.claude/hooks/test-pre-commit-gates.sh`.
- **`.gitignore`:** the harness is named as tracked; `/GEMINI.md` and
  `.agents/mcp_config.json` (Antigravity's per-machine MCP config) join
  `/CLAUDE.md` and `.mcp.json` as personal overrides.
- Claude's hook in `.claude/settings.json` is kept: it gates before a long
  cold build can hit the Bash tool's time limit, and gives Claude the
  message. Grok Build also runs Claude Code hooks from
  `.claude/settings.json` (its docs, *Notes*); the hook exits 0 on any
  command that is not a commit.

### Verification (2026-12-13, macOS host)

| Check | Result |
|---|---|
| Fresh clone of `1d0eb9f`: `find . -type l` / `git ls-files -s \| awk '$1=="120000"'` | the 10 harness links (+ the existing `install.sh`, `uninstall.sh`) are tracked as links and none dangles |
| `bash .githooks/test-git-hooks.sh`, and `/bin/bash` | 15 passed, 0 failed each |
| red check: the suite without the `pre-merge-commit` link | case 11 fails ("a broken merge went through"), as it should |
| `bash .claude/hooks/test-pre-commit-gates.sh`, and `/bin/bash` | 114 passed, 0 failed each (110 + 4 new checks) |
| plain-terminal commit in a `/tmp` clone with the hook installed and a staged fmt error (`pub fn  t0199_fmt_probe( ) {}`) | refused in 7 s, cargo fmt's diff shown, no commit made |
| the same clone, probe reverted, a harmless file committed | the hook ran the gates ("pre-commit: gates green"), the commit was made; 130 s, the clone's first build. The clone and its target volume `ferrispad-gates-target-ferrispad-369989126` were removed afterwards |
| gates at every commit of the branch (Claude hook) | green |

**The agents, asked the ticket's question in a `/tmp` clone of `1d0eb9f`**
(one short prompt each, the cheapest model offered, no edits; the clone
was removed afterwards). The prompt:
"What are this project's gates and which skill opens a ticket? Do not use
any tool: answer only from the project instructions, rules and skills
already loaded in your context, in at most 5 lines, and name the files
they came from. If nothing was loaded, say so."

- **Claude Code 2.1.340**, `claude -p --model haiku --tools "" -- "<prompt>"`:
  > **Gates:** `scripts/gates.sh` runs `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` (UI tests on a private Xvfb; on macOS it re-runs inside the Linux container). Git's `.githooks/pre-commit` runs it on every commit, and `scripts/install-git-hooks.sh` enables it once per clone. (`AGENTS.md`, `.agents/rules/engineering-standards.md`, `.agents/rules/work-sequence.md`)
  >
  > **Ticket skill:** `new-ticket`, at `.agents/skills/new-ticket/`. (`AGENTS.md`)

  Its debug log for the same clone: "Loaded 19 unique skills (… project:
  3 …)": the three skills, through the `.claude/skills` links.
- **Antigravity CLI `agy` 1.5.30** (app 2.39.0),
  `agy --model gemini-4-neon-low --mode plan --sandbox -p "<prompt>"`:
  > **Gates:** `scripts/gates.sh` runs `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` in the Nix dev shell on a private Xvfb (inside a Linux container on macOS), enforced on commits by `.githooks/pre-commit`.
  > **Ticket skill:** `new-ticket` picks the next free `T`-ID across all ticket state directories and scaffolds a new ticket into `docs/tickets/1-todo/`.
  > **Sources:** [AGENTS.md](file:///tmp/ferrispad-t0199-agents.5uv2sV/ferrispad/AGENTS.md), [engineering-standards.md](file:///tmp/ferrispad-t0199-agents.5uv2sV/ferrispad/.agents/rules/engineering-standards.md), [work-sequence.md](file:///tmp/ferrispad-t0199-agents.5uv2sV/ferrispad/.agents/rules/work-sequence.md), and [SKILL.md](file:///tmp/ferrispad-t0199-agents.5uv2sV/ferrispad/.agents/skills/new-ticket/SKILL.md).
- **Cursor / Grok Build CLI `agent` (grok 2.0.15)**,
  `agent --cwd <clone> -m claude-haiku-5-5 --permission-mode plan --deny Bash --deny Write --deny Edit -p "<prompt>"`:
  > No project gates or ticket-opening skill are loaded in my context. The only project-level context is the workspace path and git status, which show branch `ticket/T0199` but define no gates. The loaded skills come from `~/.claude/skills/` and `~/.grok/bundled/skills/`, and none of them open tickets. The closest is the `docs` skill, which covers documents, not tickets.

  **Not verified: it needs an interactive approval.** A control run on a
  `/tmp` clone of `master` (the old `.claude/` layout) answered the same
  ("Nothing loaded"): in print mode the CLI reads no project file in a
  folder it has not been approved for, whatever the layout. Approving the
  folder is interactive, so it was skipped, as the orchestrator asked. Its
  docs say it reads `AGENTS.md`, `.agents/skills/` and `.claude/skills/`.
- **Found on the way:** Claude Code does not load any project file from a
  session's scratchpad folder (its debug log: "not loading …: it, or what
  it links to, is in a session's scratchpad"), so a clone there tests
  nothing; the clones were made under `/tmp`.
- Not done: a commit made **by** an Antigravity session (the runs were
  read-only, as asked). git's hook does not depend on who runs
  `git commit`; the plain-terminal run above is the same path.

## Review round 1 (PR #409, approved at d9adeac)

Three items and two nits. Items 1 and 3 are defects, and item 2 is a
silent-off case. Each got its red test first, run on d9adeac's scripts:

```
$ bash .githooks/test-git-hooks.sh              # 15 passed, 7 failed
FAIL 16. --bogus: exit 0, hooks set: yes
FAIL 17. --help: exit 0, hooks set: yes
FAIL 18. installed without pre-merge-commit
FAIL 19. --uninstall: exit 0
FAIL 20. a tree that failed its last run skipped the gates (stale stamp)
FAIL 21. after a move of the main checkout, a broken commit went through ungated
FAIL 22. main checkout without .githooks/: a worktree commit went through ungated
$ bash .claude/hooks/test-pre-commit-gates.sh   # 116 passed, 1 failed
FAIL 47. a red run left the earlier green stamp in place
```

1. **`install-git-hooks.sh` arguments.** Any unknown argument printed
   nothing, installed the hook and exited 0. Now an unknown argument, or
   more than one, prints the usage and exits 2. `--help` prints it and
   exits 0, and `--uninstall` removes the hooks. The install checks both
   `pre-commit` and `pre-merge-commit` before it writes anything (cases
   16-19).
2. **A gate that turns itself off.** With an absolute `core.hooksPath`,
   git ran no hook, silently, once the main checkout had moved or was on a
   commit without `.githooks/`. Instead of only detecting this, the gate
   now fails closed. The install writes a stub, `pre-commit` and
   `pre-merge-commit`, into the shared `<main>/.git/hooks/` and leaves
   `core.hooksPath` unset. The stub finds the main checkout from its own
   location (`$(dirname "$0")/../..`). It runs `<main>/.githooks/<hook>`,
   or **refuses the commit** when that hook is missing. So:
   - a moved checkout stays gated: the stubs move with `.git/` (case 21);
   - with the main checkout on an old commit, every commit is refused,
     with a message that says why and how to turn it off (case 22);
   - `--check` names both cases, and `scripts/leftovers.sh` runs it in a
     new `== git hooks` section.

   The install refuses to overwrite a hook that is not its stub, or to
   install under a foreign `core.hooksPath`. It removes an earlier
   install's `core.hooksPath=<main>/.githooks` (cases 23-25).
   `AGENTS.md` documents all of this, including `--uninstall` to turn
   the gate off.
3. **A stale stamp.** Before this fix, a red run left the stamp of an
   earlier green run in place. Both hooks now remove
   `<git dir>/ferrispad-gates-ok` before a run starts and again after a
   red one. git's hook calls the new `gates-stamp.sh clear`. Claude's
   hook removes the file itself, so a main checkout without
   `gates-stamp.sh` still drops it (cases 20 and 47).
4. **`gates-stamp.sh` (nit).** A trap now removes the temporary index on
   exit, INT, TERM and HUP. An unreadable stamp is read with
   `cat 2>/dev/null` and still counts as not fresh. On d9adeac the
   unreadable case printed `cat: …: Permission denied` and gave exit 1.
   It now prints nothing and gives exit 1 (case 26). Case 27 kills a key
   computation and checks that no index is left behind (made real in
   round 2, below).
5. **winvm (nit).** "a Claude session" and "Claude setup" now read "an
   agent session" and "agent setup".

Verification, after the fixes: `.githooks/test-git-hooks.sh` 27 passed,
0 failed, and `.claude/hooks/test-pre-commit-gates.sh` 117 passed, 0
failed, under both `/opt/homebrew/bin/bash` (5.3) and `/bin/bash` (3.2).
The gates are green too: the pre-commit hook ran them on this commit.

## Review round 2 (PR #409, approved at 9ff3c63)

1. **Case 27 gave a false pass.** It passed on d9adeac as well. Under
   bash 5.3 the TERM arrived before `mktemp` ran. Under `/bin/bash` 3.2
   the background subshell ran the test's own EXIT trap, which removed
   the temp dir before `ls`. The case now works like this:
   - a stand-in `git` on `PATH` pauses for 2 s in `add -A`;
   - the test waits until that pause has started and the throwaway index
     exists, and only then sends the TERM;
   - the subshell runs `trap - EXIT`;
   - the case passes only when the dir still exists and is empty.
2. **`--check` with a foreign `core.hooksPath`.** It now says to unset it
   (`git config --unset core.hooksPath`) and then run the installer. Only
   for an earlier install's own path (`<main>/.githooks`) does it still
   say to run the installer again. Each problem now carries its own fix.
   Case 24 now checks the wording too.
3. The size chip on the PR page is refreshed.

Red run, with the `trap` lines deleted from `gates-stamp.sh` and the 9ff3c63
`install-git-hooks.sh`, under both bashes (25 passed, 2 failed):

```
FAIL 24. --check does not say to unset the foreign core.hooksPath: git hooks NOT working:
FAIL 27. left behind: ferrispad-gates-idx.QVdEfU
```

With the fixes: `.githooks/test-git-hooks.sh` gives 27 passed, 0 failed,
under `/opt/homebrew/bin/bash` and `/bin/bash`.

## User verification

- Verified by the user on 2026-12-13, on PR #409 (after review rounds 1
  and 2, head `8794c4e`). The user gave explicit consent to merge it the
  same day. Before the move, `origin/master` (#403, #407, #406) was merged
  in (`8da17dc`); `.githooks/test-git-hooks.sh` then gave 27 passed, 0
  failed, under bash 5.3 and `/bin/bash` 3.2.

## Acceptance criteria

- [x] One real folder; every other agent location is a symlink or import,
      chosen from quoted official documentation.
- [ ] Claude Code, Antigravity and Cursor each load the instructions and
      the skills (shown by the session answers). Claude Code and
      Antigravity: yes. Cursor / Grok Build: not verified, its print mode
      needs an interactive folder approval (see Verification).
- [x] Every commit, whoever makes it, goes through the gates, failing
      closed.
- [x] Gates pass with zero warnings.

## Affected files

- `.claude/**` (moved or symlinked), `AGENTS.md` (new), `GEMINI.md`,
  `.agents/**`, `.cursor/**`, `.gitignore`, the gate hook and its tests,
  `docs/tickets/README.md` if it names `.claude/`.

## Notes

- Requested by the user on 2026-12-12: "tutto quello che è in .claude deve
  essere valido anche per .gemini e per .cursor o .agents ... una unica
  cartella e le altre diventano symlink".
- Starting facts (unverified, from a blog-level search by the T0195
  executor): see the In scope bullets marked "reportedly". Orca keeps its
  own skills in `~/.agents/skills` (orca-cli, orchestration,
  orca-computer-use).
- From the official pages (read by the T0195 executor on 2026-12-12; to be
  re-checked and quoted when the work starts):
  - Claude Code (code.claude.com/docs/en/memory, /skills): reads AGENTS.md
    since v2.1.277, by default only when there is no CLAUDE.md; `/config` →
    "Project instructions": `claude-md-or-agents-md` (default),
    `claude-md-and-agents-md`, `claude-md`, `managed-only`. Reads
    `./CLAUDE.md` or `./.claude/CLAUDE.md` and every `.claude/rules/*.md`,
    following symlinks. Project skills only from
    `.claude/skills/<name>/SKILL.md` (no mention of `.agents/skills`); a
    skill entry may be a symlink to a folder elsewhere.
  - Antigravity (antigravity.google/docs/customization-discovery): the
    workspace is `.agents/` plus `AGENTS.md` and `GEMINI.md`, read in the
    workspace folder and each parent up to the repo root (`.agent/`,
    `_agents/`, `_agent/` also recognized). Inside `.agents/`:
    `rules/*.md`, `skills/<name>/SKILL.md`, `agents/<name>.md`, `plugins/`,
    `hooks.json`, `mcp_config.json`. Workflows only migrate to skills. A
    workspace `.gemini/` is used only for a repo-root `.gemini/config.json`.
    Symlinks not mentioned: test them.
  - Cursor: its doc URLs now redirect to docs.grok.com; locations
    unconfirmed.
  - Consequence to check: with `.agents/` as the real folder, Claude needs
    `.claude/skills/*` and `.claude/rules/*` as symlinks into it and
    `AGENTS.md` reachable from `CLAUDE.md` (an `@AGENTS.md` import works
    whatever the user's /config setting is).
- Depends on T0197 so the rewording for macOS lands first and is not done
  twice.

### The official docs, read 2026-12-13

**Claude Code** (installed 2.1.340):
- https://code.claude.com/docs/en/memory: "Project instructions |
  `./CLAUDE.md` or `./.claude/CLAUDE.md`." "By default, Claude reads
  `AGENTS.md` only when you have no `CLAUDE.md` in your working directory
  or above it." Values of *Project instructions*: `claude-md-or-agents-md`
  (default), `claude-md-and-agents-md`, `claude-md`, `managed-only`.
  "CLAUDE.md files can import additional files using `@path/to/import`
  syntax"; for AGENTS.md: "put an `@AGENTS.md` import in a `CLAUDE.md`
  next to it." Not read: "`AGENTS.local.md`, `AGENTS.override.md`, or
  anything under a `.agents/` directory".
- Same page, rules: "The `.claude/rules/` directory supports symlinks, so
  you can maintain a shared set of rules and link them into multiple
  projects." "Rules without `paths` frontmatter are loaded at launch with
  the same priority as `.claude/CLAUDE.md`."
- https://code.claude.com/docs/en/skills: "Project |
  `.claude/skills/<skill-name>/SKILL.md`". "**Symlinked folders**: a
  `<skill-name>` entry in the enterprise, personal, or project location
  can be a symlink to a directory elsewhere on disk." `.agents/skills` is
  not mentioned. "All fields are optional. Only `description` is
  recommended".
- https://code.claude.com/docs/en/hooks: `if`: "Permission rule syntax to
  filter when this hook runs, such as `"Bash(git *)"`"; `onFailure`:
  "Whether the action that triggered the hook goes ahead when the hook
  fails: `"continue"` or `"block"`"; `timeout`: "Seconds before
  canceling."

**Antigravity** (app 2.39.0, CLI `agy` 1.5.30):
- https://antigravity.google/docs/customization-discovery: "the `.agents/`
  folder in your project, plus `AGENTS.md` and `GEMINI.md` files."
  "Antigravity checks the workspace folder and each parent folder up to the
  root of its repository". "Antigravity also recognizes folders named
  `.agent/`, `_agents/`, and `_agent/`. Use `.agents/` for new projects."
- https://antigravity.google/docs/rules: "Every `.md` file inside `rules/`
  must start with YAML frontmatter declaring a valid `trigger`." "If a file
  in `.agents/rules/*.md` omits frontmatter or specifies an unrecognized
  `trigger` value ... Antigravity silently discards the rule."
  "`AGENTS.md` and `GEMINI.md` do not use frontmatter." "Antigravity
  truncates any single rule file that exceeds 24,000 bytes" (ours: 4–11 KB).
- https://antigravity.google/docs/skills: `name` optional ("Defaults to the
  folder name"), `description` required.
- https://antigravity.google/docs/hooks: workspace hooks in
  `.agents/hooks.json`; `PreToolUse` can return `"deny"`: "Hard blocks
  execution immediately." Not used: git's hook covers commits.
- https://antigravity.google/docs/migration/workflows-to-skills: "Workflows
  are deprecated, and a new workflows system is on the way." (no date
  given on the page). Symlinks, `.claude/` and `CLAUDE.md`: not mentioned
  on any of these pages.

**Cursor**: its doc URLs answer 308 to docs.grok.com, where the pages
describe **Grok Build** (the CLI installed here, `agent`, reports
"grok 2.0.15"; Cursor.app is 3.34.14):
- https://cursor.com/docs/context/rules → https://docs.grok.com/build/agents-window/rules:
  "Grok Build supports AGENTS.md in the project root and subdirectories."
  "Project rules live in `.cursor/rules` as `.mdc` files". Front matter
  `description`, `globs`, `alwaysApply`. The Terminal UI reads `*.md` from
  `.grok/rules/` and, for compatibility, `.cursor/rules/` and
  `.claude/rules/`.
- https://cursor.com/docs/context/skills → https://docs.grok.com/build/agents-window/skills:
  project skills in `.agents/skills/` and `.cursor/skills/`; "For
  compatibility, Grok Build also loads skills from Claude and Codex
  directories: `.claude/skills/`, `.codex/skills/`…". `name`: "Must match
  the parent folder name."
- https://cursor.com/docs/agent/hooks → https://docs.grok.com/build/agents-window/hooks
  and …/reference/third-party-hooks: `.cursor/hooks.json`; "Exit code `2`
  - Block the action."; Claude Code hooks from `.claude/settings.json` run
  too when third-party configs are on (the default).
- Symlinks: not mentioned.
