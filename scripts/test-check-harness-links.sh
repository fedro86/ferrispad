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
expect "14. the keys outside a front matter do not count" 1 ".agents/rules/alpha.md has no front matter"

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


# ---- Review round 1 (PR #413) ----

# R1. No variable lets scripts/gates.sh skip the check, on either path.
for os in Linux Darwin; do
  clean_tree
  mkdir -p "$t/scripts"
  cp "$CHECK" "$t/scripts/"
  rm "$t/.claude/skills/one"
  out=$(FERRISPAD_GATES_OS=$os FERRISPAD_GATES_CMD=true FERRISPAD_GATES_XVFB=env \
    FERRISPAD_GATES_DOCKER=true FERRISPAD_GATES_LINKS_DONE=1 "$SH" "$here/gates.sh" "$t" 2>&1)
  rc=$?
  expect "32. gates.sh on $os runs the check whatever the environment" 1 ".claude/skills/one is missing"
done

# R2. A harness folder that is a link (out of the checkout) is refused,
# by the check and by --fix, and nothing is changed behind it.
for d in .agents .agents/skills .agents/rules .claude .claude/skills .claude/rules .cursor .cursor/rules; do
  clean_tree
  outside="$tmp/outside$n"
  mkdir -p "$outside"
  cp -R "$t/$d/." "$outside/"
  ln -s "../../gone" "$outside/stale"
  rm -rf "${t:?}/$d"
  ln -s "$outside" "$t/$d"
  before=$(ls -laR "$outside")
  run "$t"
  expect "33. $d as a link: the check fails" 1 "$d is a link"
  run "$t" --fix
  expect "34. $d as a link: --fix fails" 1 "$d is a link"
  [[ $(ls -laR "$outside") == "$before" ]] && ok "35. $d as a link: nothing changed behind it" ||
    bad "35. $d as a link: --fix changed $outside"
done

# R3. The real files must be real: no link inside .agents/, nor for
# AGENTS.md and .claude/CLAUDE.md; --fix leaves their links alone.
mkdir -p "$tmp/elsewhere/ext"
printf -- '---\ntrigger: always_on\nalwaysApply: true\n---\n' > "$tmp/elsewhere/ext.md"
printf -- '---\nname: ext\ndescription: d\n---\n' > "$tmp/elsewhere/ext/SKILL.md"

clean_tree
ln -s "$tmp/elsewhere/ext.md" "$t/.agents/rules/ext.md"
ln -s ../../.agents/rules/ext.md "$t/.claude/rules/ext.md"
ln -s ../../.agents/rules/ext.md "$t/.cursor/rules/ext.mdc"
run "$t"
expect "36. a rule that is a link out of .agents" 1 ".agents/rules/ext.md is a link"

clean_tree
ln -s "$tmp/elsewhere/gone.md" "$t/.agents/rules/gone.md"
ln -s ../../.agents/rules/gone.md "$t/.claude/rules/gone.md"
run "$t" --fix
expect "37. a dangling rule link in .agents" 1 ".agents/rules/gone.md is a link"
[[ -L $t/.claude/rules/gone.md ]] && ok "38. --fix keeps the .claude link of a linked rule" || bad "38. --fix removed .claude/rules/gone.md"

clean_tree
ln -s "$tmp/elsewhere/ext" "$t/.agents/skills/ext"
ln -s ../../.agents/skills/ext "$t/.claude/skills/ext"
run "$t"
expect "39. a skill folder that is a link out of .agents" 1 ".agents/skills/ext is a link"

clean_tree
ln -s "$tmp/elsewhere/nothing" "$t/.agents/skills/gone"
ln -s ../../.agents/skills/gone "$t/.claude/skills/gone"
run "$t" --fix
expect "40. a dangling skill link in .agents" 1 ".agents/skills/gone is a link"
[[ -L $t/.claude/skills/gone ]] && ok "41. --fix keeps the .claude link of a linked skill" || bad "41. --fix removed .claude/skills/gone"

clean_tree
mv "$t/.agents/skills/one/SKILL.md" "$t/one-SKILL.md"
ln -s ../../../one-SKILL.md "$t/.agents/skills/one/SKILL.md"
run "$t"
expect "42. a SKILL.md that is a link" 1 ".agents/skills/one/SKILL.md is a link"

clean_tree
mv "$t/AGENTS.md" "$t/real-AGENTS.md"
ln -s real-AGENTS.md "$t/AGENTS.md"
run "$t"
expect "43. AGENTS.md as a link" 1 "AGENTS.md is a link"

clean_tree
mv "$t/.claude/CLAUDE.md" "$t/real-CLAUDE.md"
ln -s ../real-CLAUDE.md "$t/.claude/CLAUDE.md"
run "$t"
expect "44. .claude/CLAUDE.md as a link" 1 ".claude/CLAUDE.md is a link"

# R4. CI's token is read-only.
ci="$here/../.github/workflows/ci.yml"
if grep -q '^permissions:' "$ci" && grep -A2 '^permissions:' "$ci" | grep -q 'contents: read'; then
  ok "45. ci.yml sets permissions: contents: read"
else
  bad "45. ci.yml has no workflow-level permissions: contents: read"
fi

# R5. No skills, no rules, or a stray entry fail.
clean_tree
rm -rf "$t/.agents/skills/"* "$t/.claude/skills/"*
run "$t"
expect "46. no skill at all" 1 ".agents/skills has no skill"

clean_tree
rm -f "$t/.agents/rules/"* "$t/.claude/rules/"* "$t/.cursor/rules/"*
run "$t"
expect "47. no rule at all" 1 ".agents/rules has no rule"

clean_tree
printf 'x\n' > "$t/.agents/skills/stray.md"
run "$t"
expect "48. a stray file in .agents/skills" 1 ".agents/skills/stray.md is not a skill folder"
one_line "48"

clean_tree
mkdir -p "$t/.agents/rules/notes"
run "$t"
expect "49. a stray folder in .agents/rules" 1 ".agents/rules/notes is not a rule"
one_line "49"

# R6. The front matter must close, and a block scalar must hold text.
clean_tree
printf -- '---\ntrigger: always_on\nalwaysApply: true\n\n# alpha\n' > "$t/.agents/rules/alpha.md"
run "$t"
expect "50. a rule whose front matter never closes" 1 ".agents/rules/alpha.md has no closing --- for its front matter"
one_line "50"

clean_tree
printf -- '---\nname: one\ndescription: >\n---\n' > "$t/.agents/skills/one/SKILL.md"
run "$t"
expect "51. a description of only '>'" 1 ".agents/skills/one/SKILL.md has no description"

clean_tree
printf -- '---\nname: one\ndescription: |\n\n---\nbody\n' > "$t/.agents/skills/one/SKILL.md"
run "$t"
expect "52. a description of only '|'" 1 ".agents/skills/one/SKILL.md has no description"

clean_tree
printf -- '---\nname: one\ndescription: |-\n  Line one.\n\n  Line two.\nother: x\n---\n' > "$t/.agents/skills/one/SKILL.md"
run "$t"
expect "53. a literal block description with text passes" 0 "ok"

echo "$pass passed, $fail failed (bash $BASH_VERSION)"
[[ $fail -eq 0 ]]
