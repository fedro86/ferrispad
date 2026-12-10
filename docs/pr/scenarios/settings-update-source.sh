# Scenario: the Settings dialog with the pre-release channel saved (T0161).
#
# Shot on throwaway builds whose current_update_source() returns Flatpak or
# MicrosoftStore: there both update boxes are greyed and, since T0161,
# unchecked whatever is saved. "Include pre-releases" shows the change:
# saved on, it was ticked before. shoot.sh keeps "auto_check_updates"
# false (no network), so "Auto-check for updates" is empty either way;
# tests/settings_dialog_update_source.rs covers it saved on.

SETTINGS_EXTRA='"update_channel": "Beta"'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

scenario() {
  # File → Settings…, as in settings.sh.
  editor; menu File; click 40 328
  shot settings '^Settings$'; close '^Settings$'
}
