# Scenario: the tab bar of the editor mock on ferrispad.com (T0127).
#
# The mock shows two collapsed groups, "core (6)" and "plugins (3)", then the
# expanded group "ui" (orange) with editor.rs (active), tabs.rs and theme.rs.
# Groups come from a saved session: this file writes the session and its
# files into the run's throwaway data and files dirs at source time, and
# restores it with "session_restore": "SavedFiles". Only fixtures/editor.rs
# is shown; the other files are one-line placeholders. The last three shots
# hover the active tab's close mark, the active tab and the "+".

SETTINGS_EXTRA='"session_restore": "SavedFiles"'

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
core=(main.rs lib.rs buffer.rs highlight.rs session.rs state.rs)
plugins=(runtime.rs loader.rs hooks.rs)
ui=(editor.rs tabs.rs theme.rs)

docs=()
add_docs() {
  local group=$1 f
  shift
  for f in "$@"; do
    [ -f "$work/files/$f" ] || printf '// %s\n' "$f" > "$work/files/$f"
    docs+=("{\"file_path\": \"$work/files/$f\", \"display_name\": \"$f\", \"cursor_position\": 0, \"temp_file\": null, \"was_dirty\": false, \"group_index\": $group}")
  done
}
cp "$scenario_dir/fixtures/editor.rs" "$work/files/editor.rs"
add_docs 0 "${core[@]}"
add_docs 1 "${plugins[@]}"
add_docs 2 "${ui[@]}"

session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir"
{
  printf '{"version": 1, "active_index": 9, "documents": [\n'
  (IFS=,; printf '%s\n' "${docs[*]}")
  printf '], "groups": [\n'
  printf '{"name": "core", "color": "Blue", "collapsed": true},\n'
  printf '{"name": "plugins", "color": "Green", "collapsed": true},\n'
  printf '{"name": "ui", "color": "Orange", "collapsed": false}\n'
  printf ']}\n'
} > "$session_dir/session.json"

scenario() {
  wait_idle 20
  # The restore leaves the last tab active: click editor.rs, the mock's
  # active tab, then move the pointer off the bar so no tab is hovered.
  click 215 45
  point 600 400
  wait_idle
  shot tab-bar
  # Hover (T0127). Each spot is pointed at twice: FLTK's first event there
  # is the Enter, the second a Move, which draws the hover. Positions are
  # the branch's layout (the 33 px bar is under the 30 px menu bar).
  # The close mark of editor.rs (x 195-263): its box is x 246-259,
  # y 42-55.
  point 252 48
  point 253 48
  wait_idle
  shot hover-close
  # The label of editor.rs, the active tab: its dim close mark turns to
  # the tab's text colour.
  point 219 48
  point 220 48
  wait_idle
  shot hover-tab
  # The "+" ring, 8 px from the right edge, centred on y 51.
  point "$((win_w - 19))" 51
  point "$((win_w - 18))" 51
  wait_idle
  shot hover-plus
}
