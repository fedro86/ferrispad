# Scenario: an edit typed and undone does not multiply its tab (T0216).
#
# notes.log and its tail are open, from a saved session. A letter is typed
# in the tail and undone, and FerrisPad is quit (Ctrl+Q) and started again
# three times. Before: one more tail at every start. After: always two
# tabs. The log lists the session's tabs after each quit.

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_session-part-steps.sh"

write_session "$(tail_entry)" "$whole_entry"

scenario() {
  xdotool type x
  sleep 0.5
  shot typed
  xdotool key ctrl+z
  sleep 0.5
  shot undone
  restart_app
  restart_app
  restart_app
  shot third-start
}
