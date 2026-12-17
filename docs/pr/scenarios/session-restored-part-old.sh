# Scenario: a session file from before T0211, whose entry for a tail with
# unsaved edits does not say it was a part (T0211). Before: the tab came
# back as the whole file holding only the tail's lines, so a Save would
# have written them over it. After: the text comes back in an Untitled
# tab, bound to no file; the file is untouched. Steps:
# _session-restored-part-steps.sh, with a 10 MB limit and no part record.

MAX_MB=10
PART_RECORD=no
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_session-restored-part-steps.sh"
