# Scenario: the view zoom in a split view (T0219, review of 08ce551). The
# fixture plugin plugins/split-lines-demo opens a diff tab (a split view in
# tab mode, twelve lines a side, line numbers on) for fixtures/diff-me.txt. Ctrl + the wheel over a pane, really sent
# (xdotool holds Control around wheel buttons 4 and 5): both panes' text
# and line numbers follow, and the gutters with them.

SETTINGS_EXTRA="\"plugins_enabled\": true"
OPEN_FILES=(diff-me.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/split-lines-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

# ctrl_wheel BUTTON N: N notches of wheel BUTTON (4 up, 5 down) with
# Control held, over the left pane.
ctrl_wheel() {
  local i
  point 300 300
  for ((i = 0; i < $2; i++)); do
    xdotool keydown Control_L click "$1" keyup Control_L
    sleep 0.1
  done
  xdotool mousemove 1919 1199
  wait_idle
}

scenario() {
  wait_idle 20
  shot split-100
  ctrl_wheel 4 5
  shot split-150
  ctrl_wheel 5 11
  shot split-40
}
