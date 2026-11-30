# Scenario: the file tree's header follows the tab bar's height (T0147).
#
# The tree of file-tree.sh (plugins/tree-demo) beside the tab bar at 13 pt.
# Then File → Settings…, "Tab Bar Text Size" set to 20 and Save: the tree's
# header row grows with the bar beside it, at once.
# Coordinates: the Settings dialog at font 16 (settings.sh).

SETTINGS_EXTRA='"plugins_enabled": true, "tab_font_size": 13'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/tree-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

scenario() {
  wait_idle 20
  shot tree-13
  editor; menu File; click 40 328
  click_in '^Settings$' 60 431
  key ctrl+a; type 20; wait_idle
  click_in '^Settings$' 475 610
  point 600 400
  wait_idle
  shot tree-20
}
