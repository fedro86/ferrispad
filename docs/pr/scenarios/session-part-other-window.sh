# Scenario: another FerrisPad's tab on the tail of notes.log stays in the
# session when this one, with the whole notes.log, saves it (T0216).
#
# notes.log is open here, from a saved session. The session another window
# leaves when it quits, with the tail of notes.log and no unsaved edits, is
# written by the scenario. Then this FerrisPad is quit (Ctrl+Q), which merges the two, and
# started again. Before: only notes.log opened, the tail's tab was lost.
# After: both open. The log lists the session's tabs after the quit.

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_session-part-steps.sh"

write_session "$whole_entry"

scenario() {
  shot open
  write_session "$(tail_entry)"
  restart_app
  shot restarted
}
