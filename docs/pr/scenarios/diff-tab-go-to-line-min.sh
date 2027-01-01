# Scenario: Ctrl+G with a diff tab in front, in the smallest window (T0266):
# the notice must show whole. Of the commands with a key it has the longest
# notice. The menu bar needs 316 px; with this diff's tab the tab bar needs
# 328, and FerrisPad widens the window to that when the notice shows. Before
# T0266 the Go To Line dialog opens, a window of its own, not in this shot.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(diff-theme.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-theme-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  wait_idle 20
  xdotool windowsize "$wid" 316 400
  xdotool mousemove 1919 1199
  wait_idle
  key ctrl+g
  wait_idle
  shot go-to-line
}
