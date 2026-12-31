# Scenario: letters typed right after a diff tab opens, without a click
# (T0259). The fixture plugin plugins/diff-theme-demo opens a read-only diff
# tab for fixtures/diff-theme.rs. "typed", then a click on the document's tab,
# then "back": before T0259 the first word is in the document that the tab hid,
# after it only the second is. Then a click on the diff tab: the right pane has
# the cursor, at the first change.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(diff-theme.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-theme-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  wait_idle 20
  xdotool mousemove 1919 1199
  type "typed "
  wait_idle
  shot diff
  click 60 45
  xdotool mousemove 1919 1199
  wait_idle
  shot document
  type "back "
  wait_idle
  shot back
  click 990 45
  xdotool mousemove 1919 1199
  wait_idle
  shot chosen
}
