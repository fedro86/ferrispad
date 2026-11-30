# Scenario: the tab bar's text size applied on Save (T0147).
#
# The bar of tab-bar-sizes.sh at 13 pt (its default). Then File → Settings…,
# "Tab Bar Text Size" set to 20 and Save: the bar, the file tree's header
# and the window's layout take the new size with no restart. Last, the diff
# tab opens its split view in tab mode, under the taller bar.
# Coordinates: the Settings dialog at font 16 (settings.sh), the window at
# 1297 px wide (shoot.sh's screen).

TAB_SIZE=13
scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/tab-bar-sizes.sh"
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

scenario() {
  wait_idle 20
  # Give the focus back to editor.rs (the diff tab took it), as in
  # tab-bar-sizes.sh at 13 pt, and move the pointer off the bar.
  click $(( 40 * 13 / 11 + 16 * 13 / 10 + 10 )) 46
  point 600 400
  wait_idle
  shot live-13

  editor; menu File; click 40 328
  click_in '^Settings$' 60 431
  key ctrl+a; type 20; wait_idle
  shot live-settings '^Settings$'
  click_in '^Settings$' 475 610
  point 600 400
  wait_idle
  shot live-20

  # The diff tab, right of the tabs and left of the "+": its label.
  click 1120 46
  point 600 400
  wait_idle
  shot live-20-split
}
