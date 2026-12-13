#!/usr/bin/env bash
# Remember that the gates passed on a working tree, so one commit is not
# gated twice (T0199): Claude Code's PreToolUse hook runs the gates before
# `git commit` starts, then git's own pre-commit hook (.githooks/) runs for
# the same commit. Every other committer gets only git's hook.
#
#   scripts/gates-stamp.sh key   <checkout>         # print the working tree's key
#   scripts/gates-stamp.sh fresh <checkout>         # exit 0 if the stamp is the current key
#   scripts/gates-stamp.sh write <checkout> <key>   # stamp <key> if it is still the current key
#   scripts/gates-stamp.sh clear <checkout>         # remove the stamp (before a gate run, after a red one)
#
# The key is the tree object id of the working tree as `git add -A` would
# stage it (tracked files with their edits, plus untracked files that are not
# ignored), computed in a throwaway index: the files the gates read, whatever
# is staged. It does not depend on the index, so a `git add -A && git commit`
# hashes the same before and after the add. The stamp is
# <git dir>/ferrispad-gates-ok, per worktree, outside the working tree.
#
# Fail closed: any error gives no key, and `fresh` then says "not fresh".
# Written for bash 3.2 (macOS's /bin/bash) as well as bash 5.
set -uo pipefail

# Inside a git hook, git exports GIT_DIR and GIT_INDEX_FILE (relative to the
# hook's directory); they must not leak into `git -C <checkout>`.
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_PREFIX

# The throwaway index goes on any exit, an interruption included.
idx=""
cleanup() { if [[ -n $idx ]]; then rm -f "$idx"; fi; }
trap cleanup EXIT
trap 'cleanup; exit 130' INT
trap 'cleanup; exit 143' TERM
trap 'cleanup; exit 129' HUP

key() {
  local top=$1 gitdir out
  gitdir=$(git -C "$top" rev-parse --absolute-git-dir 2>/dev/null) || return 1
  idx=$(mktemp "${TMPDIR:-/tmp}/ferrispad-gates-idx.XXXXXX") || return 1
  # Start from the real index: its stat data lets git skip unchanged files.
  if [[ -f $gitdir/index ]]; then cp "$gitdir/index" "$idx" || { rm -f "$idx"; return 1; }; else rm -f "$idx"; fi
  out=$(GIT_INDEX_FILE=$idx git -C "$top" add -A >/dev/null 2>&1 &&
    GIT_INDEX_FILE=$idx git -C "$top" write-tree 2>/dev/null)
  local rc=$?
  rm -f "$idx"
  idx=""
  [[ $rc -eq 0 && -n $out ]] || return 1
  printf '%s\n' "$out"
}

stamp_file() {
  local gitdir
  gitdir=$(git -C "$1" rev-parse --absolute-git-dir 2>/dev/null) || return 1
  printf '%s/ferrispad-gates-ok\n' "$gitdir"
}

cmd=${1:-}
top=${2:-}
[[ -n $top ]] || { echo "usage: gates-stamp.sh key|fresh|write|clear <checkout> [<key>]" >&2; exit 2; }
case "$cmd" in
  key) key "$top" ;;
  fresh)
    f=$(stamp_file "$top") || exit 1
    [[ -f $f ]] || exit 1
    k=$(key "$top") || exit 1
    # An unreadable stamp reads as empty: not fresh.
    [[ "$(cat "$f" 2>/dev/null)" == "$k" ]]
    ;;
  write)
    want=${3:-}
    [[ -n $want ]] || exit 2
    f=$(stamp_file "$top") || exit 1
    k=$(key "$top") || exit 1
    # A file edited while the gates ran: what they tested is not the tree.
    [[ $k == "$want" ]] || { rm -f "$f"; exit 1; }
    printf '%s\n' "$k" >"$f"
    ;;
  clear)
    f=$(stamp_file "$top") || exit 1
    rm -f "$f"
    ;;
  *) echo "usage: gates-stamp.sh key|fresh|write|clear <checkout> [<key>]" >&2; exit 2 ;;
esac
