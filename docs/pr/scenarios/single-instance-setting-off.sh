# Scenario: "Open files in the running window" off (T0135).
#
# The same second launch as single-instance.sh, with the setting off in
# the run's settings.json: the first instance does not listen, and the
# second launch keeps a window of its own. The log says which.

SETTINGS_EXTRA='"open_in_running_window": false'
OPEN_FILES=(hello.rs)

scenario() {
  cp "$fixtures/notes.txt" "$work/files/"
  (cd "$work/files" && exec env -i "${app_env[@]}" "$bin" notes.txt) >>"$log" 2>&1 &
  local second=$! i
  for i in $(seq 1 20); do
    kill -0 "$second" 2>/dev/null || break
    sleep 0.5
  done
  if kill -0 "$second" 2>/dev/null; then
    echo "second launch: still running after 10 s (a window of its own)" >>"$log"
  else
    wait "$second"
    echo "second launch: exited with status $? (forwarded)" >>"$log"
  fi
  echo "listening sockets: $(find "$XDG_RUNTIME_DIR" -type s 2>/dev/null | wc -l)" >>"$log"
  wait_idle
  shot second-launch
  kill "$second" 2>/dev/null || true
  wait "$second" 2>/dev/null || true
}
