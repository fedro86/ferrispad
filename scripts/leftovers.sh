#!/usr/bin/env bash
# List what a merged ticket may have left behind (T0197), and remove nothing:
#
#   scripts/leftovers.sh
#
# The cleanup after a merge (.claude/rules/work-sequence.md, step 3 point 4)
# removes the ticket's worktree, its local branch, its Docker target volume
# and its worker. This script shows what is still there, in four sections:
#   - worktrees and local branches of ticket/* whose pull request GitHub
#     reports MERGED or CLOSED (one `gh pr list` call; skipped without gh);
#   - ferrispad-gates-target-* volumes of no worktree of this repository
#     (the name ends in the cksum of the checkout's path, as in
#     scripts/linux-container.sh);
#   - running ferrispad-gates-* containers;
#   - QEMU and swtpm processes (a winvm run left up).
# sec/* branches and their worktrees are private security work
# (.claude/rules/security-fixes.md): never listed, never touched.
# Read-only: every line it prints is a candidate for a person or the
# orchestrator to remove by hand. Exit status 0 either way.
#
# Written for bash 3.2 (macOS's /bin/bash) as well as bash 5.
set -uo pipefail

cd "$(git rev-parse --show-toplevel 2>/dev/null || pwd)" || exit 1

echo "== ticket worktrees and branches whose PR is merged or closed"
if done_heads=$(gh pr list --state all --limit 300 --json headRefName,state \
  --jq '.[] | select(.state != "OPEN") | .headRefName' 2>/dev/null); then
  open_heads=$(gh pr list --state open --limit 300 --json headRefName --jq '.[].headRefName' 2>/dev/null || true)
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
exit 0
