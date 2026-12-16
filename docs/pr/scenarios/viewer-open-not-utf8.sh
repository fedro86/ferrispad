# Scenario: the viewer's Open on a page holding a Latin-1 "é" (T0210).
# Before: the page opened with U+FFFD in place of the byte. After: refused
# as Open Lines refuses such lines (T0208). The viewer's label is in the
# first shot: "Lines 1-a" now ends at the page's last line.
# Steps: _viewer-open-steps.sh.
VIEWER_FIXTURE=generated-viewer-not-utf8.txt
viewer_not_utf8() {
  {
    printf 'Order 4821 from Milano: un caff\xe9, due cornetti\n'
    { yes 'a line of plain text 0123456789' || true; } | head -c 3000000
  } > "$1"
}
VIEWER_FIXTURE_CMD=viewer_not_utf8
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_viewer-open-steps.sh"
