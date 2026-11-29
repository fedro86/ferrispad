# Scenario: tabs off, unsaved text, then File → New (Ctrl+N) (T0138). After
# the fix the "Unsaved Changes" prompt comes up; Cancel keeps the text.
# Before it, the text vanished at once. Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"tabs_enabled": false, "session_restore": "Off"'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

scenario() {
  # Type at the start of the first line of hello.rs.
  click 120 60; key ctrl+Home; type '// unsaved edit'; key Return
  shot edited
  key ctrl+n
  shot_screen after-new
  if xdotool search --all --onlyvisible --pid "$pid" --name '^Unsaved Changes$' >/dev/null; then
    shot prompt '^Unsaved Changes$'
    close '^Unsaved Changes$'
    editor
    shot after-cancel
  fi
}
