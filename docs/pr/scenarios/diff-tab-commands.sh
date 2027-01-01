# Scenario: commands with a diff tab in front (T0266). The fixture plugin
# plugins/diff-theme-demo opens a read-only diff tab for fixtures/diff-theme.rs.
# "new": Ctrl+T. "closed": a click on the diff tab, then Ctrl+W. Before T0266
# the new document stays behind the diff, and Ctrl+W closes it there. After it
# the new document is in front, and Ctrl+W closes the diff.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(diff-theme.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-theme-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  wait_idle 20
  xdotool mousemove 1919 1199
  key ctrl+t
  wait_idle
  shot new
  click 990 45
  xdotool mousemove 1919 1199
  wait_idle
  key ctrl+w
  wait_idle
  shot closed
}
