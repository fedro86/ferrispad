# Scenario: as session-unbound-edits.sh, with two files whose unsaved edits
# cannot go back to them (T0211): notes.txt and todo.txt, both deleted
# since. Before: both entries were skipped and the edits lost (the start
# page). After: two Untitled tabs with the edits, and one toast for both:
# "The unsaved edits of 2 tabs are in Untitled tabs: their files could not
# take them back". The session is written into the run's own
# XDG_DATA_HOME (shoot.sh's throwaway dir); no file is created.

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()

session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir"
printf 'Groceries\n- milk\n- bread, the edit that was never saved\n' \
  > "$session_dir/00000000000e0211.tmp"
printf 'To do\n- call the plumber, never saved either\n' \
  > "$session_dir/00000000000e0212.tmp"
cat > "$session_dir/session.json" <<JSON
{"version": 1, "active_index": 1, "documents": [
  {"file_path": "$work/files/notes.txt", "display_name": "notes.txt",
   "cursor_position": 0, "temp_file": "00000000000e0211.tmp", "was_dirty": true,
   "group_index": null},
  {"file_path": "$work/files/todo.txt", "display_name": "todo.txt",
   "cursor_position": 0, "temp_file": "00000000000e0212.tmp", "was_dirty": true,
   "group_index": null}
 ], "last_open_directory": null, "groups": [], "instance_id": null}
JSON

scenario() {
  shot restored
}
