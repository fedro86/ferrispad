# Scenario: a tab keeps its place when a new tab opens (T0239).
#
# Writes a 200-line file into the run's files dir and a saved session that
# opens it at Ln 1 (shoot.sh's throwaway dirs, as session-cursor.sh does).
# The cursor goes to line 120, Ctrl+T opens a new tab, a click goes back to
# the first one. Before T0239 it came back at Ln 1, Col 1, scrolled to the
# top.
#
# Shots:
#   place   the cursor at Ln 120, Col 5, before Ctrl+T;
#   back    the first tab again: the same place (before: the top).

SETTINGS_EXTRA='"session_restore": "SavedFiles"'
OPEN_FILES=()

for n in $(seq -w 1 200); do echo "line $n"; done > "$work/files/long.txt"
session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir"
cat > "$session_dir/session.json" <<JSON
{"version": 1, "active_index": 0, "documents": [
  {"file_path": "$work/files/long.txt", "display_name": "long.txt",
   "cursor_position": 0, "temp_file": null, "was_dirty": false, "group_index": null}
 ], "last_open_directory": null, "groups": [], "instance_id": null}
JSON

scenario() {
  xdotool key --repeat 119 --delay 15 Down; wait_idle
  key Right Right Right Right
  shot place
  key ctrl+t
  click 60 47
  shot back
}
