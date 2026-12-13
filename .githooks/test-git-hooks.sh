#!/usr/bin/env bash
# Tests for the git hooks in .githooks/ and scripts/gates-stamp.sh,
# scripts/install-git-hooks.sh (T0199). No cargo, no container: gates.sh's
# test seams replace the gates with FERRISPAD_GATES_CMD, which fails when
# the checkout holds a file named BROKEN, and records each run.
#
#   bash .githooks/test-git-hooks.sh      # also under /bin/bash (3.2)
set -uo pipefail

src=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/ferrispad-githooks-test.XXXXXX")
tmp=$(cd "$tmp" && pwd -P)
trap 'rm -rf -- "$tmp"' EXIT

# The Linux path of gates.sh with stand-ins, as in the Claude hook's tests.
export FERRISPAD_GATES_OS=Linux
printf '#!/usr/bin/env bash\nexport DISPLAY=:99\nexec "$@"\n' >"$tmp/fake-xvfb-run"
chmod +x "$tmp/fake-xvfb-run"
export FERRISPAD_GATES_XVFB="$tmp/fake-xvfb-run"
runs="$tmp/runs"
export FERRISPAD_GATES_CMD="pwd >> $(printf %q "$runs") && test ! -e BROKEN"
export GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@t GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@t
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE

pass=0 fail=0
ok() { echo "ok   $1"; pass=$((pass + 1)); }
bad() { echo "FAIL $1"; fail=$((fail + 1)); }
nruns() { if [[ -f $runs ]]; then wc -l <"$runs" | tr -d ' '; else echo 0; fi; }

# A repository with the hooks and the scripts they call, like a fresh clone.
repo="$tmp/repo"
mkdir -p "$repo/scripts"
git -C "$repo" init -q -b master
cp -R "$src/.githooks" "$repo/"
cp "$src/scripts/gates.sh" "$src/scripts/gates-stamp.sh" "$src/scripts/install-git-hooks.sh" "$repo/scripts/"
rm -f "$repo/.githooks/test-git-hooks.sh"
echo a >"$repo/a.txt"

# 1-2. install --check before and after the install.
if (cd "$repo" && "$BASH" scripts/install-git-hooks.sh --check >/dev/null 2>&1); then bad "1. --check passes before the install"; else ok "1. --check fails before the install"; fi
(cd "$repo" && "$BASH" scripts/install-git-hooks.sh >/dev/null)
if (cd "$repo" && "$BASH" scripts/install-git-hooks.sh --check >/dev/null 2>&1) &&
  [[ "$(git -C "$repo" config core.hooksPath)" == "$repo/.githooks" ]]; then
  ok "2. installed: core.hooksPath is the main checkout's .githooks (absolute)"
else bad "2. install"; fi

# 3. A failing gate refuses the commit.
touch "$repo/BROKEN"
git -C "$repo" add -A
if git -C "$repo" commit -q -m broken 2>"$tmp/err"; then bad "3. commit with a failing gate went through"
elif grep -q 'FAILED' "$tmp/err" && ! git -C "$repo" rev-parse -q --verify HEAD >/dev/null; then ok "3. a failing gate refuses the commit"
else bad "3. refused, but not by the gates: $(cat "$tmp/err")"; fi

# 4. Fixed: the commit goes through, the gates ran once, the stamp is the tree.
rm -f "$repo/BROKEN"; git -C "$repo" add -A
before=$(nruns)
if git -C "$repo" commit -q -m ok 2>/dev/null && [[ $(nruns) -eq $((before + 1)) ]]; then ok "4. green gates: the commit goes through"
else bad "4. green commit"; fi
if [[ "$(cat "$(git -C "$repo" rev-parse --absolute-git-dir)/ferrispad-gates-ok" 2>/dev/null)" == "$("$BASH" "$repo/scripts/gates-stamp.sh" key "$repo")" ]]; then
  ok "5. the stamp holds the working tree's key"
else bad "5. stamp"; fi

# 6. The same tree again: the gates are not run twice.
before=$(nruns)
if git -C "$repo" commit -q --allow-empty -m again 2>"$tmp/err" && [[ $(nruns) -eq $before ]] && grep -q 'already green' "$tmp/err"; then
  ok "6. an unchanged tree is not gated twice"
else bad "6. unchanged tree: runs $before -> $(nruns)"; fi

# 7. An edit, even unstaged, makes the stamp stale: the gates run again.
echo b >>"$repo/a.txt"
before=$(nruns)
if git -C "$repo" commit -q --allow-empty -m edited 2>/dev/null && [[ $(nruns) -eq $((before + 1)) ]]; then ok "7. an edited tree is gated again"
else bad "7. edited tree"; fi

# 8. The key does not depend on the index: `git add -A && git commit` keeps it.
echo c >"$repo/new.txt"
k1=$("$BASH" "$repo/scripts/gates-stamp.sh" key "$repo")
git -C "$repo" add -A
k2=$("$BASH" "$repo/scripts/gates-stamp.sh" key "$repo")
if [[ -n $k1 && $k1 == "$k2" ]]; then ok "8. key unchanged by git add -A"; else bad "8. key $k1 vs $k2"; fi

# 9. Claude Code's hook stamps first (write with the key before the run):
#    git's hook then skips the gates.
"$BASH" "$repo/scripts/gates-stamp.sh" write "$repo" "$k2"
before=$(nruns)
if git -C "$repo" commit -q -m claude 2>/dev/null && [[ $(nruns) -eq $before ]]; then ok "9. a tree stamped by the Claude hook is not gated twice"
else bad "9. stamped tree"; fi

# 10. write refuses a key that is no longer the tree (edited during the run).
echo d >>"$repo/a.txt"
if "$BASH" "$repo/scripts/gates-stamp.sh" write "$repo" "$k2" 2>/dev/null; then bad "10. stale key stamped"
elif [[ ! -e "$(git -C "$repo" rev-parse --absolute-git-dir)/ferrispad-gates-ok" ]]; then ok "10. a stale key is not stamped, and the old stamp is gone"
else bad "10. old stamp left"; fi
git -C "$repo" commit -q -am d 2>/dev/null

# 11. A merge that commits goes through pre-merge-commit: refused when broken.
git -C "$repo" checkout -q -b side
touch "$repo/BROKEN"; git -C "$repo" add -A
FERRISPAD_GATES_CMD="pwd >> $(printf %q "$runs")" git -C "$repo" commit -q -m side-broken 2>/dev/null
git -C "$repo" checkout -q master
echo e >"$repo/m.txt"; git -C "$repo" add -A; git -C "$repo" commit -q -m m 2>/dev/null
if git -C "$repo" merge -q --no-ff --no-edit side 2>"$tmp/err"; then bad "11. a broken merge went through"
elif grep -q 'pre-merge-commit' "$tmp/err" || grep -q FAILED "$tmp/err"; then ok "11. a merge commit is gated (pre-merge-commit)"
else bad "11. merge refused for another reason: $(cat "$tmp/err")"; fi
git -C "$repo" merge --abort 2>/dev/null; rm -f "$repo/BROKEN"

# 12. A worktree is gated with the main checkout's hook, by its own tree.
git -C "$repo" worktree add -q "$tmp/wt" -b wtb master 2>/dev/null
touch "$tmp/wt/BROKEN"; git -C "$tmp/wt" add -A
if git -C "$tmp/wt" commit -q -m wt-broken 2>/dev/null; then bad "12. a broken worktree commit went through"
else ok "12. a worktree commit is gated on the worktree's own files"; fi
rm -f "$tmp/wt/BROKEN"; git -C "$tmp/wt" add -A
if git -C "$tmp/wt" commit -q --allow-empty -m wt-ok 2>/dev/null; then ok "13. the fixed worktree commit goes through"; else bad "13. worktree commit"; fi

# 14. No gates script: refused (fail closed).
mv "$repo/scripts/gates.sh" "$tmp/gates.sh.away"
echo f >>"$repo/a.txt"
if git -C "$repo" commit -q -am nogates 2>"$tmp/err"; then bad "14. committed without a gates script"
elif grep -q 'missing' "$tmp/err"; then ok "14. no gates script: the commit is refused"
else bad "14. refused for another reason: $(cat "$tmp/err")"; fi
mv "$tmp/gates.sh.away" "$repo/scripts/gates.sh"

# 15. key fails closed outside a repository.
if "$BASH" "$repo/scripts/gates-stamp.sh" fresh "$tmp" 2>/dev/null; then bad "15. fresh outside a repository"; else ok "15. fresh fails outside a repository"; fi

echo
echo "$pass passed, $fail failed ($BASH)"
[[ $fail -eq 0 ]]
