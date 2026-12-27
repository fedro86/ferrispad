# Scenario: a small file open in a tab, then another program makes it
# larger than the 1 MB FerrisPad edits at once, and the window gets the
# focus again (T0213): the Reload is refused and the tab keeps its text.
# Then one character is typed, and File → Save. Before: the save replaced
# the grown file with the tab's old text without a word. After: it asks
# first ("File Changed on Disk"), and Enter is Cancel. The size of the file
# after that is in the log. The file is the run's own copy (shoot.sh).

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 1'
OPEN_FILES=(notes.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

scenario() {
  local file=$work/files/notes.txt
  { yes 'a line another program wrote' || true; } | head -c 1200000 >> "$file"
  key ctrl+f
  close '^Find'
  editor
  wait_idle
  shot refused '^Error$'
  close '^Error$'
  editor
  click 120 111; key ctrl+Home; type 'x'
  # File → Save (the third item).
  menu File; click 21 112
  wait_idle
  if xdotool search --all --onlyvisible --pid "$pid" --name '^File Changed on Disk$' >/dev/null; then
    shot save-question '^File Changed on Disk$'
    focus '^File Changed on Disk$'; key Return
    editor
  fi
  shot after-save
  echo "notes.txt after File > Save: $(stat -c %s "$file") bytes" >> "$log"
}
