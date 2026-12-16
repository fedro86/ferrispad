# Scenario: the viewer's Open on a page holding a Latin-1 "é" (T0210).
# Before: the page opened with U+FFFD in place of the byte. After: refused
# as Open Lines refuses such lines (T0208). The viewer's label is in the
# first shot: page 1 ends with a newline, and "Lines 1-32769" (a line too
# many) is now "Lines 1-32768".
# Steps: _viewer-open-steps.sh.
VIEWER_FIXTURE=generated-viewer-not-utf8.txt
viewer_not_utf8() {
  {
    # 32 bytes, as every line after it: page 1 ends with a newline, where
    # the label counted one line more before T0210.
    printf 'Order 4821 from Milano: caff\xe9!!\n'
    { yes 'a line of plain text 0123456789' || true; } | head -c 3000000
  } > "$1"
}
VIEWER_FIXTURE_CMD=viewer_not_utf8
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_viewer-open-steps.sh"
