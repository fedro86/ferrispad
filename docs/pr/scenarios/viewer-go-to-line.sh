# Scenario: the read-only viewer's Go to Line and page turns after a scroll
# (T0240). The fixture is about 2.5 MB of numbered lines, over the 2 MB
# editable limit. Before: the row scrolled to stays, so the range opens
# below its first line, and one line shows the start of its page. After:
# the line asked for is the first in view, Next Page shows the page's start
# and Prev Page the end of the page before. The
# viewer is 900x700: the Go to Line field is 100 px wide from x 304, its
# button after it; the page buttons are in the last row.
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 2'
VIEWER_FIXTURE=generated-viewer-go-to-line.txt
OPEN_FILES=("$VIEWER_FIXTURE")

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

seq -f 'row %06g: a line of plain text, long enough that some of the rows wrap at the edge of the viewer, others not' 1 40000 \
  | awk 'NR % 3 { print substr($0, 1, 40); next } { print }' > "$scenario_dir/fixtures/$VIEWER_FIXTURE"

viewer='Read-Only Viewer\)$'

# Eight wheel notches down over the text.
scroll_down() {
  xdotool mousemove --window "$(window_of "$viewer")" 400 300
  xdotool click --repeat 8 --delay 60 5; wait_idle
}
# Shoot with the pointer off the buttons, which draw lighter under it.
shot_viewer() {
  xdotool mousemove --window "$(window_of "$viewer")" 640 677; sleep 0.3; wait_idle
  shot "$1" "$viewer"
}
go_to() {
  click_in "$viewer" 354 22
  key End
  xdotool key --repeat 12 --delay 30 BackSpace; wait_idle   # the old value
  type "$1"
  click_in "$viewer" 452 22
}

scenario() {
  # "View Read-Only", the first button under the message.
  click_in '^File Too Large$' 225 130
  scroll_down
  go_to '20000-20040'
  shot_viewer range
  go_to '20000'
  shot_viewer one-line
  click_in "$viewer" 60 677       # Prev Page
  scroll_down
  click_in "$viewer" 180 677      # Next Page
  shot_viewer next-page
  scroll_down
  click_in "$viewer" 60 677       # Prev Page
  shot_viewer prev-page
}
