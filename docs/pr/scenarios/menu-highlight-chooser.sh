# Scenario: the two menus of FLTK's own file chooser with a row under the
# pointer (T0276), the fallback without GTK and zenity: the Show choice and
# the Favorites button. Needs shoot.sh's SAVE_AS_DIALOG opt-in, container
# only. Nothing is saved.

OPEN_FILES=(hello.rs)
SAVE_AS_DIALOG=themed

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

open_menu() { # X Y in the chooser
  xdotool mousemove --window "$(window_of '^Save As$')" "$1" "$2"; sleep 0.2
  xdotool click 1; sleep 0.5; xdotool key Down; sleep 0.3
}

scenario() {
  save_as
  shot chooser '^Save As$'
  open_menu 150 22; shot chooser-show '^Save As$'; key Escape
  open_menu 340 22; shot chooser-favorites '^Save As$'; key Escape
  close '^Save As$'
}
