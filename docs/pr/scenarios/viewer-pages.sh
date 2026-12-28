# Scenario: the read-only viewer's pages, and the popup that refuses its
# Open (T0214). The fixture is about 3 MB of numbered lines, over the 2 MB
# editable limit, and its first line holds a byte that is not UTF-8: Open
# on page 1 is refused with a message that names the file, whose long name
# wraps. Nothing here should change: the shots are the same before and
# after. The viewer is 900x700: Go to Line's field starts at x 304, Find's
# after the spacer; the page buttons and Open are in the last row.
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 2'
VIEWER_FIXTURE=generated-night-shift-export-from-the-warehouse-scanner-2026-12-16-pages.txt
OPEN_FILES=("$VIEWER_FIXTURE")

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

{
  printf 'caff\xe9\n'
  seq -f 'row %06g: a line of plain text, long enough that some of the rows wrap at the edge of the viewer, others not' 1 27000 \
    | awk 'NR % 3 { print substr($0, 1, 40); next } { print }'
} > "$scenario_dir/fixtures/$VIEWER_FIXTURE"
{ yes 'a line of plain text 0123456789' || true; } | head -c 1200000 >> "$scenario_dir/fixtures/$VIEWER_FIXTURE"

viewer='Read-Only Viewer\)$'

# Shoot the viewer with the pointer off the buttons: one under it is drawn
# lighter, at a moment that varies.
shot_viewer() {
  xdotool mousemove --window "$(window_of "$viewer")" 640 677; sleep 0.3; wait_idle
  shot "$1" "$viewer"
}

scenario() {
  # "View Read-Only", the first button under the message.
  click_in '^File Too Large$' 225 130
  shot_viewer page-1
  click_in "$viewer" 180 677      # Next Page
  shot_viewer page-2
  # Scroll down, then the next page: from its start since T0240.
  xdotool mousemove --window "$(window_of "$viewer")" 400 300
  xdotool click --repeat 8 --delay 60 5; wait_idle
  shot_viewer page-2-scrolled
  click_in "$viewer" 180 677
  shot_viewer page-3-after-scroll
  click_in "$viewer" 60 677       # Prev Page
  click_in "$viewer" 60 677
  shot_viewer page-1-again
  click_in "$viewer" 354 22
  type '20000-20040'
  click_in "$viewer" 452 22       # Go to Line
  shot_viewer lines
  click_in "$viewer" 60 677
  click_in "$viewer" 60 677
  click_in "$viewer" 450 677      # Open: refused, line 1 is not UTF-8
  shot refused '^Error$'
  close '^Error$'
}
