# Scenario: a press in the empty space beside a line (T0243), then a drag to the
# line below and the release. Noto Sans Arabic is the Arabic font (see
# rtl-today-sans-arabic.sh).
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/press-beside-a-line.sh <outdir> --font 18
#
# Shots:
#   word              the first word of line 3, selected with a double click;
#   beside            after a press right of the line, a drag into line 4 and
#                     the release: a selection, and the word where it was;
#   rtl-word          the other tab, English, right to left: its first word selected;
#   rtl-beside        after a press left of that line and a drag into line 2.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(press-beside-a-line.txt rtl-mixed.txt)

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

# drag X1 Y1 X2 Y2: with stops on the way, as a hand makes them.
drag() {
  point "$1" "$2"
  xdotool mousedown 1
  sleep 0.2
  for step in 1 2 3 4; do
    point $(($1 + ($3 - $1) * step / 4)) $(($2 + ($4 - $2) * step / 4))
  done
  xdotool mouseup 1
  wait_idle
}

scenario() {
  # With the font at 18, line 1 is at y 84 and each line 25 pixels lower.
  dclick 366 134
  shot word
  drag 700 134 110 159
  shot beside
  key ctrl+Tab
  key ctrl+Shift_R
  dclick 900 84
  shot rtl-word
  drag 500 84 1000 109
  shot rtl-beside
}
