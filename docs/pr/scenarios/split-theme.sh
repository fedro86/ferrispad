# Scenario: the theme changes while a split view is open (T0255). The fixture
# plugin plugins/diff-theme-demo opens a diff tab of Rust code for
# fixtures/diff-theme.rs, with removed, added and modified lines, line numbers
# and buttons. View > Toggle Dark Mode, twice, then Panel Mode and once more.
#
# "switched" of the light run must be the picture "opened" of the dark run, and
# the other way round: a view that was open looks as one opened in that theme.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(diff-theme.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-theme-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

toggle_dark_mode() {
  menu View
  key Down Down Down Down Return
  xdotool mousemove 1919 1199
  wait_idle
}

scenario() {
  wait_idle 20
  xdotool mousemove 1919 1199
  wait_idle
  shot opened
  toggle_dark_mode
  shot switched
  toggle_dark_mode
  shot back
  click 1045 108 # Panel Mode
  toggle_dark_mode
  shot docked
}
