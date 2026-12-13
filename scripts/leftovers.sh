#!/usr/bin/env bash
# List what a merged ticket may have left behind (T0197), and remove nothing:
#
#   scripts/leftovers.sh
#
# The cleanup after a merge (.claude/rules/work-sequence.md, step 4)
# releases the ticket's worker, then removes its worktree, its local branch
# and its Docker target volume. This script shows what is still there, in
# four sections, then whether git's pre-commit gate works (T0199) and the
# harness links are whole (T0201):
#   - worktrees and local branches of ticket/* whose pull request GitHub
#     reports MERGED or CLOSED and that has no open PR (one `gh pr list`
#     call for every PR, open or not; skipped without gh);
#   - ferrispad-gates-target-* volumes of no worktree of this repository
#     (the name ends in the cksum of the checkout's path, as in
#     scripts/linux-container.sh);
#   - running ferrispad-gates-* containers;
#   - QEMU and swtpm processes (a winvm run left up);
#   - scripts/install-git-hooks.sh --check: not installed, or the main
#     checkout on a commit without .githooks/ (every commit refused).
#   - scripts/check-harness-links.sh (T0201): a skill or rule of .agents/
#     not linked for Claude Code or Cursor, or a copy where a link should be.
# sec/* branches and their worktrees are private security work
# (.claude/rules/security-fixes.md): never listed, never touched.
# Read-only: every line it prints is a candidate for a person or the
# orchestrator to remove by hand. Exit status 0 either way.
#
# Written for bash 3.2 (macOS's /bin/bash) as well as bash 5.
set -uo pipefail

cd "$(git rev-parse --show-toplevel 2>/dev/null || pwd)" || exit 1

echo "== ticket worktrees and branches whose PR is merged or closed"
# One call for all PRs: "<state> <head>" per line. The limit is far above
# the repository's PR count (222 on 2026-12-13); gh stops at the last PR.
if prs=$(gh pr list --state all --limit 5000 --json headRefName,state \
  --jq '.[] | "\(.state) \(.headRefName)"' 2>/dev/null); then
  open_heads=$(printf '%s\n' "$prs" | awk '$1 == "OPEN" { print $2 }')
  done_heads=$(printf '%s\n' "$prs" | awk '$1 != "OPEN" { print $2 }')
  found=0
  for b in $(git for-each-ref --format='%(refname:short)' 'refs/heads/ticket/*'); do
    # A branch name can have an older closed PR and a newer open one.
    printf '%s\n' "$open_heads" | grep -qxF -- "$b" && continue
    printf '%s\n' "$done_heads" | grep -qxF -- "$b" || continue
    wt=$(git worktree list --porcelain | awk -v ref="refs/heads/$b" '
      /^worktree /{p=substr($0,10)} $0=="branch " ref {print p}')
    echo "branch $b${wt:+   worktree $wt}"
    found=1
  done
  [[ $found == 1 ]] || echo "none"
else
  echo "skipped: gh is not available or not logged in"
fi

echo "== target volumes of no worktree of this repository"
if command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then
  keys=""
  while IFS= read -r line; do
    case "$line" in
      "worktree "*)
        p=${line#worktree }
        [[ -d $p ]] && p=$(cd -- "$p" && pwd -P)
        keys="$keys $(printf '%s' "$p" | cksum | cut -d' ' -f1)"
        ;;
    esac
  done < <(git worktree list --porcelain)
  found=0
  for v in $(docker volume ls -q --filter name=ferrispad-gates-target-); do
    k=${v##*-}
    case " $keys " in *" $k "*) continue ;; esac
    echo "$v"
    found=1
  done
  [[ $found == 1 ]] || echo "none"
  echo "== running ferrispad-gates containers"
  docker ps --filter name=ferrispad-gates- --format '{{.Names}}  {{.Status}}' | grep . || echo "none"
else
  echo "skipped: Docker is not running"
fi

echo "== QEMU / swtpm processes"
pgrep -fl 'qemu-system|swtpm' | cut -c1-150 | grep . || echo "none"

echo "== git hooks"
if [[ -f scripts/install-git-hooks.sh ]]; then
  "${BASH:-bash}" scripts/install-git-hooks.sh --check 2>&1
else
  echo "skipped: no scripts/install-git-hooks.sh in this checkout"
fi
echo "== harness links"
if [[ -f scripts/check-harness-links.sh ]]; then
  "${BASH:-bash}" scripts/check-harness-links.sh 2>&1
else
  echo "skipped: no scripts/check-harness-links.sh in this checkout"
fi
exit 0
