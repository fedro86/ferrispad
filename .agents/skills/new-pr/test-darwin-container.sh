#!/usr/bin/env bash
# Tests of the macOS path of shoot.sh, compare.sh and visual_check.sh
# (T0196): the `docker run` each hands to scripts/linux-container.sh.
# Prints "ok <case>" per passing case and exits 0 only if every case passes.
#
# No container starts: FERRISPAD_GATES_OS=Darwin takes the macOS path on any
# host, and a stand-in docker (FERRISPAD_GATES_DOCKER) records its arguments
# and exits 0. Run it from a checkout, under bash 5 and macOS's /bin/bash.
set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)
top=$(cd "$here" && git rev-parse --show-toplevel)
top=$(cd "$top" && pwd -P)
bash=${BASH:-bash}
mkdir -p "$HOME/.cache"
tmp=$(mktemp -d "$HOME/.cache/ferrispad-test-darwin.XXXXXX")
tmp=$(cd "$tmp" && pwd -P)
trap 'rm -rf -- "$tmp"' EXIT
fails=0
ok() { echo "ok $1"; }
fail() { echo "FAIL $1"; fails=$((fails + 1)); }

cat > "$tmp/docker" <<'SH'
#!/usr/bin/env bash
# Stand-in docker: `run` writes its arguments, one per line, to
# $FAKE_LOG.<n>; everything else (info, rm) succeeds.
[ "$1" = run ] || exit 0
n=$(ls "$FAKE_LOG".* 2>/dev/null | wc -l | tr -d ' ')
printf '%s\n' "$@" > "$FAKE_LOG.$((n + 1))"
SH
chmod +x "$tmp/docker"
export FERRISPAD_GATES_OS=Darwin FERRISPAD_GATES_DOCKER="$tmp/docker" FAKE_LOG="$tmp/run"
unset FERRISPAD_CONTAINER SHOOT_INNER

# runs TOOL ARGS... — run the tool from the checkout; sets $status, $err
# and $log (the last `docker run` arguments, or empty).
runs() {
  rm -f "$tmp"/run.*
  err=$(cd "$top" && "$bash" "$@" 2>&1 >/dev/null)
  status=$?
  log=$(ls "$tmp"/run.* 2>/dev/null | tail -1)
}
# name_of — the --name docker run was given.
name_of() { [ -n "$log" ] && awk 'p { print; exit } $0 == "--name" { p = 1 }' "$log"; }
# dup_mounts — container paths mounted more than once.
dup_mounts() {
  [ -n "$log" ] && awk 'p { split($0, a, ":"); print a[2]; p = 0; next } $0 == "-v" { p = 1 }' "$log" | sort | uniq -d
}
# mount_of PATH — the -v spec whose container path is PATH.
mount_of() {
  [ -n "$log" ] && awk -v want="$1" 'p { split($0, a, ":"); if (a[2] == want) print; p = 0; next } $0 == "-v" { p = 1 }' "$log"
}

mkdir -p "$tmp/scen" "$tmp/out" "$tmp/page"
printf 'scenario() { :; }\n' > "$tmp/scen/s.sh"
printf '<html><body></body></html>\n' > "$tmp/page/p.html"

# 1. Each tool runs a container of its own name: a gates run in the same
#    checkout (`docker rm -f` of its name first) must not kill a compare.
runs scripts/gates.sh
gates_name=$(name_of)
runs .claude/skills/new-pr/compare.sh "$tmp/scen/s.sh" "$tmp/out"
compare_name=$(name_of)
runs .claude/skills/new-pr/shoot.sh /bin/true "$tmp/out" "$tmp/scen/s.sh"
shoot_name=$(name_of)
runs .claude/skills/new-pr/visual_check.sh "$tmp/page/p.html" "$tmp/out"
vc_name=$(name_of)
names="$gates_name $compare_name $shoot_name $vc_name"
if [ -z "$gates_name" ] || [ -z "$compare_name" ] || [ -z "$shoot_name" ] || [ -z "$vc_name" ]; then
  fail "names: a container without a name: '$names'"
elif [ "$(printf '%s\n' $names | sort -u | wc -l | tr -d ' ')" -ne 4 ]; then
  fail "names: two tools share a container name: $names"
else
  ok "names: $names"
fi
for pair in "compare:$compare_name" "shoot:$shoot_name" "visual-check:$vc_name"; do
  case "${pair#*:}" in
    *-"${pair%%:*}") ok "name of ${pair%%:*}" ;;
    *) fail "name of ${pair%%:*}: '${pair#*:}' does not end in -${pair%%:*}" ;;
  esac
done

# 2. shoot.sh with no argument reaches the container, whose Linux path
#    prints the usage; it must not die on an empty array (bash 3.2).
runs .claude/skills/new-pr/shoot.sh
if [[ $err == *"unbound variable"* ]] || [ -z "$log" ]; then
  fail "shoot no args: exit $status, no docker run; stderr: ${err:-<empty>}"
elif [ "$(tail -1 "$log")" != "$here/shoot.sh" ]; then
  fail "shoot no args: the command ends in '$(tail -1 "$log")', not shoot.sh alone"
else
  ok "shoot no args: reaches the container with no argument"
fi

# 3. compare.sh refuses an outdir that leaves $HOME through `..` or a link,
#    and creates nothing.
esc="ferrispad-escape-$$"
runs .claude/skills/new-pr/compare.sh "$tmp/scen/s.sh" "$HOME/../$esc"
if [ "$status" -ne 2 ] || [[ $err != *"outdir must be under"* ]] || [ -n "$log" ] || [ -e "$HOME/../$esc" ]; then
  fail "outdir ..: exit $status, docker run: ${log:-none}; stderr: ${err:-<empty>}"
else
  ok "outdir ..: refused"
fi
outside=$(mktemp -d)
ln -s "$outside" "$tmp/link"
runs .claude/skills/new-pr/compare.sh "$tmp/scen/s.sh" "$tmp/link/x"
if [ "$status" -ne 2 ] || [[ $err != *"outdir must be under"* ]] || [ -n "$log" ] || [ -e "$outside/x" ]; then
  fail "outdir link: exit $status, docker run: ${log:-none}; stderr: ${err:-<empty>}"
else
  ok "outdir link: refused"
fi
rm -rf -- "$outside"

# 4. A folder given twice (outdir = scenario folder = checkout, page folder =
#    outdir) is mounted once, read-write when one of them is.
dup_case() { # dup_case NAME RW-PATH TOOL ARGS...
  local name=$1 rw=$2 d m
  shift 2
  runs "$@"
  d=$(dup_mounts)
  m=$(mount_of "$rw")
  if [ -z "$log" ]; then
    fail "$name: no docker run (exit $status); stderr: ${err:-<empty>}"
  elif [ -n "$d" ]; then
    fail "$name: mounted twice: $d"
  elif [ "$m" != "$rw:$rw" ]; then
    fail "$name: $rw is mounted '${m:-not at all}', not read-write"
  else
    ok "$name"
  fi
}
cp "$tmp/scen/s.sh" "$tmp/out/s.sh"
dup_case "compare outdir = scenario folder" "$tmp/out" \
  .claude/skills/new-pr/compare.sh "$tmp/out/s.sh" "$tmp/out"
# shoot.sh, not compare.sh: compare.sh refuses an outdir outside $HOME,
# and a fresh clone in /tmp is one.
dup_case "shoot outdir = checkout" "$top" \
  .claude/skills/new-pr/shoot.sh /bin/true "$top" "$tmp/scen/s.sh"
dup_case "shoot outdir = scenario folder" "$tmp/out" \
  .claude/skills/new-pr/shoot.sh /bin/true "$tmp/out" "$tmp/out/s.sh"
cp "$tmp/page/p.html" "$tmp/out/p.html"
dup_case "visual_check outdir = page folder" "$tmp/out" \
  .claude/skills/new-pr/visual_check.sh "$tmp/out/p.html" "$tmp/out"

# 5. visual_check.sh's chrome shim runs chrome_shim.py from a folder whose
#    path has a space. In the container (FERRISPAD_CONTAINER=1), with a
#    stand-in nix whose "python3" records its arguments.
sp="$tmp/new pr"
mkdir -p "$sp/fakenix/bin" "$sp/nixout/bin"
cp "$here/visual_check.sh" "$here/chrome_shim.py" "$sp/"
printf '#!/bin/sh\necho "%s/nixout"\n' "$sp" > "$sp/fakenix/bin/nix"
printf '#!/bin/sh\nprintf "%%s\\n" "$@" > "%s/py-args"\n' "$sp" > "$sp/nixout/bin/python3"
chmod +x "$sp/fakenix/bin/nix" "$sp/nixout/bin/python3"
(cd "$tmp" && FERRISPAD_CONTAINER=1 PATH="$sp/fakenix/bin:$PATH" "$bash" "$sp/visual_check.sh" "$tmp/page/p.html" "$tmp/vc" >/dev/null 2>&1)
if [ -x "$tmp/vc/chrome-shim" ]; then "$tmp/vc/chrome-shim" --flag >/dev/null 2>&1; fi
if [ "$(head -1 "$sp/py-args" 2>/dev/null)" = "$sp/chrome_shim.py" ]; then
  ok "chrome shim: quoted path"
else
  fail "chrome shim: python3 got '$(head -1 "$sp/py-args" 2>/dev/null)', not '$sp/chrome_shim.py'"
fi

if [ "$fails" -eq 0 ]; then
  echo "all ok"
else
  echo "$fails failed"
  exit 1
fi
