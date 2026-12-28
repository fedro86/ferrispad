# Scenario: the read-only viewer's Go to Line in a log whose lines wrap to
# several rows with long words (T0240), where FLTK only estimates the
# number of a row. Before: the start of the page. After: line 1713 is the
# first in view, the file's last line is fully in view, and Prev Page shows
# the whole end of the page before.
# Steps and helpers: viewer-go-to-line.sh.

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/viewer-go-to-line.sh"

VIEWER_FIXTURE=generated-viewer-long-lines.txt
OPEN_FILES=("$VIEWER_FIXTURE")
awk 'BEGIN { for (n = 1; n <= 8000; n++) {
  s = "{\"id\":" n
  for (i = 0; length(s) < 300; i++) s = s ",\"" substr("request_identifier_with_a_long_name_0123456789abcdef", 1, 20 + (n * 7 + i * 13) % 31) "\": " n * i
  print s "}" } }' > "$scenario_dir/fixtures/$VIEWER_FIXTURE"

scenario() {
  # "View Read-Only", the first button under the message.
  click_in '^File Too Large$' 225 130
  go_to '1713'
  shot_viewer long-lines
  go_to '8000'
  shot_viewer last-line
  click_in "$viewer" 60 677       # Prev Page
  shot_viewer page-end
}
