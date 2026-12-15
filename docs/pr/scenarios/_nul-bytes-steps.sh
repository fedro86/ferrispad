# Shared steps of the nul-bytes*.sh scenarios (T0205): open a fixture with
# NUL bytes, type one character, File → Save, then File → Reload to show
# what is on disk. Menu items are clicked at their measured places (File
# menu, 16 px font). The fixture is a copy in the run's own folder
# (shoot.sh): a save on master cuts that copy, never the repository's file.

SETTINGS_EXTRA='"session_restore": "Off"'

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
