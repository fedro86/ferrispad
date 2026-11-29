# Scenario: Help → About, then its "Third-party licenses" button, which shows
# the notices embedded in the binary (T0133). Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

# The About buttons are measured from their labels: LICENSES_X is the
# center of "Third-party licenses" in the About window.
LICENSES_X=${LICENSES_X:-150}

scenario() {
  # Help → About FerrisPad
  click 280 14; click 316 41
  shot about '^About FerrisPad$'
  click_in '^About FerrisPad$' "$LICENSES_X" 297
  shot licenses '^Third-party licenses$'
  # The end of the notices: the last crate texts and the never-compiled list.
  focus '^Third-party licenses$'
  key ctrl+End
  shot licenses-end '^Third-party licenses$'
  close '^Third-party licenses$'
  close '^About FerrisPad$'
}
