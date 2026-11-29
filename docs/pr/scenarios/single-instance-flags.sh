# Scenario: which later launches go to the running window (T0134).
#
# Each launch runs like the first (the run's environment and working
# directory). The log records whether it exited at once (its files went to
# the running window) or kept running (a window of its own, stopped here).
# The shot shows the first window after them: hello.rs, then notes.txt at
# line 2 from `--line 2 notes.txt`.

SETTINGS_EXTRA=""
OPEN_FILES=(hello.rs)

# Run one later launch; log whether it exited within 10 s, then stop it.
launch() {
  (cd "$work/files" && exec env -i "${app_env[@]}" "$bin" "$@") >>"$log" 2>&1 &
  local p=$! i
  for i in $(seq 1 20); do
    kill -0 "$p" 2>/dev/null || break
    sleep 0.5
  done
  if kill -0 "$p" 2>/dev/null; then
    echo "launch $*: a window of its own" >>"$log"
    kill "$p" 2>/dev/null || true
  else
    wait "$p"
    echo "launch $*: exited with status $? (forwarded)" >>"$log"
  fi
  wait "$p" 2>/dev/null || true
  wait_idle
}

scenario() {
  cp "$fixtures/notes.txt" "$fixtures/todo.md" "$work/files/"
  launch --line 2 notes.txt
  launch --new-window todo.md
  launch --session work todo.md
  shot after-launches
}
