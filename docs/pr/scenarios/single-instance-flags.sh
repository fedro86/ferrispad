# Scenario: which later launches go to the running window (T0134).
#
# Each launch runs like the first (the run's environment and working
# directory). The log records whether it exited at once (its files went to
# the running window) or kept running (a window of its own, stopped here).
# The shot shows the first window after them: hello.rs, then notes.txt at
# line 2 from `--line 2 notes.txt`. A launch from a terminal keeps its own
# window (it may be a program's $EDITOR, waiting for it to close).

SETTINGS_EXTRA=""
OPEN_FILES=(hello.rs)

# Run one later launch; log whether it exited within 10 s, then stop it.
# Its stdin is not a terminal (a background job), as from a file manager.
launch() {
  (cd "$work/files" && exec env -i "${app_env[@]}" "$bin" "$@") >>"$log" 2>&1 &
  watch_launch "$!" "$*"
}

# The same from a terminal: `script` gives the launch a pseudo-terminal as
# stdin, as a shell or `git commit` running $EDITOR would (T0134 review).
launch_in_terminal() {
  local cmd
  cmd=$(printf '%q ' cd "$work/files")"&& "$(printf '%q ' exec env -i "${app_env[@]}" "$bin" "$@")
  script -qe -c "$cmd" /dev/null >>"$log" 2>&1 &
  watch_launch "$!" "(terminal) $*"
}

# Log whether launch $1 (described by $2) exited within 10 s, then stop it.
watch_launch() {
  local p=$1 what=$2 i
  for i in $(seq 1 20); do
    kill -0 "$p" 2>/dev/null || break
    sleep 0.5
  done
  if kill -0 "$p" 2>/dev/null; then
    echo "launch $what: a window of its own" >>"$log"
    local child
    for child in $(pgrep -P "$p"); do
      echo "  pid $child: stdin $(readlink "/proc/$child/fd/0"), windows: $(xdotool search --all --onlyvisible --pid "$child" --name FerrisPad 2>/dev/null | wc -l)" >>"$log"
    done
    pkill -P "$p" 2>/dev/null || true
    kill "$p" 2>/dev/null || true
  else
    wait "$p"
    echo "launch $what: exited with status $? (forwarded)" >>"$log"
  fi
  wait "$p" 2>/dev/null || true
  wait_idle
}

scenario() {
  cp "$fixtures/notes.txt" "$fixtures/todo.md" "$work/files/"
  launch --line 2 notes.txt
  launch --new-window todo.md
  launch --session work todo.md
  launch_in_terminal todo.md
  shot after-launches
}
