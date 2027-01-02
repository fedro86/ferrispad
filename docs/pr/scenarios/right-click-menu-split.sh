# Scenario: the right-click menu in a pane of the split view (T0276). The
# fixture plugin plugins/edit-pane-demo shows an editable right pane below
# the document fixtures/diff-me.txt.

SETTINGS_EXTRA="\"plugins_enabled\": true"
OPEN_FILES=(diff-me.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/edit-pane-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  wait_idle 20
  click 900 620
  key ctrl+a
  xdotool click 3; sleep 0.5; xdotool key Down; sleep 0.3
  shot split-menu
}
