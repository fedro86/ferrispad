# Scenario: Open Lines 199.990-200.000 of a log (T0215). Before: lines
# 1-10000, without a word. After: refused, with a message. Steps:
# _lines-past-end-steps.sh.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_lines-past-end-steps.sh"

scenario() {
  open_lines 199.990 200.000
  shot_result
}
