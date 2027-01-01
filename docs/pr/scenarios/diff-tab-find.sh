# Scenario: Ctrl+F with a diff tab in front (T0266), as in diff-tab-commands.sh.
# Before T0266 the Find dialog opens for the document hidden behind the diff.
# After it a notice says that Find is not available. The whole screen: the
# dialog is a window of its own.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(diff-theme.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-theme-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  wait_idle 20
  xdotool mousemove 1919 1199
  key ctrl+f
  wait_idle
  shot_screen find
}
