# Scenario: as session-unread-edits.sh, with a second file, todo.txt, that
# was deleted since: its unsaved edits come back in an Untitled tab
# (T0211), those of notes.txt cannot be read (T0213). After: one toast for
# both, the longest one a restore shows.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/session-unread-edits.sh"

printf 'To do\n- call the plumber, never saved\n' > "$session_dir/00000000000e0214.tmp"
cat > "$session_dir/session.json" <<JSON
{"version": 1, "active_index": 1, "documents": [
  {"file_path": "$work/files/notes.txt", "display_name": "notes.txt",
   "cursor_position": 0, "temp_file": "00000000000e0213.tmp", "was_dirty": true,
   "group_index": null},
  {"file_path": "$work/files/todo.txt", "display_name": "todo.txt",
   "cursor_position": 0, "temp_file": "00000000000e0214.tmp", "was_dirty": true,
   "group_index": null}
 ], "last_open_directory": null, "groups": [], "instance_id": null}
JSON
