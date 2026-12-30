# Scenario: Arabic and Persian letters show whole (T0234). Noto Sans Arabic as
# the Arabic font, as on a Fedora desktop. What to look for without reading
# Arabic: line 1 names the dots. The letter after "one dot below:" has one dot
# under it, the one after "two:" two, the one after "three:" three.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/arabic-rows.sh <outdir> --font 18
#
# Shots:
#   arabic-rows        as opened, the cursor at the start;
#   arabic-selected    lines 3 and 4 selected in part;
#   arabic-last-row    lines added until the window is full: its last rows.

SETTINGS_EXTRA=""
OPEN_FILES=(arabic-dots.txt)

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

scenario() {
  local i
  shot arabic-rows
  key ctrl+Home Down Down; for ((i = 0; i < 9; i++)); do key Right; done
  key shift+Down shift+Right shift+Right
  shot arabic-selected
  key ctrl+a ctrl+c ctrl+End; for ((i = 0; i < 8; i++)); do key ctrl+v; done
  shot arabic-last-row
}
