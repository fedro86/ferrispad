# Scenario: Open Lines 199990-200010 of a log of 200,000 lines (T0215).
# Before: the tab says "(lines 199990-200010)". After: it names the lines it
# holds, "(lines 199990-200000)". Steps: _lines-past-end-steps.sh.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_lines-past-end-steps.sh"

scenario() {
  open_lines 199990 200010
  shot_result
}
