# Scenario: a second launch with a file while FerrisPad runs (T0134).
#
# The second launch runs like the first: the run's own environment, its
# working directory and a relative path. Before T0134 it opens a window of
# its own; after, it hands notes.txt to the running window and exits. Both
# windows sit at 0,0 (no window manager): the second shot crops the screen
# at the first window, so it shows whichever window is on top there.

SETTINGS_EXTRA=""
OPEN_FILES=(hello.rs)

scenario() {
  shot first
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
    echo "second launch: exited with status $?" >>"$log"
  fi
  wait_idle
  shot second-launch
  # Idle with the endpoint open: the first instance's CPU time over 10 s,
  # in clock ticks (1/100 s), once the forwarded open has settled.
  local t0 t1
  sleep 2
  t0=$(cpu_ticks)
  sleep 10
  t1=$(cpu_ticks)
  echo "idle cpu ticks over 10 s: $((t1 - t0))" >>"$log"
  # A second instance is this scenario's own: stop it before the run ends.
  kill "$second" 2>/dev/null || true
  wait "$second" 2>/dev/null || true
}
