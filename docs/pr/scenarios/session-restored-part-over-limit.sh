# Scenario: the tail of a large log, with unsaved edits, comes back from
# the session while the file is still too large to edit whole (T0211).
# Before: the entry was skipped ("exceeds size limit", on stderr only) and
# the edits were lost: an empty Untitled tab. After: the tail with its
# edit. Steps: _session-restored-part-steps.sh, with a 1 MB limit.

MAX_MB=1
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_session-restored-part-steps.sh"
