# Scenario: Open Lines 1-10000 (the dialog's default range) on a file whose
# lines 1-10000 are more than the 1 MB FerrisPad edits at once (T0211).
# Before: the 1.8 MB range opened. After: "Lines 1-10000 of
# 'generated-long-lines.log' hold more than the 1.0 MB FerrisPad edits at
# once, so they were not opened." Steps: _part-over-limit-steps.sh.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_part-over-limit-steps.sh"

scenario() {
  # The File Too Large dialog (450x298): "Open Lines:" at y 209-239.
  click_in '^File Too Large$' 50 224
  wait_idle
  shot_refused
}
