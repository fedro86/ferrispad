# Scenario: lines 199990-200000 of a log opened, then another program cuts
# the log to 5,000 lines, and the window gets the focus again (T0215).
# Before: the tab is emptied, and keeps its name. After: a message says how
# many lines the file has now, and the tab keeps the lines it had.
# Steps: _lines-past-end-steps.sh; the focus as in reload-over-limit.sh.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_lines-past-end-steps.sh"

scenario() {
  open_lines 199990 200000
  sed -i '5001,$d' "$work/files/generated-app-log.txt"
  key ctrl+f
  wait_idle
  close '^Find'
  editor
  wait_idle
  shot_result
}
