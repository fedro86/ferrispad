# Scenario: the right-click menu in the read-only viewer (T0276). Cut and
# Paste are disabled there. The fixture is over the 2 MB editable limit.
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 2'
VIEWER_FIXTURE=generated-right-click-menu.txt
OPEN_FILES=("$VIEWER_FIXTURE")

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

fixture=$scenario_dir/fixtures/$VIEWER_FIXTURE
# Made once: two runs at the same time must not rewrite it.
[ -s "$fixture" ] || {
  seq -f 'row %06g: a line of plain text, long enough to fill the viewer' 1 40000 > "$fixture.$$"
  mv "$fixture.$$" "$fixture"
}

scenario() {
  # "View Read-Only", the first button under the message.
  click_in '^File Too Large$' 225 130
  click_in 'Read-Only Viewer\)$' 300 200
  key Home; key shift+End
  xdotool click 3; sleep 0.5; xdotool key Down; sleep 0.3
  shot viewer-menu 'Read-Only Viewer\)$'
}
