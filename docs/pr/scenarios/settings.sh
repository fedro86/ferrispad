# Scenario: the Settings dialog (T0135).
#
# File → Settings…, the whole dialog. T0135 adds "Open files in the
# running window" under Session Restore. Run it at --font 18 too: the
# larger font is the one that catches a clipped row.

SETTINGS_EXTRA=""
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

scenario() {
  # File → Settings…, the item above Quit (no shortcut, and the menu
  # takes no arrow keys here): a click at its place in the open menu.
  editor; menu File; click 40 328
  shot settings '^Settings$'; close '^Settings$'
}
