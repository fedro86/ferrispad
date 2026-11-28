---
id: T0125
title: The pre-commit hook refuses a commit whose checkout it cannot determine
status: review
created: 2026-11-28
severity: moderate
area: process
release: 0.9.11
depends-on: []
issue: 254
---

## Goal

A commit can be gated against the wrong tree. When the pre-commit hook
(`.claude/hooks/pre-commit-gates.sh`) cannot tell which checkout a `git commit`
runs in, it gates the main checkout (`master`) instead and lets the commit
through if `master` is green. The commit then lands untested.

Observed on 2026-11-28 in a worktree, with one Bash command:

    cat >> NOTES.md <<'EOF'
    it's a note
    EOF
    cd <worktree> && git commit -m "…"

The heredoc's apostrophe makes the shlex parse fail. The hook retries on the
text before the first `<<`, which is only the `cat`, so it finds no commit
there. Its regex fallback then sees `git commit` and gates `$REPO`, the main
checkout. The only sign is a `note:` line on stderr, which a quiet commit
does not show. "Fail closed" became "gate a different tree".

## In scope

- When the commit's checkout is unknown (empty `dir`, or not inside a git
  checkout), the hook **refuses** the commit (exit 2). It says why, and asks
  for `git commit` as its own command, or `git -C <dir> commit`. It no longer
  gates `$REPO` in its place.
- The heredoc retry also tries the text **after** the heredoc body, or walks
  every simple command it can parse. A `cd X && git commit` that follows a
  heredoc then resolves to X.
- `.claude/hooks/test-pre-commit-gates.sh`: new cases.
  - The command above, a heredoc with an apostrophe and then `cd <wt> && git
    commit`: the hook either gates `<wt>` or refuses. It never gates the
    main checkout.
  - An unparseable command that contains `git commit`: refused, exit 2, with
    the message.
  - The existing cases stay green: plain commit, `git -C`, `cd && git commit`,
    another repository skipped.

## What was done

- `.claude/hooks/pre-commit-gates.sh`:
  - **Unknown checkout → refused.** When the directory is empty (no cwd, a
    `cd` the hook cannot follow, a command it cannot parse, a commit nested
    in `bash -c` or `$(...)`) or is not inside a git checkout, the hook
    exits 2 with "commit refused: the hook cannot tell which checkout it
    runs in (<why>)" and "Run git commit as its own command (from the
    checkout, or after a plain cd <dir> &&), or use git -C <dir> commit."
    The fallback to `$REPO`, and its `note:` line, are gone.
  - **Heredoc bodies are removed before parsing** (`strip_heredocs`): each
    `<<WORD`, `<<'WORD'`, `<<"WORD"` or `<<-WORD` line is kept, and the
    lines up to the closing word are dropped. This replaces the retry on
    the text before the first `<<`. A body is data, so an apostrophe in it
    no longer breaks the parse, and a `cd X && git commit` after it
    resolves to X. One rule instead of a retry.
  - A heredoc body that mentions `git commit` in a command the parser does
    read is not a commit. In a command it cannot read, the regex fallback
    still sees it and the commit is refused (fail closed).
- `.claude/hooks/test-pre-commit-gates.sh`: the stand-in gate records the
  directory it ran in (`pwd > $gated`), with `expect_no_gate` and
  `expect_gated_in`.
  - Cases 6 and 14 now expect a refusal and no gate run, with the main
    checkout clean (before, a clean main let the commit through).
  - New 16: a heredoc with an apostrophe, then `cd <wt> && git commit`,
    from the main checkout: the broken worktree blocks, and the clean
    worktree is the one gated.
  - New 17: an unparseable command with `git commit`: refused.
  - New 18: `cd <not a checkout> && git commit`: refused, naming the
    directory.
- Red first: on the old hook, 13 checks failed, each because the gates ran
  in the main checkout (`exit 0`, "the gates ran in …/main").
- After the fix: 38 passed, 0 failed.

## Out of scope

- The gates themselves (`scripts/gates.sh`, T0122).
- Commits made outside Claude, such as the user's terminal. The hook is a
  Claude Code PreToolUse hook, not a git hook.

## How to test

### Regression test

```bash
bash .claude/hooks/test-pre-commit-gates.sh
```

- Before the fix: the new heredoc case FAILS. The stand-in gate command
  (`FERRISPAD_GATES_CMD`) records that it ran in the main checkout, not in
  the worktree.
- After the fix: every case passes.

### Manual repro

1. In a scratch worktree, run the heredoc-then-commit command above as one
   Bash call.
2. Before: the commit succeeds, and the hook log in `/tmp/ferrispad-precommit-gates-<main>-*.log`
   shows the main checkout. After: the commit either succeeds with the
   worktree's log updated, or is refused with the "run git commit as its own
   command" message.

## Acceptance criteria

- [ ] The hook never gates a checkout other than the commit's own.
- [ ] An undeterminable checkout gets exit 2 and a clear message.
- [ ] The new hook test cases fail on master and pass with the fix.
- [ ] `scripts/gates.sh` passes.

## Affected files

- `.claude/hooks/pre-commit-gates.sh`: the fallback, and the heredoc retry.
- `.claude/hooks/test-pre-commit-gates.sh`: new cases.

## Notes

- Found by ferrispad-3b on 2026-11-28, during a local integration run. It
  noticed because the worktree's gate log did not change, then ran
  `scripts/gates.sh` by hand (green).
- Workaround until this lands: make each `git commit` its own Bash command.
- Tracking issue: #254.
