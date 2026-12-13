#!/usr/bin/env bash
# Tests for pre-commit-gates.sh (T0054). Not wired as a hook; run by hand:
#
#   bash .claude/hooks/test-pre-commit-gates.sh
#
# Builds a throwaway "main checkout" repo plus git worktrees of it under a
# temp dir, then pipes synthetic PreToolUse payloads into the hook. The real
# cargo gates are replaced by FERRISPAD_GATES_CMD='test ! -e BROKEN', so a
# directory "fails the gates" exactly when it contains a BROKEN file. That
# keeps the suite to a second or two and independent of the Rust code.
#
# The hook runs under the bash that runs this file ($BASH), so on macOS
# (T0194) run it twice: `/bin/bash <this>` (bash 3.2) and `bash <this>`.
set -uo pipefail

HOOK="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/pre-commit-gates.sh"

# pwd -P: on macOS the temp dir is under /var, a symlink to /private/var,
# and the hook reports the resolved path (git rev-parse --show-toplevel).
tmp="$(cd "$(mktemp -d)" && pwd -P)"
trap 'rm -rf "$tmp"' EXIT
echo "hook under $BASH ($BASH_VERSION)"

main="$tmp/main"
wt="$tmp/wt-broken"
wt_clean="$tmp/wt-clean"
other="$tmp/other-repo"

quiet_git() { git "$@" >/dev/null 2>&1; }
quiet_git init -q -b master "$main"
quiet_git -C "$main" -c user.name=t -c user.email=t@t commit -q --allow-empty -m init
quiet_git -C "$main" worktree add -q -b wt-broken "$wt"
quiet_git -C "$main" worktree add -q -b wt-clean "$wt_clean"
quiet_git init -q -b master "$other"
mkdir -p "$wt/src"
touch "$wt/BROKEN" "$other/BROKEN"

export CLAUDE_PROJECT_DIR="$main"
export FERRISPAD_GATES_CMD='test ! -e BROKEN'
# The Linux path of gates.sh, on any host; the Darwin cases (39-41) set it.
export FERRISPAD_GATES_OS=Linux
# xvfb-run stand-in (T0122): no Xvfb in the tests, only the DISPLAY it sets.
# It also records the command line of its parent, gates.sh, so the suite
# can check which bash ran gates.sh.
printf '#!/usr/bin/env bash\nps -o args= -p "$PPID" > %q\nexport DISPLAY=:99\nexec "$@"\n' \
  "$tmp/gates-shell" > "$tmp/fake-xvfb-run"
chmod +x "$tmp/fake-xvfb-run"
export FERRISPAD_GATES_XVFB="$tmp/fake-xvfb-run"

# payload <command> [cwd] — a PreToolUse(Bash) payload; cwd omitted if empty.
payload() {
  python3 -c '
import json, sys
d = {"hook_event_name": "PreToolUse", "tool_name": "Bash",
     "tool_input": {"command": sys.argv[1]}}
if len(sys.argv) > 2 and sys.argv[2]:
    d["cwd"] = sys.argv[2]
print(json.dumps(d))' "$@"
}

pass=0
fail=0
# check <name> <expected-exit> <command> [cwd] — runs the hook, compares exit.
# Leaves the hook's stderr in $tmp/stderr for follow-up assertions.
check() {
  local name="$1" want="$2" cmd="$3" cwd="${4:-}" got
  payload "$cmd" "$cwd" | "$BASH" "$HOOK" >/dev/null 2>"$tmp/stderr"
  got=$?
  if [[ "$got" == "$want" ]]; then
    echo "ok   $name (exit $got)"
    pass=$((pass + 1))
  else
    echo "FAIL $name: expected exit $want, got $got"
    sed 's/^/     | /' "$tmp/stderr"
    fail=$((fail + 1))
  fi
}

# expect_stderr <name> <fixed-string> — the last hook run's stderr mentions it.
expect_stderr() {
  if grep -Fq -- "$2" "$tmp/stderr"; then
    echo "ok   $1"
    pass=$((pass + 1))
  else
    echo "FAIL $1: stderr does not mention '$2'"
    sed 's/^/     | /' "$tmp/stderr"
    fail=$((fail + 1))
  fi
}

# expect_log <name> <fixed-string> — the log named in stderr mentions it.
expect_log() {
  local log
  log="$(sed -n 's/^(full log: \(.*\))$/\1/p' "$tmp/stderr" | head -n 1)"
  if [[ -n "$log" && -f "$log" ]] && grep -Fq -- "$2" "$log"; then
    echo "ok   $1"
    pass=$((pass + 1))
  else
    echo "FAIL $1: log '${log:-<none>}' does not mention '$2'"
    fail=$((fail + 1))
  fi
}

# expect_no_gate <name> — the stand-in gate (`pwd > $gated`) never ran.
expect_no_gate() {
  if [[ ! -e "$gated" ]]; then
    echo "ok   $1"
    pass=$((pass + 1))
  else
    echo "FAIL $1: the gates ran in $(cat "$gated")"
    fail=$((fail + 1))
  fi
}

# expect_gated_in <name> <dir> — the stand-in gate ran in <dir>.
expect_gated_in() {
  if [[ -e "$gated" && "$(cat "$gated")" == "$2" ]]; then
    echo "ok   $1"
    pass=$((pass + 1))
  else
    echo "FAIL $1: the gates ran in $(cat "$gated" 2>/dev/null || echo nowhere), not $2"
    fail=$((fail + 1))
  fi
}

# Ticket case 1: broken worktree, clean main checkout, payload cwd = worktree.
check "1. cwd=broken worktree blocks the commit" 2 "git commit -m x" "$wt"
expect_log "1. log names the worktree" "$wt"

# Ticket case 2: no cwd, the worktree is named with git -C.
check "2. git -C <broken worktree> commit blocks" 2 "git -C $wt commit -m x"

# Ticket case 3: clean worktree passes.
rm -f "$tmp/gates-shell"
check "3. clean worktree passes" 0 "git commit -m x" "$wt_clean"
# T0194 review: gates.sh runs under the hook's own bash, so the /bin/bash
# run of this suite tests gates.sh on bash 3.2 too.
if [[ -f "$tmp/gates-shell" && "$(cat "$tmp/gates-shell")" == "$BASH "* ]]; then
  echo "ok   3. gates.sh runs under the hook's bash ($BASH)"
  pass=$((pass + 1))
else
  echo "FAIL 3. gates.sh ran as '$(cat "$tmp/gates-shell" 2>/dev/null)', not under $BASH"
  fail=$((fail + 1))
fi

# Ticket case 4: a non-commit command exits 0 without running any gate.
FERRISPAD_GATES_CMD=false check "4. non-commit command is not gated" 0 "git status" "$wt"

# A failure in the main checkout no longer blocks a clean worktree's commit.
touch "$main/BROKEN"
check "5. broken main does not block a clean worktree" 0 "git commit -m x" "$wt_clean"

# Fail closed (T0125): no cwd and nothing in the command names a directory.
# The hook refuses the commit and says how to make it; it does not gate the
# main checkout in its place, even a clean one.
rm "$main/BROKEN"
gated="$tmp/gated-in"
rm -f "$gated"
FERRISPAD_GATES_CMD="pwd > $(printf %q "$gated")" \
  check "6. undeterminable target is refused" 2 "git commit -m x"
expect_stderr "6. message asks for git commit as its own command" "as its own command"
expect_no_gate "6. no checkout is gated"

# A leading `cd <dir> &&` wins over the payload cwd.
check "7. cd <broken worktree> && git commit blocks" 2 "cd $wt && git commit -m x" "$main"

# Relative cd / -C resolve against cwd; a subdirectory maps to its toplevel.
check "8. relative cd into a worktree subdir blocks" 2 "cd ../wt-broken/src && git commit -m x" "$main"
check "9. git -C with options before commit blocks" 2 "git -c core.quotepath=off -C $wt commit -am x" "$main"

# A commit in a different repository is not FerrisPad's to gate.
check "10. commit in an unrelated repo is not gated" 0 "git commit -m x" "$other"

# A quoted mention of `git commit` is not a commit.
FERRISPAD_GATES_CMD=false check "11. echo 'git commit' is not gated" 0 "echo 'git commit'" "$wt"

# Multi-line heredoc commit message (the usual Claude Code form).
check "12. heredoc commit message, broken worktree" 2 "git commit -m \"\$(cat <<'EOF'
fix: it's done

Body with \"quotes\".
EOF
)\"" "$wt"

# A bare heredoc whose body has an apostrophe (unbalanced for shlex).
check "13. bare heredoc with apostrophe, broken worktree" 2 "git commit -F - <<'EOF'
it's done
EOF" "$wt"

# Nested commit the parser can't follow: refused, not skipped (T0125).
rm -f "$gated"
FERRISPAD_GATES_CMD="pwd > $(printf %q "$gated")" \
  check "14. bash -c 'git commit' is refused" 2 "bash -c 'cd /somewhere && git commit -m x'" "$wt_clean"
expect_stderr "14. message asks for git commit as its own command" "as its own command"
expect_no_gate "14. no checkout is gated"

# T0125: a heredoc whose body has an apostrophe, then `cd <wt> && git
# commit`, from the main checkout. The commit runs in the worktree: the hook
# gates the worktree (or refuses), never the main checkout.
heredoc_then_commit() {
  printf "cat >> NOTES.md <<'EOF'\nit's a note\nEOF\ncd %s && git commit -m x" "$1"
}
check "16. heredoc, then cd <broken worktree> && git commit blocks" 2 "$(heredoc_then_commit "$wt")" "$main"
rm -f "$gated"
FERRISPAD_GATES_CMD="pwd > $(printf %q "$gated") && test ! -e BROKEN" \
  check "16. heredoc, then cd <clean worktree> && git commit passes" 0 "$(heredoc_then_commit "$wt_clean")" "$main"
expect_gated_in "16. the clean worktree is the one gated" "$wt_clean"

# T0125: a command the parser cannot read at all that contains `git commit`.
rm -f "$gated"
FERRISPAD_GATES_CMD="pwd > $(printf %q "$gated")" \
  check "17. unparseable command with git commit is refused" 2 "echo \"unclosed && git commit -m x" "$wt_clean"
expect_stderr "17. message asks for git commit as its own command" "as its own command"
expect_no_gate "17. no checkout is gated"

# T0125: a directory that is not inside a git checkout.
rm -f "$gated"
FERRISPAD_GATES_CMD="pwd > $(printf %q "$gated")" \
  check "18. cd <not a checkout> && git commit is refused" 2 "cd $tmp && git commit -m x" "$wt_clean"
expect_stderr "18. message names the directory" "$tmp is not inside a git checkout"
expect_no_gate "18. no checkout is gated"

# T0125 review: text that only mentions `git commit` (a quoted argument, a
# heredoc body written to a file, a grep pattern) is not a commit. It passes
# with no gate run, even when the hook would refuse.
not_a_commit() {
  rm -f "$gated"
  FERRISPAD_GATES_CMD="pwd > $(printf %q "$gated")" check "$1" 0 "$2" "$wt_clean"
  expect_no_gate "$1: no checkout is gated"
}
not_a_commit "19. gh --body mentioning git commit" 'gh pr edit 255 --body "Run git commit as its own command."'
not_a_commit "20. heredoc into a file mentioning git commit" "cat > docs/x.md <<'EOF'
Recipe: cd wt && git commit -m x, it's here
EOF"
not_a_commit "21. grep for git commit" 'grep -rn "git commit -m" .claude/'
not_a_commit "22. echo 'git commit is refused'" "echo 'git commit is refused'"
not_a_commit "23. gh --body-file heredoc mentioning git commit" "gh issue create --body-file - <<'EOF'
the hook refuses git commit -m when nested
EOF"

# Commits hidden in another command stay refused.
refused_nested() {
  rm -f "$gated"
  FERRISPAD_GATES_CMD="pwd > $(printf %q "$gated")" check "$1" 2 "$2" "$wt_clean"
  expect_stderr "$1: refused" "as its own command"
  expect_no_gate "$1: no checkout is gated"
}
refused_nested "24. command substitution in quotes" 'echo "$(git commit -m x)"'
refused_nested "25. env git commit" 'env GIT_EDITOR=true git commit -m x'
not_a_commit "28. single-quoted backticks are data" "gh pr edit 1 --body 'see \`git commit\` in the rule'"
refused_nested "29. backticks in double quotes run" 'echo "`git commit -m x`"'
refused_nested "30. python3 -c running git commit" "python3 -c \"import os; os.system('git commit -m x')\""
refused_nested "31. flatpak-spawn --host bash -lc" 'flatpak-spawn --host bash -lc "cd /x && git commit -m x"'
refused_nested "32. a heredoc fed to python3" "python3 - <<'EOF'
import os; os.system('git commit -m x')
EOF"
refused_nested "26. a heredoc fed to bash" "bash <<'EOF'
cd /x && git commit -m x
EOF"

# T0125 review round 2. An unquoted heredoc word expands the body: bash runs
# its $(...) and backticks. A quoted word keeps it literal.
refused_nested "33. \$(git commit) in an unquoted heredoc body" 'cat > /tmp/x <<EOF
$(git commit -m x)
EOF'
refused_nested "34. backticks in an unquoted heredoc body" 'cat > /tmp/x <<EOF
`git commit -m x`
EOF'
not_a_commit "35. \$(git commit) in a quoted heredoc body is data" "cat > /tmp/x <<'EOF'
\$(git commit -m x)
EOF"
# A heredoc that is never closed (here a shift misread as one) swallows the
# lines after it: the command is refused, never skipped.
rm -f "$gated"
FERRISPAD_GATES_CMD="pwd > $(printf %q "$gated")" \
  check "36. an unclosed heredoc is refused" 2 'echo $((x<<y))
cd /tmp
git commit -m x' "$wt_clean"
expect_stderr "36. message says the heredoc is not closed" "a heredoc is not closed"
expect_no_gate "36. no checkout is gated"
# A commit fed to a shell is refused even after a plain one.
refused_nested "37. a plain commit, then one fed to bash" "git commit -m a
bash <<'EOF'
cd /tmp && git commit -m b
EOF"

# A '<<' inside quotes is not a heredoc: the lines after it are still
# commands, so the cd to the clean worktree is followed.
rm -f "$gated"
FERRISPAD_GATES_CMD="pwd > $(printf %q "$gated") && test ! -e BROKEN" \
  check "27. quoted <<EOF is not a heredoc" 0 "echo \"use <<EOF here\"
cd $wt_clean
EOF
git commit -m x" "$wt"
expect_gated_in "27. the clean worktree is the one gated" "$wt_clean"

# T0122: the test step runs on a private display, never on the caller's.
# The caller carries the user's display (from the Flatpak sandbox, the host
# shell has DISPLAY=:0 and WAYLAND_DISPLAY=wayland-0); the stand-in gate
# records the environment it runs in. xvfb-run is replaced by a stand-in
# that sets DISPLAY=:99, as xvfb-run does.
envdump="$tmp/gate-env"
DISPLAY=:0 WAYLAND_DISPLAY=wayland-0 WAYLAND_SOCKET=3 \
  XDG_RUNTIME_DIR=/run/user/4242 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/4242/bus \
  FERRISPAD_GATES_CMD="env > $(printf %q "$envdump") && test ! -e BROKEN" \
  check "15. gates pass in a clean worktree, caller on the user's display" 0 "git commit -m x" "$wt_clean"
# expect_env <name> <regex> <present|absent> — about the recorded environment.
expect_env() {
  local found=absent
  [[ -f "$envdump" ]] && grep -Eq -- "$2" "$envdump" && found=present
  if [[ "$found" == "$3" ]]; then
    echo "ok   $1"
    pass=$((pass + 1))
  else
    echo "FAIL $1: '$2' is $found in the gate's environment"
    [[ -f "$envdump" ]] && grep -E '^(DISPLAY|WAYLAND_|FERRISPAD_REQUIRE|FLTK_BACKEND|XDG_RUNTIME_DIR|DBUS_SESSION)' "$envdump" | sed 's/^/     | /'
    fail=$((fail + 1))
  fi
}
expect_env "15. the gate does not see the caller's DISPLAY" '^DISPLAY=:0$' absent
expect_env "15. the gate does not see WAYLAND_DISPLAY" '^WAYLAND_DISPLAY=' absent
expect_env "15. the gate does not see WAYLAND_SOCKET" '^WAYLAND_SOCKET=' absent
expect_env "15. the gate runs on the private display" '^DISPLAY=:99$' present
expect_env "15. the UI tests are required" '^FERRISPAD_REQUIRE_UI_TESTS=1$' present
# FLTK is built with use-wayland: with FLTK_BACKEND unset it first tries
# wl_display_connect(NULL), which falls back to wayland-0 in
# XDG_RUNTIME_DIR, i.e. the user's compositor (T0122 review).
expect_env "15. FLTK is forced onto X11" '^FLTK_BACKEND=x11$' present
expect_env "15. the gate does not see the caller's XDG_RUNTIME_DIR" '^XDG_RUNTIME_DIR=/run/user/4242$' absent
expect_env "15. the gate has an XDG_RUNTIME_DIR of its own" '^XDG_RUNTIME_DIR=/' present
expect_env "15. the gate does not see the caller's session bus" '^DBUS_SESSION_BUS_ADDRESS=' absent

# T0194: the hook's parse fails (no python3, a crash): a commit is refused,
# never let through. A stand-in python3 that fails comes first on PATH.
mkdir -p "$tmp/badpy"
printf '#!/bin/sh\nexit 1\n' > "$tmp/badpy/python3"
chmod +x "$tmp/badpy/python3"
rm -f "$gated"
PATH="$tmp/badpy:$PATH" FERRISPAD_GATES_CMD="pwd > $(printf %q "$gated")" \
  check "38. a failed parse refuses the commit" 2 "git commit -m x" "$wt_clean"
expect_stderr "38. message says the payload could not be read" "could not read the hook payload"
expect_no_gate "38. no checkout is gated"

# T0194 review: a python3 that prints a line of its own before the parse (a
# wrapper, a sitecustomize warning) and exits 0. That line is no verdict:
# the commit is refused, not let through.
mkdir -p "$tmp/noisypy"
printf '#!/bin/sh\necho "warning: a wrapper speaks first"\nexec %q "$@"\n' "$(command -v python3)" \
  > "$tmp/noisypy/python3"
chmod +x "$tmp/noisypy/python3"
rm -f "$gated"
PATH="$tmp/noisypy:$PATH" FERRISPAD_GATES_CMD="pwd > $(printf %q "$gated")" \
  check "42. an extra line before the verdict refuses the commit" 2 "git commit -m x" "$wt_clean"
expect_stderr "42. message says the payload could not be read" "could not read the hook payload"
expect_no_gate "42. no checkout is gated"

# T0194: on a macOS host, gates.sh runs the gates in a Linux container. A
# stand-in docker records its arguments, then runs the script it was handed
# (the gates.sh mounted at /ferrispad-gates.sh) as the container would, on
# the Linux path, with only the environment docker is told to pass in.
dockerlog="$tmp/docker-args"
cat > "$tmp/fake-docker" <<'SH'
#!/usr/bin/env bash
# Like the container: Linux, and only the environment docker run passes in
# (-e NAME takes the caller's value, -e NAME=VALUE sets it).
[[ "$1" == info ]] && exit "${FAKE_DOCKER_INFO_EXIT:-0}"
if [[ "$1" == rm ]]; then echo "$*" >> "$FAKE_DOCKER_LOG.rm"; exit "${FAKE_DOCKER_RM_EXIT:-0}"; fi
printf '%s\n' "$@" > "$FAKE_DOCKER_LOG"
# FAKE_DOCKER_PIDFILE: a container that runs until it is killed.
if [[ -n "${FAKE_DOCKER_PIDFILE:-}" ]]; then echo $$ > "$FAKE_DOCKER_PIDFILE"; exec sleep 30; fi
self="" last="" envs=(FERRISPAD_GATES_OS=Linux "PATH=$PATH" "HOME=$HOME")
while [[ $# -gt 0 ]]; do
  case "$1" in
    -e) case "$2" in *=*) envs+=("$2") ;; *) envs+=("$2=${!2}") ;; esac; shift ;;
    *:/ferrispad-gates.sh:ro) self="${1%:/ferrispad-gates.sh:ro}" ;;
  esac
  last="$1"
  shift
done
cd "$last" && env -i "${envs[@]}" "$FAKE_DOCKER_BASH" "$self" "$last"
SH
chmod +x "$tmp/fake-docker"
export FAKE_DOCKER_LOG="$dockerlog" FAKE_DOCKER_BASH="$BASH"
rm -f "$gated" "$dockerlog"
FERRISPAD_GATES_OS=Darwin FERRISPAD_GATES_DOCKER="$tmp/fake-docker" \
  FERRISPAD_GATES_CMD="pwd > $(printf %q "$gated") && test ! -e BROKEN" \
  check "39. Darwin: clean worktree passes through the container" 0 "git commit -m x" "$wt_clean"
expect_gated_in "39. Darwin: the clean worktree is the one gated" "$wt_clean"
# expect_arg <name> <line> — the stand-in docker got this exact argument.
expect_arg() {
  if [[ -f "$dockerlog" ]] && grep -Fxq -- "$2" "$dockerlog"; then
    echo "ok   $1"
    pass=$((pass + 1))
  else
    echo "FAIL $1: docker was not given '$2'"
    [[ -f "$dockerlog" ]] && sed 's/^/     | /' "$dockerlog"
    fail=$((fail + 1))
  fi
}
expect_arg "39. Darwin: an arm64 Linux container" "linux/arm64"
expect_arg "39. Darwin: the worktree is mounted at its own path" "$wt_clean:$wt_clean"
expect_arg "39. Darwin: the shared .git dir is mounted read-only" "$main/.git:$main/.git:ro"
expect_arg "39. Darwin: the target dir is the container's own" "CARGO_TARGET_DIR=/ferrispad-target"
expect_arg "39. Darwin: the Nix store is a volume of its image version" "ferrispad-gates-nix-2.36.0:/nix"
wt_key="$(printf '%s' "$wt_clean" | cksum | cut -d' ' -f1)"
expect_arg "39. Darwin: the target volume names the checkout" "ferrispad-gates-target-wt-clean-$wt_key:/ferrispad-target"
expect_arg "39. Darwin: the container is named for the checkout" "ferrispad-gates-wt-clean-$wt_key"
expect_arg "39. Darwin: the image is pinned by digest" \
  "nixos/nix:2.36.0@sha256:746280551ddc1c72177d1a597c05eacac86dfaa18d5d649bf86411278bcd5470"
expect_arg "39. Darwin: the cargo registry is a cached volume" "ferrispad-gates-cargo:/root/.cargo"
FERRISPAD_GATES_OS=Darwin FERRISPAD_GATES_DOCKER="$tmp/fake-docker" \
  check "40. Darwin: broken worktree blocks through the container" 2 "git commit -m x" "$wt"
FAKE_DOCKER_INFO_EXIT=1 FERRISPAD_GATES_OS=Darwin FERRISPAD_GATES_DOCKER="$tmp/fake-docker" \
  check "41. Darwin: Docker not running blocks the commit" 2 "git commit -m x" "$wt_clean"
expect_log "41. the log says to start Docker" "Docker is not running"

# T0194 review: a gates.sh stopped while its container runs (the hook's
# timeout, a Ctrl-C) removes that container by name, and every run first
# removes one a SIGKILL left behind.
gates_sh="$(cd -- "$(dirname -- "$HOOK")/../.." && pwd)/scripts/gates.sh"
pidfile="$tmp/fake-container-pid"
rm -f "$dockerlog" "$dockerlog.rm" "$pidfile"
FERRISPAD_GATES_OS=Darwin FERRISPAD_GATES_DOCKER="$tmp/fake-docker" FAKE_DOCKER_PIDFILE="$pidfile" \
  "$BASH" "$gates_sh" "$wt_clean" >/dev/null 2>&1 &
gp=$!
for _ in $(seq 1 100); do [[ -s "$pidfile" ]] && break; sleep 0.1; done
kill -TERM "$gp"
wait "$gp"
got=$?
[[ -s "$pidfile" ]] && kill "$(cat "$pidfile")" 2>/dev/null
rms="$(grep -c "^rm -f ferrispad-gates-wt-clean-$wt_key\$" "$dockerlog.rm" 2>/dev/null)"
if [[ "$got" == 143 && "$rms" == 2 ]]; then
  echo "ok   43. TERM removes the named container (before the run and on the signal)"
  pass=$((pass + 1))
else
  echo "FAIL 43. TERM: exit $got (want 143), rm -f calls ${rms:-0} (want 2)"
  [[ -f "$dockerlog.rm" ]] && sed 's/^/     | /' "$dockerlog.rm"
  fail=$((fail + 1))
fi

# T0194 review round 2: a `docker rm` that fails in the trap (Docker gone)
# must not change the exit status under set -e: TERM still exits 143.
rm -f "$dockerlog" "$dockerlog.rm" "$pidfile"
FERRISPAD_GATES_OS=Darwin FERRISPAD_GATES_DOCKER="$tmp/fake-docker" FAKE_DOCKER_PIDFILE="$pidfile" \
  FAKE_DOCKER_RM_EXIT=1 "$BASH" "$gates_sh" "$wt_clean" >/dev/null 2>&1 &
gp=$!
for _ in $(seq 1 100); do [[ -s "$pidfile" ]] && break; sleep 0.1; done
kill -TERM "$gp"
wait "$gp"
got=$?
[[ -s "$pidfile" ]] && kill "$(cat "$pidfile")" 2>/dev/null
if [[ "$got" == 143 ]]; then
  echo "ok   44. TERM exits 143 even when docker rm fails"
  pass=$((pass + 1))
else
  echo "FAIL 44. TERM with a failing docker rm: exit $got (want 143)"
  fail=$((fail + 1))
fi

# T0199: a green run stamps the working tree, so git's own pre-commit hook
# (.githooks/) does not run the gates again; a red run stamps nothing.
stamp_tool="$(cd -- "$(dirname -- "$HOOK")/../.." && pwd)/scripts/gates-stamp.sh"
stamp_of() { echo "$(git -C "$1" rev-parse --absolute-git-dir)/ferrispad-gates-ok"; }
rm -f "$(stamp_of "$wt_clean")" "$(stamp_of "$wt")"
check "45. clean worktree passes" 0 "git commit -m x" "$wt_clean"
if [[ "$(cat "$(stamp_of "$wt_clean")" 2>/dev/null)" == "$("$BASH" "$stamp_tool" key "$wt_clean")" ]]; then
  echo "ok   45. a green run stamps the worktree's tree for git's hook"
  pass=$((pass + 1))
else
  echo "FAIL 45. no stamp, or not the tree, after a green run"
  fail=$((fail + 1))
fi
check "46. broken worktree blocks" 2 "git commit -m x" "$wt"
if [[ ! -e "$(stamp_of "$wt")" ]]; then
  echo "ok   46. a red run stamps nothing"
  pass=$((pass + 1))
else
  echo "FAIL 46. a red run left a stamp"
  fail=$((fail + 1))
fi
# T0199 review round 1: a red run on a tree stamped green removes the stamp,
# so git's hook does not skip the gates for it afterwards.
check "47. clean worktree passes" 0 "git commit -m x" "$wt_clean"
FERRISPAD_GATES_CMD=false check "47. the same tree, a failing gate, blocks" 2 "git commit -m x" "$wt_clean"
if [[ ! -e "$(stamp_of "$wt_clean")" ]]; then
  echo "ok   47. a red run removes the earlier green stamp"
  pass=$((pass + 1))
else
  echo "FAIL 47. a red run left the earlier green stamp in place"
  fail=$((fail + 1))
fi

echo
echo "$pass passed, $fail failed"
[[ "$fail" -eq 0 ]]
