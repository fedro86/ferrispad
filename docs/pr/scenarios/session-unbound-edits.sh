# Scenario: a saved session whose file had unsaved edits, and the file was
# deleted since (T0211). Before: the entry was skipped and the edits were
# lost (the start page). After: the edits are in an Untitled tab, and a
# toast says "The unsaved edits of notes.txt are in Untitled: the file no
# longer exists". The session is written into the run's own
# XDG_DATA_HOME (shoot.sh's throwaway dir), its temp file holding the
# edited text; no notes.txt is created.

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()

session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir"
printf 'Groceries\n- milk\n- bread, the edit that was never saved\n' \
  > "$session_dir/00000000000e0211.tmp"
cat > "$session_dir/session.json" <<JSON
{"version": 1, "active_index": 0, "documents": [
  {"file_path": "$work/files/notes.txt", "display_name": "notes.txt",
   "cursor_position": 0, "temp_file": "00000000000e0211.tmp", "was_dirty": true,
   "group_index": null}
 ], "last_open_directory": null, "groups": [], "instance_id": null}
JSON

scenario() {
  shot restored
}
