# Scenario: the menu a right click in a text opens, Cut, Copy and Paste,
# with one command highlighted (T0276). Before T0276 the highlight is FLTK's
# dark blue, with black text on it in a light theme. The editor, then the
# Find field of Find & Replace, then the editor after a change of the dark
# mode without a restart. The Settings dialog and the View menu have the
# check and radio marks, which must stay as they were.
# Helpers: _dialog-helpers.sh.

OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

# Select the first line and open the menu on it: its second command, Copy.
editor_menu() {
  key ctrl+Home; key shift+End
  point 200 100; xdotool click 3; sleep 0.5
  xdotool key Down; sleep 0.2; xdotool key Down; sleep 0.3
}

scenario() {
  editor_menu; shot editor-menu; key Escape
  menu View; shot view-menu; key Escape; key Escape

  editor; menu File; click 40 377; shot settings '^Settings$'; close '^Settings$'

  editor; key ctrl+h; wait_idle
  click_in '^Find & Replace$' 200 30; type 'greeting'; key ctrl+a
  xdotool click 3; sleep 0.5; xdotool key Down; sleep 0.3
  shot field-menu '^Find & Replace$'; key Escape; close '^Find & Replace$'

  # View > Toggle Dark Mode, then the editor's menu again.
  editor; menu View; click 160 112
  editor_menu; shot after-toggle-menu; key Escape
}
