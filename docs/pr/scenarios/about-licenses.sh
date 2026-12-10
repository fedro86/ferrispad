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
  # The buttons sit 33 px above the window's bottom edge (297 in the 330 px
  # window before T0162, 313 in the 346 px one after).
  local about_h
  about_h=$(xdotool getwindowgeometry --shell "$(window_of '^About FerrisPad$')" | sed -n 's/^HEIGHT=//p')
  click_in '^About FerrisPad$' "$LICENSES_X" $((about_h - 33))
  # Before T0133 the About dialog has no such button: the click lands on its
  # full-width Close, which closes About, and no viewer opens.
  if xdotool search --all --onlyvisible --pid "$pid" --name '^Third-party licenses$' >/dev/null; then
    shot licenses '^Third-party licenses$'
    # The end of the notices: the never-compiled list.
    focus '^Third-party licenses$'
    key ctrl+End
    shot licenses-end '^Third-party licenses$'
    close '^Third-party licenses$'
  fi
  if xdotool search --all --onlyvisible --pid "$pid" --name '^About FerrisPad$' >/dev/null; then
    close '^About FerrisPad$'
  fi
}
