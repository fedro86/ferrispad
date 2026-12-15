# Scenario: a file with a NUL byte and a real U+FFFD (T0205). The NUL is
# shown as ¤ instead, so both come back as they were: Save writes the NUL
# byte and keeps the real �, and Reload shows it so. Before the fix the
# text stops at the NUL.
# Steps: _nul-bytes-steps.sh.

OPEN_FILES=(nul-bytes-alt.txt)
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_nul-bytes-steps.sh"
