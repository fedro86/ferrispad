# Scenario: a line wider than the window, word wrap off, in a right-to-left
# document (T0230). It needs a build with the reading order's shortcut (T0231).
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/rtl-nowrap.sh <outdir> --font 18
#
# Shots:
#   nowrap-default      as opened, each line in its own direction, from the left;
#   nowrap-rtl          after Ctrl + Right Shift: from the right edge;
#   nowrap-rtl-wheel    five notches of Shift + wheel up, to the left;
#   nowrap-rtl-end      the cursor at the long line's end (End);
#   nowrap-rtl-select   the line's last 12 characters selected;
#   nowrap-rtl-typed    " FerrisPad" typed at the line's end;
#   nowrap-rtl-home     back at the line's start (Home).

SETTINGS_EXTRA='"word_wrap_enabled": false, "session_restore": "Off"'
OPEN_FILES=(rtl-wrap.txt)
# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

scenario() {
  local i
  shot nowrap-default
  key ctrl+Shift_R
  shot nowrap-rtl
  point 500 300
  xdotool keydown shift
  for ((i = 0; i < 5; i++)); do xdotool click 4; sleep 0.1; done
  xdotool keyup shift
  wait_idle
  shot nowrap-rtl-wheel
  key ctrl+Home End
  shot nowrap-rtl-end
  for ((i = 0; i < 12; i++)); do key shift+Right; done
  shot nowrap-rtl-select
  key End
  type " FerrisPad"
  shot nowrap-rtl-typed
  key Home
  shot nowrap-rtl-home
}
