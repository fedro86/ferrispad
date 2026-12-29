# Scenario: the tab that is shown keeps its cursor after a crash (T0253).
#
# Writes a 200-line file into the run's files dir and a saved session that
# opens it at Ln 1 (shoot.sh's throwaway dirs, as tab-cursor.sh does). The
# cursor goes to line 120, one letter is typed, and 31 seconds later a key
# lets the 30 second save run. Then FerrisPad is killed and started again.
# Before T0253 the tab came back at Ln 1, with the typed letter in line 120.
# The log has the cursor_position of the session after the kill.
#
# Shots:
#   place   the cursor at Ln 120, before the save and the kill;
#   back    after the kill and a new start: the same line (before: Ln 1).

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()

for n in $(seq -w 1 200); do echo "line $n"; done > "$work/files/long.txt"
# session_dir and start_app
# shellcheck source=docs/pr/scenarios/_session-part-steps.sh
source "$(dirname "${BASH_SOURCE[0]}")/_session-part-steps.sh"
write_session "{\"file_path\": \"$work/files/long.txt\", \"display_name\": \"long.txt\",
   \"cursor_position\": 0, \"temp_file\": null, \"was_dirty\": false, \"group_index\": null}"

scenario() {
  xdotool key --repeat 119 --delay 15 Down; wait_idle
  type x
  shot place
  sleep 31
  key Right
  kill -9 "$pid"
  wait "$pid" 2>/dev/null || true
  echo "session after the kill:" >> "$log"
  grep cursor_position "$session_dir/session.json" >> "$log"
  start_app
  shot back
}
