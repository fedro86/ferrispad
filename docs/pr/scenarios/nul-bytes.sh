# Scenario: a file with a NUL byte, as in issue #420 (T0205). Before the
# fix the text stops at "Port: 64839", and File → Save writes that cut
# text to disk: File → Reload then shows it. After it, the whole file
# shows, the NUL as ␀, a toast says why it is protected, Save is refused
# with the reason, and Reload shows the file unchanged.
# Menu items are clicked at their measured places (File menu, 16 px font).
# The fixture is a copy in the run's own folder (shoot.sh): a save on
# master cuts that copy, never the repository's file.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(nul-bytes.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

scenario() {
  # The toast lasts 4 s: shoot as soon as the window is idle.
  wait_idle
  shot opened
  # One typed character at the start of the file.
  click 120 111; key ctrl+Home; type 'x'
  shot edited
  # File → Save (the third item).
  menu File; click 21 112
  if xdotool search --all --onlyvisible --pid "$pid" --name '^Error$' >/dev/null; then
    shot refused '^Error$'
    close '^Error$'
    editor
  fi
  shot after-save
  # File → Reload: what is on disk now.
  menu File; click 28 160
  wait_idle
  shot reloaded
}
