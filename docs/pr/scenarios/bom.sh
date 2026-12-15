# Scenario: a UTF-8 file with a byte order mark, as Windows PowerShell
# writes it (T0206). The BOM is zero-width: look at the status bar's
# column at the end of line 1, which on master counts the BOM as a
# character. Then one character typed at the start, File → Save and
# File → Reload: on master the character went in front of the BOM.
# Steps as in _nul-bytes-steps.sh, with the End key before each shot.

OPEN_FILES=(bom.txt)
SETTINGS_EXTRA='"session_restore": "Off"'

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

scenario() {
  wait_idle
  click 120 111; key ctrl+Home; key End
  shot opened
  key ctrl+Home; type 'x'; key End
  shot edited
  # File → Save (the third item).
  menu File; click 21 112
  # File → Reload: what is on disk now.
  menu File; click 28 160
  wait_idle
  click 120 111; key ctrl+Home; key End
  shot reloaded
}
