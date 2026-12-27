# Scenario: another FerrisPad's tab on the tail of notes.log stays in the
# session when this one, with the whole notes.log, saves it (T0216).
#
# notes.log is open here, from a saved session. The session another window leaves when it quits,
# with the tail of notes.log and no unsaved edits, is written by the
# scenario. Then this FerrisPad is quit (Ctrl+Q), which merges the two, and
# started again. Before: only notes.log opened, the tail's tab was lost.
# After: both open. The log lists the session's tabs after the quit.

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_session-part-steps.sh"

write_session "$whole_entry"

scenario() {
  local i
  shot open
  write_session "$(tail_entry)"
  xdotool key ctrl+q
  for i in $(seq 1 50); do
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.2
  done
  kill -0 "$pid" 2>/dev/null && die "the app did not quit"
  wait "$pid" 2>/dev/null || true
  echo "session after the quit:" >> "$log"
  grep display_name "$session_dir/session.json" >> "$log"

  # Started again as shoot.sh does: from here on it is the run's app.
  (cd "$work/files" && exec env -i "${app_env[@]}" setsid "$bin") >>"$log" 2>&1 &
  pid=$!
  wid=""
  for i in $(seq 1 60); do
    wid=$(xdotool search --all --onlyvisible --pid "$pid" --name 'FerrisPad' 2>/dev/null | head -1 || true)
    [ -n "$wid" ] && break
    sleep 0.5
  done
  [ -n "$wid" ] || die "no FerrisPad window after the restart"
  wait_idle
  focus_main
  shot restarted
}
