# Scenario: the tab bar at one text size (T0147).
#
# The size comes from TAB_SIZE (default 13), so one scenario serves the whole
# range: `TAB_SIZE=17 shoot.sh … tab-bar-sizes.sh`. The bar holds a short and
# a long title, two expanded groups (one with the active tab, one without),
# a collapsed group chip, grouped tabs with their underline, and a diff tab
# that the fixture plugin plugins/diff-demo opens for fixtures/diff-me.txt.

SETTINGS_EXTRA="\"session_restore\": \"SavedFiles\", \"plugins_enabled\": true, \"tab_font_size\": ${TAB_SIZE:-13}"
# Opened after the session: its open hook makes diff-demo show the diff tab.
OPEN_FILES=(diff-me.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

docs=()
add_doc() {
  local group=$1 f=$2
  [ -f "$work/files/$f" ] || printf '// %s\n' "$f" > "$work/files/$f"
  docs+=("{\"file_path\": \"$work/files/$f\", \"display_name\": \"$f\", \"cursor_position\": 0, \"temp_file\": null, \"was_dirty\": false, \"group_index\": $group}")
}
cp "$scenario_dir/fixtures/editor.rs" "$work/files/editor.rs"
add_doc 0 editor.rs
add_doc 0 tabs.rs
add_doc 1 lib.rs
add_doc 1 state.rs
add_doc 2 tab_bar_test.rs
add_doc null a.rs
add_doc null a_rather_long_file_name_for_the_tab_bar.rs

session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir"
{
  printf '{"version": 1, "active_index": 0, "documents": [\n'
  (IFS=,; printf '%s\n' "${docs[*]}")
  printf '], "groups": [\n'
  printf '{"name": "ui", "color": "Orange", "collapsed": false},\n'
  printf '{"name": "core", "color": "Blue", "collapsed": true},\n'
  printf '{"name": "tests", "color": "Green", "collapsed": false}\n'
  printf ']}\n'
} > "$session_dir/session.json"

scenario() {
  wait_idle 20
  # The diff tab takes the focus when it opens: give it back to editor.rs,
  # the first tab, right after the "ui" pill. Its label starts at about
  # 32/11 of the size (the bar's padding, the pill's padding and gap), plus
  # the pill text and the tab's padding: this lands on the label at every
  # size, clear of the close mark. Then move the pointer off the bar.
  local size=${TAB_SIZE:-13}
  click $(( 40 * size / 11 + 16 * size / 10 + 10 )) 46
  point 600 400
  wait_idle
  shot tab-bar
}
