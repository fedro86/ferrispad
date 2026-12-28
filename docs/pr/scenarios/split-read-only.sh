# Scenario: a split view's read-only right pane takes no typed text (T0238).
# The fixture plugin plugins/diff-demo opens a diff tab, read-only on both
# sides, for fixtures/diff-me.txt. A click in the right pane, Home, "typed":
# before T0238 the letters are in the text. Then Shift+Right five times:
# the pane still selects from the keyboard.

SETTINGS_EXTRA="\"plugins_enabled\": true"
OPEN_FILES=(diff-me.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  local i
  wait_idle 20
  click 900 160
  key Home
  type "typed"
  shot typed
  key Home
  for ((i = 0; i < 5; i++)); do key shift+Right; done
  shot selected
}
