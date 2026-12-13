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
  [[ -z "$(git -C "$repo" config --get core.hooksPath)" ]] &&
  grep -q 'ferrispad-git-hook-stub' "$repo/.git/hooks/pre-commit" &&
  grep -q 'ferrispad-git-hook-stub' "$repo/.git/hooks/pre-merge-commit"; then
  ok "2. installed: stubs in .git/hooks/, no core.hooksPath"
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

# --- T0199 review round 1 -------------------------------------------------
# mkrepo <dir>: a fresh repository with the hooks and scripts, committed.
mkrepo() {
  mkdir -p "$1/scripts"
  git -C "$1" init -q -b master
  cp -R "$src/.githooks" "$1/"
  rm -f "$1/.githooks/test-git-hooks.sh"
  cp "$src/scripts/gates.sh" "$src/scripts/gates-stamp.sh" "$src/scripts/install-git-hooks.sh" "$1/scripts/"
  echo a >"$1/a.txt"
  git -C "$1" add -A
  git -C "$1" -c core.hooksPath=/dev/null commit -q -m init
}
# installed <dir>: does a commit in <dir> run any FerrisPad hook?
hooks_set() { [[ -n "$(git -C "$1" config --get core.hooksPath)" || -e "$(git -C "$1" rev-parse --path-format=absolute --git-common-dir)/hooks/pre-commit" ]]; }

# 16. An unknown argument installs nothing and exits 2 (usage).
r="$tmp/r16"; mkrepo "$r"
(cd "$r" && "$BASH" scripts/install-git-hooks.sh --bogus >/dev/null 2>&1); rc=$?
if [[ $rc -eq 2 ]] && ! hooks_set "$r"; then ok "16. an unknown flag exits 2 and installs nothing"
else bad "16. --bogus: exit $rc, hooks set: $(hooks_set "$r" && echo yes || echo no)"; fi

# 17. --help prints the usage and installs nothing.
(cd "$r" && "$BASH" scripts/install-git-hooks.sh --help >"$tmp/out" 2>&1); rc=$?
if [[ $rc -eq 0 ]] && grep -qi usage "$tmp/out" && ! hooks_set "$r"; then ok "17. --help prints the usage and installs nothing"
else bad "17. --help: exit $rc, hooks set: $(hooks_set "$r" && echo yes || echo no)"; fi

# 18. The install refuses when a hook it needs is missing (pre-merge-commit).
r="$tmp/r18"; mkrepo "$r"; rm -f "$r/.githooks/pre-merge-commit"
if (cd "$r" && "$BASH" scripts/install-git-hooks.sh >/dev/null 2>&1) || hooks_set "$r"; then bad "18. installed without pre-merge-commit"
else ok "18. no pre-merge-commit: the install refuses and writes nothing"; fi

# 19. --uninstall: no hook runs any more, and --check says so.
r="$tmp/r19"; mkrepo "$r"
(cd "$r" && "$BASH" scripts/install-git-hooks.sh >/dev/null 2>&1)
(cd "$r" && "$BASH" scripts/install-git-hooks.sh --uninstall >/dev/null 2>&1); rc=$?
touch "$r/BROKEN"; git -C "$r" add -A
if [[ $rc -eq 0 ]] && ! hooks_set "$r" && git -C "$r" commit -q -m off 2>/dev/null &&
  ! (cd "$r" && "$BASH" scripts/install-git-hooks.sh --check >/dev/null 2>&1); then ok "19. --uninstall disables the hooks"
else bad "19. --uninstall: exit $rc"; fi

# 20. A failed run removes the stamp: a tree that was green and then fails
#     (a forced run, a stricter gates.sh) is not skipped afterwards.
r="$tmp/r20"; mkrepo "$r"
(cd "$r" && "$BASH" scripts/install-git-hooks.sh >/dev/null 2>&1)
echo b >>"$r/a.txt"; git -C "$r" add -A
git -C "$r" commit -q -m green 2>/dev/null
FERRISPAD_GIT_HOOK_FORCE=1 FERRISPAD_GATES_CMD=false git -C "$r" commit -q --allow-empty -m forced 2>/dev/null
if FERRISPAD_GATES_CMD=false git -C "$r" commit -q --allow-empty -m after 2>/dev/null; then bad "20. a tree that failed its last run skipped the gates (stale stamp)"
elif [[ ! -e "$(git -C "$r" rev-parse --absolute-git-dir)/ferrispad-gates-ok" ]]; then ok "20. a failed run removes the stamp"
else bad "20. refused, but the stamp is still there"; fi

# 21. The main checkout moved after the install: still gated, not skipped.
r="$tmp/r21"; mkrepo "$r"
(cd "$r" && "$BASH" scripts/install-git-hooks.sh >/dev/null 2>&1)
mv "$r" "$tmp/r21-moved"; r="$tmp/r21-moved"
touch "$r/BROKEN"; git -C "$r" add -A
if git -C "$r" commit -q -m moved 2>/dev/null; then bad "21. after a move of the main checkout, a broken commit went through ungated"
else ok "21. after a move of the main checkout, commits are still gated"; fi

# 22. The main checkout on a commit without .githooks/: a worktree's commit
#     is refused (fail closed), not silently ungated, and --check says why.
r="$tmp/r22"; mkdir -p "$r"; git -C "$r" init -q -b master
echo a >"$r/a.txt"; git -C "$r" add -A; git -C "$r" -c core.hooksPath=/dev/null commit -q -m old
mkdir -p "$r/scripts"; cp -R "$src/.githooks" "$r/"; rm -f "$r/.githooks/test-git-hooks.sh"
cp "$src/scripts/gates.sh" "$src/scripts/gates-stamp.sh" "$src/scripts/install-git-hooks.sh" "$r/scripts/"
git -C "$r" add -A; git -C "$r" -c core.hooksPath=/dev/null commit -q -m hooks
(cd "$r" && "$BASH" scripts/install-git-hooks.sh >/dev/null 2>&1)
git -C "$r" worktree add -q "$tmp/r22-wt" -b wt22 master 2>/dev/null
git -C "$r" checkout -q --detach HEAD~1
echo c >>"$tmp/r22-wt/a.txt"; git -C "$tmp/r22-wt" add -A
if git -C "$tmp/r22-wt" commit -q -m wt 2>/dev/null; then bad "22. main checkout without .githooks/: a worktree commit went through ungated"
elif ! (cd "$tmp/r22-wt" && "$BASH" scripts/install-git-hooks.sh --check >/dev/null 2>&1); then ok "22. main checkout without .githooks/: refused, and --check fails"
else bad "22. refused, but --check passes"; fi

# 23. An earlier install's core.hooksPath (<main>/.githooks) is replaced by
#     the stubs; a foreign core.hooksPath or a foreign hook is refused.
r="$tmp/r23"; mkrepo "$r"
git -C "$r" config core.hooksPath "$r/.githooks"
if (cd "$r" && "$BASH" scripts/install-git-hooks.sh >/dev/null 2>&1) &&
  [[ -z "$(git -C "$r" config --get core.hooksPath)" ]] &&
  (cd "$r" && "$BASH" scripts/install-git-hooks.sh --check >/dev/null 2>&1); then ok "23. an earlier core.hooksPath install is migrated to the stubs"
else bad "23. migration from core.hooksPath"; fi
git -C "$r" config core.hooksPath /elsewhere
if (cd "$r" && "$BASH" scripts/install-git-hooks.sh >/dev/null 2>&1); then bad "24. installed over a foreign core.hooksPath"
elif (cd "$r" && "$BASH" scripts/install-git-hooks.sh --check >"$tmp/out" 2>&1); then bad "24. --check passes with a foreign core.hooksPath"
elif ! grep -qF 'git config --unset core.hooksPath' "$tmp/out" || grep -qF 'run scripts/install-git-hooks.sh again' "$tmp/out"; then bad "24. --check does not say to unset the foreign core.hooksPath: $(cat "$tmp/out")"
else ok "24. a foreign core.hooksPath is refused, and --check says to unset it"; fi
r="$tmp/r25"; mkrepo "$r"
printf '#!/bin/sh\nexit 0\n' >"$r/.git/hooks/pre-commit"; chmod +x "$r/.git/hooks/pre-commit"
if (cd "$r" && "$BASH" scripts/install-git-hooks.sh >/dev/null 2>&1) || grep -q ferrispad "$r/.git/hooks/pre-commit"; then bad "25. a foreign pre-commit hook was overwritten"
else ok "25. a foreign pre-commit hook is kept: the install refuses"; fi

# 26. gates-stamp.sh: an unreadable stamp is "not fresh", without a message;
#     an interrupted key leaves no throwaway index behind.
r="$tmp/r26"; mkrepo "$r"
sf="$(git -C "$r" rev-parse --absolute-git-dir)/ferrispad-gates-ok"
"$BASH" "$r/scripts/gates-stamp.sh" key "$r" >"$sf"; chmod 000 "$sf"
if [[ -r $sf ]]; then ok "26. (skipped: the stamp stays readable for this user)"
elif "$BASH" "$r/scripts/gates-stamp.sh" fresh "$r" 2>"$tmp/err"; then bad "26. an unreadable stamp counts as fresh"
elif [[ -s $tmp/err ]]; then bad "26. an unreadable stamp prints: $(cat "$tmp/err")"
else ok "26. an unreadable stamp: not fresh, silently"; fi
chmod 600 "$sf"
# 27: a git stand-in that pauses in `add -A`, so the TERM lands while the
#     throwaway index exists; the subshell drops this script's EXIT trap,
#     which would delete $tmp under bash 3.2.
itmp="$tmp/r27-tmp" sig="$tmp/r27-in-add" gbin="$tmp/r27-bin"; mkdir -p "$itmp" "$gbin"
real_git=$(command -v git)
printf '#!/bin/sh\ncase " $* " in *" add -A "*) : >%s; sleep 2 ;; esac\nexec %s "$@"\n' \
  "$(printf %q "$sig")" "$(printf %q "$real_git")" >"$gbin/git"
chmod +x "$gbin/git"
(trap - EXIT; PATH="$gbin:$PATH" TMPDIR=$itmp exec "$BASH" "$r/scripts/gates-stamp.sh" key "$r" >/dev/null) & pid=$!
i=0
while [[ ! -e $sig && $i -lt 100 ]]; do sleep 0.1; i=$((i + 1)); done
before27=$(ls -A "$itmp")
kill -TERM "$pid" 2>/dev/null; wait "$pid" 2>/dev/null
if [[ ! -e $sig || -z $before27 ]]; then bad "27. the throwaway index never appeared (in add: $([[ -e $sig ]] && echo yes || echo no))"
elif [[ -d $itmp && -z "$(ls -A "$itmp")" ]]; then ok "27. an interrupted key leaves no throwaway index"
else bad "27. left behind: $(ls -A "$itmp" 2>&1)"; fi

echo
echo "$pass passed, $fail failed ($BASH)"
[[ $fail -eq 0 ]]
