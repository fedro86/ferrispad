# Scenario: a file with a NUL byte, a real U+FFFD and a real U+00A4
# (T0205). No placeholder is safe: the toast says FerrisPad will not save
# it, Save is refused with the reason, and Reload shows the file
# unchanged. Before the fix the text stops at the NUL.
# Steps: _nul-bytes-steps.sh.

OPEN_FILES=(nul-bytes-unsafe.txt)
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_nul-bytes-steps.sh"
