# Scenario: "Open files in the running window" switched in Settings, with
# no restart, both ways (T0135).
#
# A later launch runs like the first (the run's environment, stdin not a
# terminal). The log records, after each Settings save, how many sockets
# the run's XDG_RUNTIME_DIR holds and whether the launch was forwarded.
# Coordinates: the Settings dialog at font 16 (settings.sh).

SETTINGS_EXTRA=""
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

sockets() { find "$XDG_RUNTIME_DIR" -type s 2>/dev/null | wc -l; }

# Launch with file $1; log forwarded or a window of its own, then stop it.
later_launch() {
  (cd "$work/files" && exec env -i "${app_env[@]}" "$bin" "$1") >>"$log" 2>&1 &
  local p=$! i
  for i in $(seq 1 20); do
    kill -0 "$p" 2>/dev/null || break
    sleep 0.5
  done
  if kill -0 "$p" 2>/dev/null; then
    echo "launch $1: a window of its own" >>"$log"
    kill "$p" 2>/dev/null || true
  else
    wait "$p"
    echo "launch $1: exited with status $? (forwarded)" >>"$log"
  fi
  wait "$p" 2>/dev/null || true
  wait_idle
}

# File → Settings…, tick or untick "Open files in the running window",
# Save.
toggle_setting() {
  editor; menu File; click 40 328
  click_in '^Settings$' 340 307
  click_in '^Settings$' 475 592
  wait_idle
}

scenario() {
  cp "$fixtures/notes.txt" "$fixtures/todo.md" "$work/files/"
  echo "on at startup: sockets $(sockets)" >>"$log"
  later_launch notes.txt
  toggle_setting
  echo "after Save with the option off: sockets $(sockets)" >>"$log"
  later_launch todo.md
  toggle_setting
  echo "after Save with the option on: sockets $(sockets)" >>"$log"
  later_launch todo.md
  shot after-toggles
}
