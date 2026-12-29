# Scenario: a saved session with unsaved edits of notes.txt, which another
# program changed while FerrisPad was closed (T0236): the edits come back,
# and File → Save. Before: the save replaced the changed file without a
# word. After: it asks first; Enter is Cancel. The file after that is in the
# log. The session is written into the run's own XDG_DATA_HOME (shoot.sh's
# throwaway dir), with the state of the file the edits were made on, as
# FerrisPad records it.

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

session_dir=$XDG_DATA_HOME/ferrispad/session/default
file=$work/files/notes.txt
mkdir -p "$session_dir" "$work/files"
printf 'Groceries\n- milk\n' > "$file"
size=$(stat -c %s "$file")
sha=$(sha256sum "$file" | cut -c1-64 | sed 's/../0x& /g')
# shellcheck disable=SC2086  # one word a byte
sha=$(printf '%d,' $sha)
printf 'Groceries\n- milk\n- bread\n' > "$session_dir/00000000000e0236.tmp"
cat > "$session_dir/session.json" <<JSON
{"version": 1, "active_index": 0, "documents": [
  {"file_path": "$file", "display_name": "notes.txt",
   "cursor_position": 0, "temp_file": "00000000000e0236.tmp", "was_dirty": true,
   "group_index": null,
   "disk": {"File": {"size": $size, "mtime": 0, "sha256": [${sha%,}]}}}
 ], "last_open_directory": null, "groups": [], "instance_id": null}
JSON
printf 'Groceries\n- milk\n- eggs, added elsewhere\n' > "$file"

scenario() {
  shot restored
  menu File; click 21 112
  wait_idle
  if xdotool search --all --onlyvisible --pid "$pid" --name '^File Changed on Disk$' >/dev/null; then
    shot save-question '^File Changed on Disk$'
    focus '^File Changed on Disk$'; key Return
    editor
  fi
  shot after-save
  echo "the file after File > Save: $(tr '\n' '|' < "$file")" >> "$log"
}
