# Scenario: the viewer's Open on a file of one 3 MB line (T0210). Before:
# the first 1 MiB of the line opened, cut. After: the whole line is over
# the 2 MB the editor takes, so Open refuses it before reading it and
# says to use Open Lines with a smaller range.
# Steps: _viewer-open-steps.sh.
VIEWER_FIXTURE=generated-viewer-one-line.txt
viewer_one_line() {
  # `|| true`: head closing the pipe ends yes and tr with SIGPIPE.
  { { yes 'abcdefghij' | tr -d '\n' || true; } | head -c 3000000; echo; } > "$1"
}
VIEWER_FIXTURE_CMD=viewer_one_line
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_viewer-open-steps.sh"
