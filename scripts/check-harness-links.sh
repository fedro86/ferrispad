#!/usr/bin/env bash
# Check that every shared skill and rule is linked for every agent (T0201).
#
#   scripts/check-harness-links.sh [--fix] [<checkout>]   # default: this git checkout
#
# Since T0199 the skills, rules and instructions exist once, in AGENTS.md
# and .agents/, and each agent reaches them from its own place through
# relative links (AGENTS.md, "Agent harness"):
#   .claude/skills/<name>      -> ../../.agents/skills/<name>
#   .claude/rules/<rule>.md    -> ../../.agents/rules/<rule>.md
#   .cursor/rules/<rule>.mdc   -> ../../.agents/rules/<rule>.md
#   .claude/CLAUDE.md          imports @../AGENTS.md
# Claude Code reads only .claude/, so a skill or rule added to .agents/
# without its link is invisible to it; a copy where a link should be splits
# the one source in two. One line per problem, naming the path:
#   - a link that is missing, a regular file or folder (a copy), absolute,
#     pointing somewhere other than its own .agents/ counterpart, or
#     dangling (its target is gone);
#   - .claude/CLAUDE.md without the @../AGENTS.md import;
#   - a rule without `trigger: always_on` (Antigravity drops it) or
#     `alwaysApply: true` (Cursor) in its front matter, a SKILL.md whose
#     `name` is not its folder (Cursor) or without a `description`
#     (Antigravity).
# Other files under .claude/ and .cursor/ (hooks/, settings.json, a
# Claude-only file that is not a link) are left alone.
#
# Read-only by default. --fix creates the missing links (relative) and
# removes the dangling ones; it never replaces a regular file or folder,
# which may be the only copy of someone's edit, nor rewrites a wrong link:
# those stay reported, for a person to decide.
#
# Exit 0 when all is well (one "ok" line), 1 with problems, 2 on a usage
# error. scripts/gates.sh runs it before cargo; CI runs it and its tests
# (scripts/test-check-harness-links.sh). Written for bash 3.2 (macOS's
# /bin/bash) as well as bash 5.
set -uo pipefail

usage() { echo "usage: $0 [--fix] [<checkout>]" >&2; exit 2; }

fix=0
root=""
for arg in "$@"; do
  case "$arg" in
    --fix) fix=1 ;;
    -h | --help) echo "usage: $0 [--fix] [<checkout>]"; exit 0 ;;
    -*) usage ;;
    *) [[ -z $root ]] || usage; root=$arg ;;
  esac
done
if [[ -z $root ]]; then
  root=$(git rev-parse --show-toplevel 2>/dev/null || pwd)
fi
cd -- "$root" 2>/dev/null || { echo "check-harness-links: no folder $root" >&2; exit 2; }

problems=0
problem() { problems=$((problems + 1)); printf '%s\n' "$1"; }

NL='
'
expected="$NL"   # every link path that has a counterpart, one per line

# The value of <key> in <file>'s YAML front matter (between a first line
# `---` and the next `---`), unquoted; status 1 when the key is absent.
fm_value() {
  # Plain bash, no awk or sed: the gates' container has neither outside the
  # Nix shell.
  local line n=0 v q="'"
  while IFS= read -r line || [[ -n $line ]]; do
    line=${line%$'\r'}
    n=$((n + 1))
    if [[ $n == 1 ]]; then
      [[ $line == --- ]] || return 1
      continue
    fi
    [[ $line == --- ]] && return 1
    case "$line" in
      "$2:"*)
        v=${line#"$2:"}
        v=${v#"${v%%[![:space:]]*}"}
        v=${v%"${v##*[![:space:]]}"}
        if [[ ${#v} -ge 2 && ( ($v == \"*\" ) || ($v == $q*$q) ) ]]; then
          v=${v:1:${#v}-2}
        fi
        printf '%s\n' "$v"
        return 0
        ;;
    esac
  done < "$1"
  return 1
}

# check_link <path> <relative target>: the link of one .agents/ entry.
check_link() {
  local p=$1 t=$2 x
  expected="$expected$p$NL"
  if [[ -L $p ]]; then
    x=$(readlink -- "$p")
    case "$x" in
      /*) problem "$p is an absolute link ($x): an absolute link breaks in every other clone and worktree; make it $t" ;;
      "$t") ;;
      *) problem "$p points to $x, not $t" ;;
    esac
  elif [[ -d $p ]]; then
    problem "$p is a folder, not a link to $t: a copy? Move any edit into ${t#../../}, then replace it with the link"
  elif [[ -e $p ]]; then
    problem "$p is a regular file, not a link to $t: a copy? Move any edit into ${t#../../}, then replace it with the link"
  elif [[ $fix == 1 ]]; then
    if mkdir -p -- "$(dirname -- "$p")" && ln -s -- "$t" "$p"; then
      echo "created $p -> $t"
    else
      problem "$p is missing, and could not be created"
    fi
  else
    problem "$p is missing: ln -s $t $p (or run scripts/check-harness-links.sh --fix)"
  fi
}

# The skills.
nskills=0
if [[ -d .agents/skills ]]; then
  for d in .agents/skills/*/; do
    [[ -d $d ]] || continue
    s=$(basename -- "$d")
    nskills=$((nskills + 1))
    f=".agents/skills/$s/SKILL.md"
    if [[ ! -f $f ]]; then
      problem "$f is missing"
    else
      if ! name=$(fm_value "$f" name); then
        problem "$f has no name (Cursor needs name: $s)"
      elif [[ $name != "$s" ]]; then
        problem "$f has name '$name', not '$s' (its folder)"
      fi
      if ! desc=$(fm_value "$f" description) || [[ -z $desc ]]; then
        problem "$f has no description (Antigravity needs one)"
      fi
    fi
    check_link ".claude/skills/$s" "../../.agents/skills/$s"
  done
else
  problem ".agents/skills is missing"
fi

# The rules.
nrules=0
if [[ -d .agents/rules ]]; then
  for f in .agents/rules/*.md; do
    [[ -f $f ]] || continue
    r=$(basename -- "$f" .md)
    nrules=$((nrules + 1))
    [[ $(fm_value "$f" trigger) == always_on ]] ||
      problem "$f has no 'trigger: always_on' in its front matter (Antigravity drops the rule)"
    [[ $(fm_value "$f" alwaysApply) == true ]] ||
      problem "$f has no 'alwaysApply: true' in its front matter (Cursor)"
    check_link ".claude/rules/$r.md" "../../.agents/rules/$r.md"
    check_link ".cursor/rules/$r.mdc" "../../.agents/rules/$r.md"
  done
else
  problem ".agents/rules is missing"
fi

# Links with no counterpart: dangling (an entry removed from .agents/), or
# pointing elsewhere. Files that are not links are Claude-only: left alone.
for p in .claude/skills/* .claude/rules/* .cursor/rules/*; do
  [[ -L $p ]] || continue
  case "$expected" in *"$NL$p$NL"*) continue ;; esac
  x=$(readlink -- "$p")
  if [[ ! -e $p ]]; then
    if [[ $fix == 1 ]]; then
      if rm -f -- "$p"; then echo "removed $p (dangling, -> $x)"; else problem "$p is dangling (-> $x), and could not be removed"; fi
    else
      problem "$p is dangling (-> $x): its target is gone; remove it (or run scripts/check-harness-links.sh --fix)"
    fi
  else
    problem "$p -> $x is not the link of any skill or rule in .agents/"
  fi
done

# The instructions.
if [[ ! -f AGENTS.md ]]; then
  problem "AGENTS.md is missing"
fi
if [[ ! -f .claude/CLAUDE.md ]]; then
  problem ".claude/CLAUDE.md is missing: it must import @../AGENTS.md"
elif ! tr -d '\r' < .claude/CLAUDE.md | grep -qxE '[[:space:]]*@\.\./AGENTS\.md[[:space:]]*'; then
  problem ".claude/CLAUDE.md does not import @../AGENTS.md (a line of its own)"
fi

if [[ $problems -gt 0 ]]; then
  exit 1
fi
echo "harness links ok: $nskills skills and $nrules rules linked for Claude Code and Cursor"
exit 0
