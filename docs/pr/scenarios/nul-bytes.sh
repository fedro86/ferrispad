# Scenario: a file with a NUL byte, as in issue #420 (T0205). Before the
# fix the text stops at "Port: 64839", and File → Save writes that cut
# text to disk: File → Reload then shows it. After it, the whole file
# shows, the NUL as �, a toast says the NUL bytes are kept, Save writes
# the edit with the NUL byte in place, and Reload shows it so.
# Steps: _nul-bytes-steps.sh.

OPEN_FILES=(nul-bytes.txt)
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_nul-bytes-steps.sh"
