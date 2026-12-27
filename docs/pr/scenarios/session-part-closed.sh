# Scenario: a restored tail that the user closes stays closed (T0216).
#
# The saved session, written into the run's own XDG_DATA_HOME, has
# notes.log whole and its last two lines with unsaved edits. The tail's tab
# is closed (Ctrl+W, then Discard), FerrisPad is quit (Ctrl+Q) and started
# again. Before: the closed tail came back, edits included. After: only
# notes.log opens. The log lists the session's tabs after the quit.

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"
# shellcheck source=/dev/null
source "$scenario_dir/_session-part-steps.sh"

write_part_session 1

scenario() {
  shot restored
  key ctrl+w
  if [ -n "$(xdotool search --all --onlyvisible --pid "$pid" --name '^Unsaved Changes$')" ]; then
    shot question '^Unsaved Changes$'
    click_in '^Unsaved Changes$' 240 90
  fi
  editor
  shot closed
  restart
  shot restarted
}
