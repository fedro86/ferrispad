#!/usr/bin/env bash
# Enable the git hooks in .githooks/ (T0199) for this clone and all its
# worktrees.
#
#   scripts/install-git-hooks.sh               # install
#   scripts/install-git-hooks.sh --check       # exit 0 only if installed and working
#   scripts/install-git-hooks.sh --uninstall   # remove them: no git hook runs any more
#   scripts/install-git-hooks.sh --help
#
# How: a two-line stub for pre-commit and for pre-merge-commit in the shared
# git dir's hooks/ (<main checkout>/.git/hooks/), which git runs for the main
# checkout and every worktree. Each stub execs the main checkout's
# .githooks/<hook>, found from the stub's own place (<git dir>/..), never from
# a stored path. So:
#   - moving the main checkout moves its .git and the stubs with it: commits
#     stay gated (worktrees need `git worktree repair`, as for any move);
#   - the main checkout on a commit without .githooks/ (an old branch, a
#     bisect): the stub finds no hook and REFUSES the commit, in the main
#     checkout and in every worktree. Check out a branch that has .githooks/,
#     or run --uninstall to turn the gate off;
#   - core.hooksPath is not used: an absolute core.hooksPath that stops
#     existing makes git skip every hook silently. An earlier install's
#     core.hooksPath (<main>/.githooks) is removed; any other value is
#     refused, since it would override the stubs.
# Run it once after cloning, from any checkout of the repository.
# Written for bash 3.2 (macOS's /bin/bash) as well as bash 5.
set -euo pipefail

usage() {
  echo "usage: install-git-hooks.sh [--check | --uninstall | --help]"
}
mode=install
case "${1:-}" in
  "") ;;
  --check) mode=check ;;
  --uninstall) mode=uninstall ;;
  -h | --help) usage; exit 0 ;;
  *) usage >&2; exit 2 ;;
esac
[[ $# -le 1 ]] || { usage >&2; exit 2; }

common=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || {
  echo "install-git-hooks.sh: not inside a git checkout" >&2; exit 1; }
common=$(cd -- "$common" && pwd -P)
main=$(cd -- "$common/.." && pwd -P)
hooks=(pre-commit pre-merge-commit)
marker="# ferrispad-git-hook-stub (T0199)"
old_path="$main/.githooks"
have_path=$(git config --get core.hooksPath || true)

is_ours() { [[ -f $1 ]] && grep -qxF -- "$marker" "$1"; }

if [[ $mode == check ]]; then
  problems=()
  if [[ $have_path == "$old_path" ]]; then problems+=("core.hooksPath=$have_path (an earlier install) overrides $common/hooks: run scripts/install-git-hooks.sh again")
  elif [[ -n $have_path ]]; then problems+=("core.hooksPath=$have_path overrides $common/hooks: unset it (git config --unset core.hooksPath), then run scripts/install-git-hooks.sh")
  fi
  for h in "${hooks[@]}"; do
    if ! is_ours "$common/hooks/$h" || [[ ! -x $common/hooks/$h ]]; then problems+=("$common/hooks/$h is not installed: run scripts/install-git-hooks.sh")
    elif [[ ! -x $main/.githooks/$h ]]; then problems+=("$main/.githooks/$h is missing: the main checkout is on a commit without .githooks/, so every commit is refused: check out a branch that has it in $main")
    fi
  done
  if [[ ${#problems[@]} -eq 0 ]]; then
    echo "git hooks installed: $common/hooks -> $main/.githooks"
    exit 0
  fi
  echo "git hooks NOT working:" >&2
  for p in "${problems[@]}"; do echo "  - $p" >&2; done
  exit 1
fi

if [[ $mode == uninstall ]]; then
  for h in "${hooks[@]}"; do
    if is_ours "$common/hooks/$h"; then rm -f "$common/hooks/$h"; echo "removed $common/hooks/$h"; fi
  done
  if [[ $have_path == "$old_path" ]]; then git config --unset core.hooksPath; echo "removed core.hooksPath"; fi
  exit 0
fi

# Install: check everything first, then write.
if [[ $common != "$main/.git" ]]; then
  echo "install-git-hooks.sh: the git dir $common is not <main checkout>/.git: not supported" >&2; exit 1
fi
for h in "${hooks[@]}"; do
  [[ -x $main/.githooks/$h ]] || {
    echo "install-git-hooks.sh: $main/.githooks/$h is missing: update the main checkout first" >&2; exit 1; }
  if [[ -e $common/hooks/$h ]] && ! is_ours "$common/hooks/$h"; then
    echo "install-git-hooks.sh: $common/hooks/$h exists and is not FerrisPad's: refused (move it away first)" >&2; exit 1
  fi
done
if [[ -n $have_path && $have_path != "$old_path" ]]; then
  echo "install-git-hooks.sh: core.hooksPath=$have_path would override the hooks: refused (unset it first)" >&2; exit 1
fi

mkdir -p "$common/hooks"
for h in "${hooks[@]}"; do
  cat >"$common/hooks/$h.tmp" <<EOF
#!/usr/bin/env bash
$marker
# Runs <main checkout>/.githooks/$h, found from this file's place.
# Installed by scripts/install-git-hooks.sh; --uninstall removes it.
main=\$(cd -- "\$(dirname -- "\$0")/../.." && pwd -P)
hook="\$main/.githooks/$h"
if [ ! -x "\$hook" ]; then
  echo "$h: \$hook is missing: commit refused. The main checkout must be on a branch with .githooks/ (T0199); scripts/install-git-hooks.sh --uninstall turns the gate off." >&2
  exit 1
fi
exec "\$hook" "\$@"
EOF
  chmod +x "$common/hooks/$h.tmp"
  mv -f "$common/hooks/$h.tmp" "$common/hooks/$h"
done
if [[ $have_path == "$old_path" ]]; then git config --unset core.hooksPath; fi
echo "git hooks installed: $common/hooks -> $main/.githooks"
