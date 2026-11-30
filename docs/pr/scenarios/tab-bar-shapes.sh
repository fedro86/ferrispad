# Scenario: the tab bar's rounded shapes (T0153).
#
# The same bar as the Windows scenario windows/tab-bar-shapes.sh: an
# unnamed expanded group (an orange pill with a dot) of two tabs, a
# collapsed named group (a blue chip), and two ungrouped tabs, the first
# of them active. TAB_SIZE is the tab bar's text size (default 13):
# `TAB_SIZE=20 compare.sh … tab-bar-shapes.sh`. One shot, with the pointer
# off the bar.

SETTINGS_EXTRA="\"session_restore\": \"SavedFiles\", \"tab_font_size\": ${TAB_SIZE:-13}"

docs=()
add_doc() {
  local group=$1 f=$2
  printf '%s\n' "${f%.txt}" > "$work/files/$f"
  docs+=("{\"file_path\": \"$work/files/$f\", \"display_name\": \"$f\", \"cursor_position\": 0, \"temp_file\": null, \"was_dirty\": false, \"group_index\": $group}")
}
add_doc 0 a.txt
add_doc 0 b.txt
add_doc 1 c.txt
add_doc null d.txt
add_doc null e.txt

session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir"
{
  printf '{"version": 1, "active_index": 3, "documents": [\n'
  (IFS=,; printf '%s\n' "${docs[*]}")
  printf '], "groups": [\n'
  printf '{"name": "", "color": "Orange", "collapsed": false},\n'
  printf '{"name": "core", "color": "Blue", "collapsed": true}\n'
  printf ']}\n'
} > "$session_dir/session.json"

scenario() {
  wait_idle 20
  point 600 400
  wait_idle
  shot tab-bar
}
