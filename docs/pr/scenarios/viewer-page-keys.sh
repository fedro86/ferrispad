# Scenario: the page keys in the read-only viewer (T0245). The fixture is
# about 2.5 MB of numbered lines, three pages, over the 2 MB editable limit.
# The text has the focus. Before: the keys stay inside the page. After:
# Ctrl+End shows the file's last line, Page Up at the start of page 2 the
# end of page 1, and Page Down there the start of page 2; and a digit typed
# in the text is in the Go to Page field. The last shot is
# the Next Page button's tooltip, a crop of the whole screen.
# Steps and helpers: viewer-go-to-line.sh.

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/viewer-go-to-line.sh"

scenario() {
  # "View Read-Only", the first button under the message.
  click_in '^File Too Large$' 225 130
  click_in "$viewer" 500 300      # the text
  key 2
  shot_viewer digit
  click_in "$viewer" 500 300
  key ctrl+End
  shot_viewer ctrl-end
  key ctrl+Home
  click_in "$viewer" 180 677      # Next Page
  click_in "$viewer" 500 300
  key Prior
  shot_viewer page-up
  key Next
  shot_viewer page-down
  xdotool mousemove --window "$(window_of "$viewer")" 170 675; sleep 1.5; wait_idle
  shot_screen tooltip
}
