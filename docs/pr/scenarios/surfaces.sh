# Scenario: main-window surfaces whose colors T0179 changed: the Warning
# toast from the fixture plugin plugins/surfaces-demo, two files so one tab
# is inactive (its dim title), then the Find dialog with its dim hint.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(hello.rs notes.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/surfaces-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  # The toast lasts 4 s: shoot as soon as the window is idle.
  wait_idle
  shot surfaces
  key ctrl+f
  shot find-dialog 'Find'
  key Escape
}
