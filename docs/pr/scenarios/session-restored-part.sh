# Scenario: the tail of a large log, with unsaved edits, comes back from
# the session as the tail, and File → Save writes the edit in place
# (T0211).
#
# Before the app starts, this file writes a saved session into the run's
# own XDG_DATA_HOME (shoot.sh's throwaway dir), as FerrisPad writes it at
# quit: the tail of generated-app-log.txt (its last 10,000 lines, as Open
# Tail reads them) with an `x` typed at its start, the unsaved text in the
# session's temp file, and the part's record (its bytes and their
# SHA-256). The editable limit is now 10 MB, so the 4.4 MB file could open
# whole: the user raised it since. Before T0211 the record was not there:
# the tab came back as the whole file holding only the tail's lines, and
# Save wrote them over the file. After, the tab is the tail, and Save
# writes the `x` in place. The run's log says how many lines the file
# has after the Save (200000 before the Save).
#
#   .claude/skills/new-pr/compare.sh docs/pr/scenarios/session-restored-part.sh \
#       ~/Code/personal/ferrispad-wt/uitest-T0211

MAX_MB=10
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_session-restored-part-steps.sh"

scenario() {
  wait_idle
  click 120 111; key ctrl+Home
  shot restored
  # File → Save (the third item, as in _partial-save-steps.sh).
  menu File; click 21 112
  wait_idle
  echo "lines in the file after the Save: $(wc -l < "$log_file")"
  echo "first line of the file: $(head -n 1 "$log_file")"
  echo "line 190001 of the file: $(sed -n 190001p "$log_file")"
  shot saved
}
