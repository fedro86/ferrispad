# Scenario: the document's reading order (T0231): Ctrl + Right Shift, Format →
# Reading Order and the status bar. Noto Sans Arabic is the Arabic font (see
# rtl-today-sans-arabic.sh).
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/reading-order.sh <outdir> --font 18
#
# Shots:
#   plain             rtl-mixed.txt as opened, each line in its own direction;
#   rtl               after Ctrl + Right Shift;
#   menu              Format → Reading Order open on it;
#   other-tab         the other tab, notes.txt, still in the default order;
#   back-default      rtl-mixed.txt again, after Ctrl + Left Shift;
#   shortcuts         Edit → Key Shortcuts, scrolled to its end;
#   narrow            right to left in a 520 px window: the status bar.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(notes.txt rtl-mixed.txt)

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"
# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_dialog-helpers.sh"

scenario() {
  shot plain
  key ctrl+Shift_R
  shot rtl
  menu Format
  for _ in 1 2 3 4; do xdotool key Down; sleep 0.1; done
  xdotool key Right
  sleep 0.3
  wait_idle
  shot menu
  key Escape Escape Escape
  key ctrl+Tab
  shot other-tab
  key ctrl+Tab
  key ctrl+Shift_L
  shot back-default
  key ctrl+Shift_R
  # Edit → Key Shortcuts…, the tenth item, scrolled to its last rows.
  menu Edit
  for _ in 1 2 3 4 5 6 7 8 9 10; do xdotool key Down; sleep 0.1; done
  xdotool key Return
  wait_idle
  xdotool mousemove --window "$(window_of '^Key Shortcuts$')" 100 300
  for _ in {1..60}; do xdotool click 5; sleep 0.05; done
  wait_idle
  shot shortcuts '^Key Shortcuts$'
  close '^Key Shortcuts$'
  editor
  xdotool windowsize "$wid" 520 400
  wait_idle
  shot narrow
}
