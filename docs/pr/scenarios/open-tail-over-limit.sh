# Scenario: Open Tail on a file whose last 10,000 lines are more than the
# 1 MB FerrisPad edits at once (T0211). Before: the 1.8 MB tail opened.
# After: "The last 10000 lines of 'generated-long-lines.log' hold more than
# the 1.0 MB FerrisPad edits at once, so they were not opened." Steps:
# _part-over-limit-steps.sh.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_part-over-limit-steps.sh"

scenario() {
  # The File Too Large dialog (450x298): "Open Tail" at y 169-199.
  click_in '^File Too Large$' 225 184
  wait_idle
  shot_refused
}
