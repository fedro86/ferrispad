#!/usr/bin/env bash
# Tests for scripts/check-harness-links.sh (T0201). Each case builds a
# throwaway harness tree in a temp folder (a clean copy of the T0199
# layout, then one defect), runs the check on it and checks the exit code
# and the message. The real tree is never touched.
#
#   bash scripts/test-check-harness-links.sh        # bash 5
#   /bin/bash scripts/test-check-harness-links.sh   # macOS bash 3.2
#
# The check runs under the same bash as this file ($BASH). Written for
# bash 3.2 (macOS's /bin/bash) as well as bash 5. CI runs it (ci.yml).
set -uo pipefail

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
CHECK="$here/check-harness-links.sh"
SH="${BASH:-bash}"

tmp=$(mktemp -d "${TMPDIR:-/tmp}/ferrispad-harness-test.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT

pass=0
fail=0
ok() { pass=$((pass + 1)); echo "ok   $1"; }
bad() { fail=$((fail + 1)); echo "FAIL $1"; }

# A clean tree: two skills, two rules, their links, CLAUDE.md, and the
# Claude-only files that are not links by design (hooks/, settings.json).
n=0
clean_tree() {
  n=$((n + 1))
  t="$tmp/t$n"
  mkdir -p "$t/.agents/rules" "$t/.agents/skills" "$t/.claude/rules" \
    "$t/.claude/skills" "$t/.claude/hooks" "$t/.cursor/rules"
  printf '# AGENTS\n' > "$t/AGENTS.md"
  printf '@../AGENTS.md\n\n<!-- edit AGENTS.md -->\n' > "$t/.claude/CLAUDE.md"
  printf '{}\n' > "$t/.claude/settings.json"
  printf '#!/bin/sh\n' > "$t/.claude/hooks/hook.sh"
  for r in alpha beta; do
    printf -- '---\ntrigger: always_on\nalwaysApply: true\n---\n\n# %s\n' "$r" > "$t/.agents/rules/$r.md"
    ln -s "../../.agents/rules/$r.md" "$t/.claude/rules/$r.md"
    ln -s "../../.agents/rules/$r.md" "$t/.cursor/rules/$r.mdc"
  done
  for s in one two; do
    mkdir -p "$t/.agents/skills/$s"
    printf -- '---\nname: %s\ndescription: The %s skill.\n---\n\n# %s\n' "$s" "$s" "$s" > "$t/.agents/skills/$s/SKILL.md"
    ln -s "../../.agents/skills/$s" "$t/.claude/skills/$s"
  done
}

# run <tree> [args...]: sets $out (stdout+stderr) and $rc.
run() {
  local tree=$1
  shift
  out=$("$SH" "$CHECK" "$@" "$tree" 2>&1)
  rc=$?
}

# expect <case> <rc> <message substring>
expect() {
  if [[ $rc -ne $2 ]]; then
    bad "$1: exit $rc, expected $2; output: $out"
  elif [[ -n $3 && $out != *"$3"* ]]; then
    bad "$1: no \"$3\" in: $out"
  else
    ok "$1"
  fi
}

# Every problem is one line naming its path: the output has exactly one
# line when the tree has exactly one defect.
one_line() {
  local lines
  lines=$(printf '%s\n' "$out" | grep -c .)
  if [[ $lines -eq 1 ]]; then ok "$1 (one line)"; else bad "$1: $lines lines: $out"; fi
}

clean_tree
run "$t"
expect "1. a clean tree passes" 0 "ok"

clean_tree
mkdir -p "$t/.agents/skills/three"
printf -- '---\nname: three\ndescription: d\n---\n' > "$t/.agents/skills/three/SKILL.md"
run "$t"
expect "2. a skill without its .claude/skills link" 1 ".claude/skills/three is missing"
one_line "2"

clean_tree
rm "$t/.claude/rules/beta.md"
run "$t"
expect "3. a rule without its .claude/rules link" 1 ".claude/rules/beta.md is missing"
one_line "3"

clean_tree
rm "$t/.cursor/rules/alpha.mdc"
run "$t"
expect "4. a rule without its .cursor/rules link" 1 ".cursor/rules/alpha.mdc is missing"
one_line "4"

clean_tree
rm "$t/.claude/rules/alpha.md"
cp "$t/.agents/rules/alpha.md" "$t/.claude/rules/alpha.md"
run "$t"
expect "5. a regular file where a rule link should be" 1 ".claude/rules/alpha.md is a regular file, not a link"
one_line "5"

clean_tree
rm "$t/.claude/skills/one"
cp -R "$t/.agents/skills/one" "$t/.claude/skills/one"
run "$t"
expect "6. a folder where a skill link should be" 1 ".claude/skills/one is a folder, not a link"
one_line "6"

clean_tree
rm "$t/.claude/skills/two"
ln -s "$t/.agents/skills/two" "$t/.claude/skills/two"
run "$t"
expect "7. an absolute link" 1 ".claude/skills/two is an absolute link"
one_line "7"

clean_tree
rm "$t/.cursor/rules/beta.mdc"
ln -s "../../.agents/rules/alpha.md" "$t/.cursor/rules/beta.mdc"
run "$t"
expect "8. a link to the wrong counterpart" 1 ".cursor/rules/beta.mdc points to ../../.agents/rules/alpha.md, not ../../.agents/rules/beta.md"
one_line "8"

clean_tree
rm -r "$t/.agents/skills/two"
run "$t"
expect "9. a skill removed from .agents, its link left behind" 1 ".claude/skills/two is dangling"
one_line "9"

clean_tree
rm "$t/.agents/rules/beta.md"
run "$t"
expect "10. a rule removed from .agents, its links left behind" 1 ".cursor/rules/beta.mdc is dangling"
[[ $out == *".claude/rules/beta.md is dangling"* ]] && ok "10. both of its links" || bad "10. both of its links: $out"

clean_tree
printf '# no import\n' > "$t/.claude/CLAUDE.md"
run "$t"
expect "11. CLAUDE.md without the AGENTS.md import" 1 ".claude/CLAUDE.md does not import @../AGENTS.md"
one_line "11"

clean_tree
printf -- '---\nalwaysApply: true\n---\n' > "$t/.agents/rules/alpha.md"
run "$t"
expect "12. a rule without trigger: always_on" 1 ".agents/rules/alpha.md has no 'trigger: always_on'"
one_line "12"

clean_tree
printf -- '---\ntrigger: always_on\n---\n' > "$t/.agents/rules/beta.md"
run "$t"
expect "13. a rule without alwaysApply: true" 1 ".agents/rules/beta.md has no 'alwaysApply: true'"
one_line "13"

clean_tree
printf '# alpha\n\ntrigger: always_on\nalwaysApply: true\n' > "$t/.agents/rules/alpha.md"
run "$t"
expect "14. the keys outside a front matter do not count" 1 ".agents/rules/alpha.md has no 'trigger: always_on'"

clean_tree
printf -- '---\nname: uno\ndescription: d\n---\n' > "$t/.agents/skills/one/SKILL.md"
run "$t"
expect "15. a skill whose name is not its folder" 1 ".agents/skills/one/SKILL.md has name 'uno', not 'one'"
one_line "15"

clean_tree
printf -- '---\nname: two\n---\n' > "$t/.agents/skills/two/SKILL.md"
run "$t"
expect "16. a skill without a description" 1 ".agents/skills/two/SKILL.md has no description"
one_line "16"

clean_tree
rm "$t/.agents/skills/two/SKILL.md"
run "$t"
expect "17. a skill folder without SKILL.md" 1 ".agents/skills/two/SKILL.md is missing"

clean_tree
printf -- '---\nname: "one"\ndescription: >\n  A folded one.\n---\n' > "$t/.agents/skills/one/SKILL.md"
run "$t"
expect "18. a quoted name and a folded description pass" 0 "ok"

clean_tree
printf 'x\n' > "$t/.claude/rules/claude-only.md"
mkdir -p "$t/.claude/skills/claude-only"
printf 'x\n' > "$t/.claude/hooks/other.sh"
run "$t"
expect "19. Claude-only files that are not links are left alone" 0 "ok"

# --fix: the missing and the dangling cases are repaired, the copy is not.
clean_tree
mkdir -p "$t/.agents/skills/demo"
printf -- '---\nname: demo\ndescription: d\n---\n' > "$t/.agents/skills/demo/SKILL.md"
rm "$t/.cursor/rules/beta.mdc"
rm -r "$t/.agents/skills/two"
run "$t" --fix
expect "20. --fix repairs missing and dangling links" 0 "created .claude/skills/demo"
run "$t"
expect "21. the fixed tree passes" 0 "ok"
[[ $(readlink "$t/.claude/skills/demo") == ../../.agents/skills/demo ]] &&
  ok "22. the created skill link is relative" || bad "22. $(readlink "$t/.claude/skills/demo")"
[[ $(readlink "$t/.cursor/rules/beta.mdc") == ../../.agents/rules/beta.md ]] &&
  ok "23. the created rule link is relative" || bad "23. $(readlink "$t/.cursor/rules/beta.mdc")"
[[ ! -e $t/.claude/skills/two && ! -L $t/.claude/skills/two ]] &&
  ok "24. the dangling link is removed" || bad "24. .claude/skills/two still there"

clean_tree
rm "$t/.claude/rules/alpha.md"
printf 'my own edit\n' > "$t/.claude/rules/alpha.md"
rm "$t/.claude/skills/one"
mkdir -p "$t/.claude/skills/one"
printf 'my skill edit\n' > "$t/.claude/skills/one/SKILL.md"
run "$t" --fix
expect "25. --fix leaves a copy to the person" 1 ".claude/rules/alpha.md is a regular file, not a link"
[[ $(cat "$t/.claude/rules/alpha.md") == "my own edit" && ! -L $t/.claude/rules/alpha.md ]] &&
  ok "26. the regular file is unchanged" || bad "26. the regular file was changed"
[[ $(cat "$t/.claude/skills/one/SKILL.md") == "my skill edit" && ! -L $t/.claude/skills/one ]] &&
  ok "27. the folder is unchanged" || bad "27. the folder was changed"

clean_tree
rm "$t/.claude/skills/two"
ln -s "$t/.agents/skills/two" "$t/.claude/skills/two"
run "$t" --fix
expect "28. --fix leaves an absolute link to the person" 1 ".claude/skills/two is an absolute link"

# Paths with spaces.
mkdir -p "$tmp/with space"
clean_tree
mv "$t" "$tmp/with space/tree"
run "$tmp/with space/tree"
expect "29. a checkout path with a space" 0 "ok"

# With no argument, the check takes the git checkout it is run from.
clean_tree
git -C "$t" init -q 2>/dev/null
mkdir -p "$t/sub"
out=$(cd "$t/sub" && "$SH" "$CHECK" 2>&1)
rc=$?
expect "30. no argument: the enclosing git checkout" 0 "ok"

out=$("$SH" "$CHECK" --bogus "$t" 2>&1)
rc=$?
expect "31. an unknown option is refused" 2 "usage"

echo "$pass passed, $fail failed (bash $BASH_VERSION)"
[[ $fail -eq 0 ]]
