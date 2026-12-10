# Scenario: the Settings dialog with "Auto-check for updates" and the
# pre-release channel saved on (T0161), for the Flatpak and Store states.
#
# ONLY for throwaway builds whose current_update_source() returns Flatpak or
# MicrosoftStore (named *-Flatpak or *-MicrosoftStore). Their start-up
# update check never runs (main.rs checks only with UpdateSource::BuiltIn),
# so saving auto-check on makes no network request. Any other binary would
# check GitHub at start-up, so this scenario refuses it.
#
# How the value gets in: shoot.sh writes "auto_check_updates": false, and
# SETTINGS_EXTRA repeats the key. The settings parser rejects the
# duplicate, and its per-key fallback (T0100) keeps the last value, true.
# The run log's "settings:" line shows the file as written.

case "$(basename "$bin")" in
  *-Flatpak|*-MicrosoftStore) ;;
  *) echo "settings-update-source-auto-on.sh: only for forced Flatpak/Store builds, not $bin" >&2
     exit 2 ;;
esac

SETTINGS_EXTRA='"auto_check_updates": true, "update_channel": "Beta"'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

scenario() {
  # File → Settings…, as in settings.sh.
  editor; menu File; click 40 328
  shot settings '^Settings$'; close '^Settings$'
}
