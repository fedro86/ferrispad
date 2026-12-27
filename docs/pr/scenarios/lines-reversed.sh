# Scenario: Open Lines 10-5 of a log (T0215). Before: an empty tab named
# "(lines 10-5)". After: refused, with the reason. Steps:
# _lines-past-end-steps.sh.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_lines-past-end-steps.sh"

scenario() {
  open_lines 10 5
  shot_result
}
