# Scenario: latin1-lines.sh, asking for lines 1-10000, whose own bytes hold
# the Latin-1 "é" (T0208): refused, before and after the fix. After it the
# message says why: "the lines asked for are not valid UTF-8".
LATIN1_FIRST=1
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/latin1-lines.sh"
