# Scenario: the file of an open tab is replaced by a FIFO, then one
# character is typed, and File → Save (T0213). Before: the window froze
# until another program read the FIFO. After: the save is refused with a
# message. On a build from before the fix this scenario times out.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(notes.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

scenario() {
  local file=$work/files/notes.txt
  click 120 111; key ctrl+Home; type 'x'
  rm "$file"; mkfifo "$file"
  # File → Save (the third item).
  menu File; click 21 112
  wait_idle
  shot refused-fifo '^Error$'
}
