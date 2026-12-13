#!/usr/bin/env bash
# PreToolUse(Bash) hook — run the full quality gates before a `git commit`,
# and block the commit (exit 2) if any gate fails. Non-commit commands exit 0.
#
# The gates run in the checkout the commit is made in, which is not always the
# main checkout: parallel agents commit from git worktrees. The directory comes
# from the payload's `cwd` (Claude's working directory, which follows it into a
# worktree) adjusted by any `cd <dir>` / `git -C <dir>` in the command. If it
# can't be determined, the commit is refused (fail closed, T0125): gating
# another checkout in its place would let an untested commit through.
#
# The gates themselves are scripts/gates.sh (T0122): fmt, clippy, then the
# tests on a private Xvfb, never on the user's display. cargo is not on PATH
# in the VSCode Flatpak terminal; nix is on the host, reached through
# flatpak-spawn. On macOS, gates.sh runs them in a Linux container (T0194).
# The hook itself runs under bash 3.2 (macOS's /bin/bash): no bash-4 syntax.
# Wired in .claude/settings.json.
# Tests: .claude/hooks/test-pre-commit-gates.sh.
set -uo pipefail

# Claude Code sets CLAUDE_PROJECT_DIR for hooks (always the main checkout);
# fall back to this script's location (.claude/hooks/ → repo root).
REPO="${CLAUDE_PROJECT_DIR:-$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)}"

# Reads the hook JSON on stdin and prints three lines:
#   1. "commit" if the command runs `git commit`, else "skip"
#   2. the directory that commit runs in, or "" if unknown
#   3. why the directory is unknown (empty when line 2 is set)
# Heredoc bodies are data, so they are removed first; shlex then splits the
# command into simple commands at shell operators, and each is walked in order
# so `cd` moves the current directory for what follows. A commit hidden in
# another command (bash -c, eval, $(...), env, a heredoc fed to a shell) is
# "nested": its directory is unknown. Text that only mentions `git commit`
# (a quoted argument, a grep pattern, a heredoc into a file) is not a commit.
read -r -d '' PARSE <<'PY'
import json, os, re, shlex, sys

try:
    data = json.load(sys.stdin)
except Exception:
    data = {}
if not isinstance(data, dict):
    data = {}
tool_input = data.get("tool_input")
cmd = tool_input.get("command", "") if isinstance(tool_input, dict) else ""
cmd = cmd if isinstance(cmd, str) else ""
cwd = data.get("cwd")
cwd = cwd if isinstance(cwd, str) and os.path.isabs(cwd) else None


def resolve(base, path):
    path = os.path.expanduser(path)
    if os.path.isabs(path):
        return os.path.normpath(path)
    return os.path.normpath(os.path.join(base, path)) if base else None


def tokens(text):
    lex = shlex.shlex(text, posix=True, punctuation_chars="();<>|&\n")
    lex.whitespace = " \t\r"  # newline separates commands, so keep it a token
    lex.whitespace_split = True
    lex.commenters = ""
    return list(lex)


HEREDOC = re.compile(r"<<(-?)[ \t]*(?:'([^'\n]*)'|\"([^\"\n]*)\"|(\\?)([A-Za-z_]\w*))")
COMMIT = re.compile(r"(^|[^\w])git(\s+-[Cc]\s+\S+)*\s+commit(\s|$)")
# Commands that run their arguments as code (`bash -c`, `python3 -c`), or
# another command (`env`, `sudo`, `flatpak-spawn --host`). Interpreters also
# run a script read from a heredoc.
INTERPRETERS = ("bash", "sh", "zsh", "dash", "ksh", "python", "python3", "perl", "ruby", "node")
RUNNERS = INTERPRETERS + (
    "eval", "env", "sudo", "doas", "command", "builtin", "exec", "nice", "nohup", "time",
    "timeout", "xargs", "stdbuf", "ionice", "flock", "watch", "uv", "nix", "flatpak-spawn",
)
FEEDS_SHELL = re.compile(r"(^|[\s;&|(])(%s)(\s|$)" % "|".join(INTERPRETERS))


def strip_heredocs(text):
    """(`text` without its heredoc bodies, [(opening line, body, expanded)],
    whether a heredoc is left open at the end).

    A body is data: an apostrophe in it would unbalance shlex, and a `cd` or
    a `git commit` after it must still be seen. Each `<<WORD` line is kept
    and the lines up to the closing WORD go. The `<<` counts only outside
    quotes (`echo "a <<EOF"` is not a heredoc), but inside `$(...)`, even
    within double quotes, as bash reads it. A body is `expanded` when its
    word is not quoted: bash then runs the `$(...)` and backticks in it."""
    out, bodies, pending, stack = [], [], [], []
    for line in text.split("\n"):
        if pending:
            dash, word, opener, expanded, body = pending[0]
            if (line.lstrip("\t") if dash else line) == word:
                bodies.append((opener, "\n".join(body), expanded))
                pending.pop(0)
            else:
                body.append(line)
            continue
        out.append(line)
        i = 0
        while i < len(line):
            top = stack[-1] if stack else None
            c, two = line[i], line[i:i + 2]
            if top == "'":
                if c == "'":
                    stack.pop()
            elif top == '"':
                if c == "\\":
                    i += 1
                elif c == '"':
                    stack.pop()
                elif two == "$(":
                    stack.append("(")
                    i += 1
            elif c == "\\":
                i += 1
            elif c in "'\"":
                stack.append(c)
            elif two == "$(":
                stack.append("(")
                i += 1
            elif c == "(":
                stack.append("(")
            elif c == ")" and top == "(":
                stack.pop()
            elif two == "<<" and line[i:i + 3] != "<<<":
                m = HEREDOC.match(line, i)
                if m:
                    word = next(w for w in m.group(2, 3, 5) if w is not None)
                    expanded = m.group(5) is not None and not m.group(4)
                    pending.append((m.group(1) == "-", word, line, expanded, []))
                    i = m.end()
                    continue
                i += 1
            i += 1
    return "\n".join(out), bodies, bool(pending)


def code_spans(text):
    """The text of each `$(...)` and backtick span in `text` that bash runs:
    not inside single quotes, but also inside double quotes."""
    spans, stack, i = [], [], 0
    while i < len(text):
        top = stack[-1][0] if stack else None
        c, two = text[i], text[i:i + 2]
        if top == "'":
            if c == "'":
                stack.pop()
        elif c == "\\":
            i += 1
        elif c == "`":
            if top == "`":
                spans.append(text[stack.pop()[1]:i])
            else:
                stack.append(("`", i + 1))
        elif two == "$(":
            stack.append(("$(", i + 2))
            i += 1
        elif top == '"':
            if c == '"':
                stack.pop()
        elif c in "'\"":
            stack.append((c, i))
        elif c == "(":
            stack.append(("(", i))
        elif c == ")" and top in ("(", "$("):
            kind, start = stack.pop()
            if kind == "$(":
                spans.append(text[start:i])
        i += 1
    spans += [text[start:] for kind, start in stack if kind in ("`", "$(")]
    return spans


def find_commit(toks):
    """(kind, dir) for the command stream: kind is "commit" for a `git ...
    commit` the walk can place (dir is where it runs), "nested" for one
    hidden in another command (dir unknown), or None."""
    cur, seg, first, nested = cwd, [], [], False
    for tok in toks + [";"]:
        if tok and set(tok) <= set("();<>|&\n"):
            kind, cur, git_dir = walk(seg, cur)
            if kind == "commit" and not first:
                first.append(git_dir)
            nested = nested or kind == "nested"
            seg = []
        else:
            seg.append(tok)
    if nested:
        return "nested", None
    return ("commit", first[0]) if first else (None, None)


def walk(seg, cur):
    """Apply one simple command: returns (kind, new_cur, commit_dir)."""
    while seg and (seg[0] in ("{", "}", "!") or re.match(r"^[A-Za-z_]\w*=", seg[0])):
        seg = seg[1:]
    if not seg:
        return None, cur, None
    if os.path.basename(seg[0]) in RUNNERS and COMMIT.search(" ".join(seg[1:])):
        return "nested", cur, None  # bash -c '...', env git commit, ...
    if seg[0] in ("cd", "pushd"):
        args = [a for a in seg[1:] if a != "--"]
        if args and args[0] != "-":
            return None, resolve(cur, args[0]), None
        return None, None, None  # `cd`, `cd -`: target unknown
    if seg[0] != "git":
        return None, cur, None
    d, i = cur, 1
    while i < len(seg) and seg[i].startswith("-"):
        opt = seg[i]
        if opt == "-C" and i + 1 < len(seg):
            d = resolve(d, seg[i + 1])
            i += 2
        elif opt in ("-c", "--git-dir", "--work-tree", "--namespace", "--exec-path") and i + 1 < len(seg):
            if opt in ("--git-dir", "--work-tree"):
                d = None  # repo chosen another way: don't guess
            i += 2
        else:
            if opt.startswith(("--git-dir=", "--work-tree=")):
                d = None
            i += 1
    if i < len(seg) and seg[i] == "commit":
        return "commit", cur, d
    return None, cur, None


found, git_dir, why = False, None, ""
text, bodies, unclosed = strip_heredocs(cmd)
try:
    if unclosed:
        # A heredoc with no closing line, or a `<<` misread as one: the
        # lines after it are unknown. Refuse whatever looks like a commit.
        kind, git_dir = ("nested" if COMMIT.search(cmd) else None), None
        why = "could not parse the command: a heredoc is not closed"
    else:
        kind, git_dir = find_commit(tokens(text))
except ValueError:
    # Unbalanced quotes: nothing can be placed. Anything that still looks
    # like a commit, heredoc bodies aside, is refused.
    kind, git_dir = ("nested" if COMMIT.search(text) else None), None
    why = "could not parse the command"
# Code bash runs from inside another command: `$(...)` or backticks (not in
# single quotes, and also in the body of a heredoc whose word is not quoted),
# and a heredoc fed to a shell. A quoted argument that only mentions
# `git commit` (`--body "..."`, a grep pattern) is data.
expanded = [b for _, b, e in bodies if e]
if any(COMMIT.search(span) for t in [text] + expanded for span in code_spans(t)):
    kind, git_dir = "nested", None
elif any(FEEDS_SHELL.search(o) and COMMIT.search(b) for o, b, _ in bodies):
    kind, git_dir = "nested", None
found = kind is not None
if kind == "nested":
    why = why or "git commit is nested in another command"

if found and not git_dir and not why:
    why = "no cwd in the hook payload" if cwd is None else "the command changes directory in a way the hook can't follow"
print("commit" if found else "skip")
print(git_dir or "")
print(why if found and not git_dir else "")
PY

# Plain `read`, not mapfile: macOS's /bin/bash is 3.2, which has no mapfile
# (T0194). A parse that fails or prints nothing leaves verdict empty.
verdict="" dir="" why=""
parsed="$(python3 -c "$PARSE" 2>/dev/null)" || parsed=""
{ IFS= read -r verdict; IFS= read -r dir; IFS= read -r why; } <<<"$parsed" || true

# If the hook can't even parse its input, gate rather than let a commit
# through. Only the two verdicts the parse prints count: anything else (an
# empty output, or a line some python3 wrapper or sitecustomize printed
# first) is a parse that failed, and the commit is refused (T0194 review).
case "$verdict" in
  commit | skip) ;;
  *)
    verdict=commit dir=""
    why="could not read the hook payload"
    ;;
esac

# Only gate real `git commit` invocations; let everything else through.
[[ "$verdict" == commit ]] || exit 0

if ! { [[ -n "$dir" ]] && TARGET="$(git -C "$dir" rev-parse --show-toplevel 2>/dev/null)" && [[ -n "$TARGET" ]]; }; then
  [[ -n "$dir" ]] && why="$dir is not inside a git checkout"
  {
    echo "pre-commit gates: commit refused: the hook cannot tell which checkout it runs in (${why:-unknown})."
    echo "Run git commit as its own command (from the checkout, or after a plain cd <dir> &&), or use git -C <dir> commit."
  } >&2
  exit 2
fi

# A commit in some other repository is not FerrisPad's to gate. Compare the
# shared .git dirs: every worktree of this repo has the same one.
common_dir() { (cd "$(git -C "$1" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" 2>/dev/null && pwd -P); }
target_common="$(common_dir "$TARGET")"
repo_common="$(common_dir "$REPO")"
if [[ -n "$target_common" && -n "$repo_common" && "$target_common" != "$repo_common" ]]; then
  exit 0
fi

# One log per checkout, so parallel worktrees don't overwrite each other's.
LOG="/tmp/ferrispad-precommit-gates-$(basename -- "$TARGET")-$(printf '%s' "$TARGET" | cksum | cut -d' ' -f1).log"
q_target="$(printf '%q' "$TARGET")"

# The gate script ships with this hook (the main checkout's copy), so a
# worktree on an older branch is gated the same way.
GATES="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)/scripts/gates.sh"
q_gates="$(printf '%q' "$GATES")"

# Two ways to run the gates:
#  - VSCode Flatpak terminal: nix lives on the host, reached via flatpak-spawn.
#    FERRISPAD_GATES_CMD (tests only) keeps the run local: its stand-ins live
#    in the sandbox.
#  - Host session (Claude Code CLI): nix is already on PATH, run directly.
if [[ -z "${FERRISPAD_GATES_CMD:-}" ]] && command -v flatpak-spawn >/dev/null 2>&1; then
  run_gate() { flatpak-spawn --host bash -lc "bash $q_gates $q_target"; }
else
  # The bash that runs this hook runs the gates too: under /bin/bash 3.2,
  # gates.sh is tested on 3.2 (T0194 review).
  run_gate() { "${BASH:-bash}" "$GATES" "$TARGET"; }
fi

{
  echo "── pre-commit quality gates in $TARGET ──"
  echo
} >"$LOG"

# The working tree's key before the run (scripts/gates-stamp.sh): stamped
# after a green run, so git's own pre-commit hook (.githooks/, T0199) does
# not run the gates again for this commit. No key, no stamp: git's hook
# then runs them, which only costs time.
STAMP="$(dirname -- "$GATES")/gates-stamp.sh"
key=""
if [[ -f "$STAMP" ]]; then key="$("${BASH:-bash}" "$STAMP" key "$TARGET" 2>/dev/null || true)"; fi
# No stamp survives a run that has not passed: removed here, before it
# starts, and so still absent after a red one. Removed directly, so even a
# checkout without gates-stamp.sh drops a stale one.
stamp_file=""
if stamp_gitdir="$(git -C "$TARGET" rev-parse --absolute-git-dir 2>/dev/null)"; then
  stamp_file="$stamp_gitdir/ferrispad-gates-ok"
  rm -f "$stamp_file"
fi

if run_gate >>"$LOG" 2>&1; then
  if [[ -n "$key" ]]; then "${BASH:-bash}" "$STAMP" write "$TARGET" "$key" >/dev/null 2>&1 || true; fi
  exit 0
fi

{
  echo "── pre-commit quality gates FAILED in $TARGET — commit blocked ──"
  echo "(full log: $LOG)"
  echo
  tail -n 40 "$LOG"
} >&2
if [[ -n "$stamp_file" ]]; then rm -f "$stamp_file"; fi
exit 2
