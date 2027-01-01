# Scenario: Accept in the view of a plugin that was turned off (T0270), in the
# smallest window, 364 x 271. The fixture plugin plugins/diff-theme-demo opens a
# diff tab for fixtures/diff-theme.rs; Plugins > Diff Theme Demo turns it off,
# then Accept, and Accept again in the question. Before T0270 the view stays,
# without its tab, and nothing is said. After it the view closes, and a notice
# says that the document did not change.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(diff-theme.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-theme-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  wait_idle 20
  menu Plugins
  key Down; key Down; key Down; key Return
  xdotool windowsize "$wid" 364 271
  wait_idle
  click 108 108
  focus '^Accept$'
  xdotool key Return
  sleep 1
  shot notice
}
