# Scenario: session restore reopens on the tab that was active (T0128).
#
# Before the app starts, this file writes a saved session into the run's
# own XDG_DATA_HOME (shoot.sh's throwaway dir): three fixtures, copied into
# the run's files dir, with the first one, notes.txt, active
# (active_index 0). No file is opened on the command line, so the restore
# alone decides the active tab. Before T0128 the last tab, hello.rs, is
# active; after it, notes.txt is.
#
#   .claude/skills/new-pr/compare.sh docs/pr/scenarios/session-active-tab.sh \
#       ~/Code/personal/ferrispad-wt/uitest-T0128

SETTINGS_EXTRA='"session_restore": "SavedFiles"'
OPEN_FILES=()

session_files=(notes.txt todo.md hello.rs)
session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir"
documents=""
for f in "${session_files[@]}"; do
  cp "$(dirname "$scen")/fixtures/$f" "$work/files/"
  documents+="${documents:+,}
    {\"file_path\": \"$work/files/$f\", \"display_name\": \"$f\", \"cursor_position\": 0,
     \"temp_file\": null, \"was_dirty\": false, \"group_index\": null}"
done
cat > "$session_dir/session.json" <<EOF
{"version": 1, "active_index": 0, "documents": [$documents
 ], "last_open_directory": null, "groups": [], "instance_id": null}
EOF

scenario() {
  wait_idle
  shot restored
}
