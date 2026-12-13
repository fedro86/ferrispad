#!/usr/bin/env bash
# Enable the git hooks in .githooks/ (T0199) for this clone and all its
# worktrees: git config core.hooksPath <main checkout>/.githooks.
#
#   scripts/install-git-hooks.sh           # install
#   scripts/install-git-hooks.sh --check   # exit 0 only if installed and present
#
# The path is absolute and names the main checkout (the first entry of
# `git worktree list`), so a worktree on an old branch without .githooks/
# still runs the hook. core.hooksPath lives in the shared .git/config: one
# install covers every worktree. Run it once after cloning, from any
# checkout of the repository.
# Written for bash 3.2 (macOS's /bin/bash) as well as bash 5.
set -euo pipefail

main=$(git worktree list --porcelain | sed -n '1s/^worktree //p')
[[ -n $main ]] || { echo "install-git-hooks.sh: not inside a git checkout" >&2; exit 1; }
want="$main/.githooks"
have=$(git config --get core.hooksPath || true)

if [[ ${1:-} == --check ]]; then
  if [[ $have == "$want" && -x $want/pre-commit && -x $want/pre-merge-commit ]]; then
    echo "git hooks installed: $want"
    exit 0
  fi
  echo "git hooks NOT installed (core.hooksPath=${have:-unset}, want $want): run scripts/install-git-hooks.sh" >&2
  exit 1
fi

if [[ ! -x $want/pre-commit ]]; then
  echo "install-git-hooks.sh: $want/pre-commit is missing: update the main checkout first" >&2
  exit 1
fi
git config core.hooksPath "$want"
echo "core.hooksPath = $want"
