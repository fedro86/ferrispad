# Scenario: selected text in the split view (T0247). The fixture plugin
# plugins/diff-lines-demo opens a diff tab with removed, added and modified
# lines for fixtures/diff-me.txt. Lines 1 to 4 are selected by a drag in the
# left pane, then in the right one: the shot has the selection of a
# pane with the keyboard and of one without it.

SETTINGS_EXTRA="\"plugins_enabled\": true"
OPEN_FILES=(diff-me.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-lines-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

# drag X1 Y1 X2 Y2: select with the mouse.
drag() {
  point "$1" "$2"
  xdotool mousedown 1
  point "$3" "$4"
  xdotool mouseup 1
  wait_idle
}

scenario() {
  wait_idle 20
  drag 8 162 480 228
  drag 556 162 1040 228
  shot both
}
