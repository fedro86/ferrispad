# Scenario: a restored session shows each tab's saved cursor (T0129).
#
# Before the app starts, this file writes two 50-line files into the run's
# files dir and a saved session into the run's own XDG_DATA_HOME
# (shoot.sh's throwaway dirs): long-a.txt, the first tab, has its cursor at
# the start of line 5; long-b.txt, the second and active tab, at the start
# of line 20 (the last tab, so the shot does not depend on T0128). No file
# is opened on the command line. The status bar must read Ln 20, Col 1,
# then Ln 5, Col 1 after a click on the first tab.
#
# Before T0129, shoot.sh's own focus click landed in the text area and
# moved the cursor to the end of the file before the first shot.
#
#   .claude/skills/new-pr/shoot.sh target/debug/FerrisPad <outdir> \
#       docs/pr/scenarios/session-cursor.sh

SETTINGS_EXTRA='"session_restore": "SavedFiles"'
OPEN_FILES=()

# "line NN\n" is 8 bytes, so line N starts at byte 8 * (N - 1).
for f in long-a.txt long-b.txt; do
  for n in $(seq -w 1 50); do echo "line $n"; done > "$work/files/$f"
done
session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir"
cat > "$session_dir/session.json" <<EOF
{"version": 1, "active_index": 1, "documents": [
  {"file_path": "$work/files/long-a.txt", "display_name": "long-a.txt",
   "cursor_position": 32, "temp_file": null, "was_dirty": false, "group_index": null},
  {"file_path": "$work/files/long-b.txt", "display_name": "long-b.txt",
   "cursor_position": 152, "temp_file": null, "was_dirty": false, "group_index": null}
 ], "last_open_directory": null, "groups": [], "instance_id": null}
EOF

scenario() {
  shot restored
  click 100 47
  shot first-tab
}
