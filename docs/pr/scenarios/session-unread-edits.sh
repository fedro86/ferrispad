# Scenario: a saved session whose file has unsaved edits that cannot be
# read back (their temp file is no longer UTF-8), T0213. Before: the file
# opened without them and nothing said so. After: a toast says "The unsaved
# edits of notes.txt could not be read back: they are kept in the session
# folder". The session is written into the run's own XDG_DATA_HOME
# (shoot.sh's throwaway dir).

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()

session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir" "$work/files"
printf 'Groceries\n- milk\n' > "$work/files/notes.txt"
printf 'Groceries\n- milk\n- bread \xff\n' > "$session_dir/00000000000e0213.tmp"
cat > "$session_dir/session.json" <<JSON
{"version": 1, "active_index": 0, "documents": [
  {"file_path": "$work/files/notes.txt", "display_name": "notes.txt",
   "cursor_position": 0, "temp_file": "00000000000e0213.tmp", "was_dirty": true,
   "group_index": null}
 ], "last_open_directory": null, "groups": [], "instance_id": null}
JSON

scenario() {
  shot restored
}
