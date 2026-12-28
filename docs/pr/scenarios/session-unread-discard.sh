# Scenario: as session-unread-edits.sh, then the tab is closed (T0213): it
# asks whether to discard the edits that could not be read back. First
# Enter, which is Keep Edits, on a second tab for the same purpose: the
# edits of an untitled tab, which come back as an empty tab. Then Discard
# Edits on notes.txt. The temp files left after each are in the log.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/session-unread-edits.sh"
scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

printf 'never saved \xff\n' > "$session_dir/00000000000e0214.tmp"
cat > "$session_dir/session.json" <<JSON
{"version": 1, "active_index": 1, "documents": [
  {"file_path": "$work/files/notes.txt", "display_name": "notes.txt",
   "cursor_position": 0, "temp_file": "00000000000e0213.tmp", "was_dirty": true,
   "group_index": null},
  {"file_path": null, "display_name": "Untitled",
   "cursor_position": 0, "temp_file": "00000000000e0214.tmp", "was_dirty": true,
   "group_index": null}
 ], "last_open_directory": null, "groups": [], "instance_id": null}
JSON

left() { echo "$1: $(cd "$session_dir" && echo *.tmp)" >> "$log"; }

scenario() {
  shot restored-two
  key ctrl+w
  shot untitled-question '^Unsaved Edits$'
  focus '^Unsaved Edits$'; key Return
  editor
  left "after Enter (Keep Edits)"
  key ctrl+w
  shot discard-question '^Unsaved Edits$'
  # Discard Edits is the rightmost button, 30 px from the bottom.
  local WIDTH HEIGHT
  eval "$(xdotool getwindowgeometry --shell "$(window_of '^Unsaved Edits$')" | grep -E '^(WIDTH|HEIGHT)=')"
  click_in '^Unsaved Edits$' $((WIDTH - 57)) $((HEIGHT - 30))
  left "after Discard Edits"
  shot closed
}
