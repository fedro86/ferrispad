---
id: T0199
title: Keep one agent harness that Claude Code, Antigravity/Gemini and Cursor all read
status: todo
created: 2026-12-12
severity: ~
area: process
release: 0.9.12
depends-on: [T0197]
issue: ~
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
- `git commit` from a plain terminal (no agent) with a staged fmt error is
  refused by the git hook; reverting it lets the commit through. The same
  from an Antigravity session.
- `bash .claude/hooks/test-pre-commit-gates.sh` (or its new path) passes
  under `/bin/bash` and `bash`.

## Acceptance criteria

- [ ] One real folder; every other agent location is a symlink or import,
      chosen from quoted official documentation.
- [ ] Claude Code, Antigravity and Cursor each load the instructions and
      the skills (shown by the session answers).
- [ ] Every commit, whoever makes it, goes through the gates, failing
      closed.
- [ ] Gates pass with zero warnings.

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
