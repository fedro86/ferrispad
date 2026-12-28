# Scenario: a file open in a tab changes on disk and can no longer be read
# (its permissions are taken away), then the window gets the focus three
# times (T0213). The first focus reloads the tab and shows the error.
# Before: every later focus showed it again. After: once per change on
# disk. How many of the three showed it is in the log, and `third-focus`
# is the whole screen after the last one.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(notes.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

scenario() {
  local file=$work/files/notes.txt shown=0 n
  echo 'one more line' >> "$file"
  chmod 000 "$file"
  key ctrl+f
  close '^Find'
  editor
  wait_idle
  for n in 1 2 3; do
    [ "$n" != 3 ] || shot_screen third-focus
    if xdotool search --all --onlyvisible --pid "$pid" --name '^Error$' >/dev/null; then
      shown=$((shown + 1))
      # Closing it gives the main window the focus: the next one.
      close '^Error$'
      editor
    else
      key ctrl+f
      close '^Find'
      editor
    fi
    wait_idle
  done
  echo "the error was shown at $shown of 3 focuses" >> "$log"
}
