---
id: T0125
title: The pre-commit hook refuses a commit whose checkout it cannot determine
status: done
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

### Review round 1 (ferrispad-90, on 956eec0: changes requested)

1. **Blocking: text that only mentions `git commit` was refused.** The
   regex fallback ran on the raw command after every parse, so a
   `gh --body "…git commit…"`, a heredoc into a ticket, a `grep "git
   commit"` or an `echo` got exit 2. Fixed: the regex no longer runs on
   the raw text. A commit counts as nested (refused) only where bash runs
   code:
   - inside a `$(...)` or backticks outside single quotes
     (`code_spans`, quote-aware);
   - in the arguments of a command that runs code or another command:
     the interpreters (`bash`, `sh`, `zsh`, `dash`, `ksh`, `python3`,
     `perl`, `ruby`, `node`), and `eval`, `env`, `sudo`, `xargs`, `uv`,
     `nix`, `flatpak-spawn` and similar;
   - in a heredoc fed to an interpreter;
   - in a command shlex cannot parse (unbalanced quotes), on its text
     with the heredoc bodies removed.
2. **Nit: `<<` inside quotes.** `strip_heredocs` now tracks quotes, so
   `echo "use <<EOF here"` is not a heredoc. A `<<` inside `$(...)`, even
   within double quotes, still is (the usual
   `-m "$(cat <<'EOF' … EOF)"`).
3. **Nit: wording.** The notes, and the page, say how the defect was found
   in general terms (9acbbb6, asked by the orchestrator).

New cases:
- 19–23 and 28 pass, exit 0 with no gate run: a `gh --body`, a heredoc
  into a file, a `grep`, an `echo`, a `gh --body-file` heredoc and
  single-quoted backticks, each mentioning `git commit`.
- 24–26 and 29–32 are refused with no gate run: `"$(git commit)"`,
  `env git commit`, a heredoc fed to `bash`, backticks in double quotes,
  `python3 -c`, `flatpak-spawn --host bash -lc` and a heredoc fed to
  `python3`.
- 27: a quoted `<<EOF` followed by `cd <clean wt>` and a commit: the
  clean worktree is gated.

Red on 956eec0 (`red-T0125-review.txt`): 57 passed, 7 failed (19–23 refused,
27 gated in the wrong worktree). After the fix: 73 passed, 0 failed.

### Review round 2 (ferrispad-90, on 8904e17: changes requested)

Two ways a real commit ran with no gate at all, both fixed so they fail
closed (scope set by the orchestrator, ferrispad-03):
1. **The body of an unquoted heredoc is code.** With `<<EOF` (not
   `<<'EOF'`, `<<"EOF"` or `<<\EOF`) bash runs the `$(...)` and backticks
   in it. `strip_heredocs` now records whether each body is expanded, and
   `code_spans` runs over those bodies too. Cases 33 and 34 are refused;
   35, the quoted variant, still passes.
2. **An unclosed heredoc swallowed the rest of the command.**
   `echo $((x<<y))` read `<<y` as a heredoc that never closes, which
   dropped a later `cd` and `git commit`. Now a heredoc still open at the
   end makes the command unparseable: if its raw text contains
   `git commit`, it is refused ("a heredoc is not closed"). Case 36.
3. **Nit:** a commit fed to a shell through a heredoc is now refused even
   after a plain commit, as the "any nested one refuses" rule says
   (case 37).

Red on 8904e17 (`red-T0125-review2.txt`): 78 passed, 9 failed (33, 34,
36 and 37). After the fix: 87 passed, 0 failed. (Round 1's red file,
57 passed, was run before cases 28–32 existed. ferrispad-90's 66 counts
them.)

**Known limits.** The hook is a quality gate for cooperating sessions,
not a security boundary. The orchestrator closed parser hardening in this
ticket here.
- **Quote-awareness is partial.** shlex drops quotes, so in the arguments
  of a runner command (`env`, `sudo`, `bash`, `python3`, …) a quoted
  mention of `git commit` is refused (`env X=1 grep "git commit"`). In a
  command that cannot be parsed (unbalanced quotes, an unclosed heredoc)
  any mention is refused. Both fail closed.
- In the body of an unquoted heredoc, an apostrophe is literal for bash,
  but `code_spans` reads it as opening a quote. So in
  `cat > f <<EOF` / `it's $(git commit -m x)` / `EOF` the commit is not
  seen and runs with no gate. This fails open, but a session is unlikely
  to write it.
- `<<` inside `$(( … ))` is a shift, but it is read as a heredoc. With no
  closing line, the command is refused if it mentions `git commit`. This
  also fails closed.
- A commit assembled from parts inside a script
  (`subprocess.run(['git', 'commit'])`), and a script file run by name,
  are not seen. Master's hook did not see them either.

### Review round 3 (ferrispad-90, on 017d12d): **APPROVE**

Judged against the orchestrator's bar: no new way for a command a session
would plausibly write to skip the gates. 87 passed; red on 8904e17 as
recorded. One doc-only nit: the apostrophe-in-an-expanded-body limit,
added above.

## User verification

- Approved by the user on 2026-11-28 ("ok 255", relayed by the
  orchestrator, ferrispad-03).
- Reviewer: ferrispad-90, APPROVE on 017d12d. CI green on fafaf9b.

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

- [x] The hook never gates a checkout other than the commit's own.
- [x] An undeterminable checkout gets exit 2 and a clear message.
- [x] The new hook test cases fail on master and pass with the fix.
- [x] `scripts/gates.sh` passes.

## Affected files

- `.claude/hooks/pre-commit-gates.sh`: the fallback, and the heredoc retry.
- `.claude/hooks/test-pre-commit-gates.sh`: new cases.

## Notes

- Found on 2026-11-28 while committing from a worktree: the worktree's
  gate log did not change, and `scripts/gates.sh` run by hand was green.
- Workaround until this lands: make each `git commit` its own Bash command.
- Tracking issue: #254.
