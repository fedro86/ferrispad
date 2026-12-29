# Scenario: Find in the read-only viewer (T0244). The fixture is about
# 2.6 MB, over the 2 MB editable limit: 40000 Latin-1 rows with an accented
# letter each, then log lines that wrap to several rows. Before: the text
# stops at an earlier row than the one searched for, and in the log lines
# the match can be out of view. After: the match is in view each time.
# Steps and helpers: viewer-go-to-line.sh.

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/viewer-go-to-line.sh"

VIEWER_FIXTURE=generated-viewer-find-not-utf8.txt
OPEN_FILES=("$VIEWER_FIXTURE")
LC_ALL=C awk 'BEGIN {
  for (n = 1; n <= 40000; n++) print "caf\351 row " n
  for (n = 1; n <= 6500; n++) {
    s = "{\"id\":" n
    for (i = 0; length(s) < 300; i++) s = s ",\"" substr("request_identifier_with_a_long_name_0123456789abcdef", 1, 20 + (n * 7 + i * 13) % 31) "\": " n * i
    print s "}" } }' > "$scenario_dir/fixtures/$VIEWER_FIXTURE"

# Type the text to search for: the Find field is before its three buttons,
# Find, previous and next, at the right end of the toolbar.
search_for() {
  click_in "$viewer" 680 22
  key End
  xdotool key --repeat 12 --delay 30 BackSpace; wait_idle   # the old text
  type "$1"
}

scenario() {
  # "View Read-Only", the first button under the message.
  click_in '^File Too Large$' 225 130
  search_for 'row 20000'
  click_in "$viewer" 789 22       # Find
  shot_viewer find
  search_for 'row 9000'
  click_in "$viewer" 842 22       # Find previous
  shot_viewer find-previous
  search_for '"id":5000,'
  click_in "$viewer" 878 22       # Find next
  shot_viewer long-lines
}
