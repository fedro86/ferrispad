# Scenario: Open Lines 900000-900010 of a log of 200,000 lines (T0215).
# Before: an empty tab named after lines that do not exist. After: refused,
# with the file's line count. Steps: _lines-past-end-steps.sh.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_lines-past-end-steps.sh"

scenario() {
  open_lines 900000 900010
  shot_result
}
