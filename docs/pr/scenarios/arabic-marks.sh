# Scenario: Arabic with vowel marks, which reach higher and lower than the
# letters: the rows are as high as the marked letters in the file need (T0234).
# And a word typed in a file without Arabic letters: the rows change height, the
# cursor's row stays in place. Noto Sans Arabic as the Arabic font.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/arabic-marks.sh <outdir>
#
# Shots:
#   arabic-marks      whole sentences with marks;
#   arabic-everyday   everyday words with one mark;
#   arabic-untyped    numbered lines, the cursor in line 52, no Arabic letter;
#   arabic-typed      the first line of everyday words pasted there.

SETTINGS_EXTRA=""
OPEN_FILES=(arabic-everyday.txt numbered-lines.txt arabic-marks.txt)

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

scenario() {
  local i
  shot arabic-marks
  key ctrl+Tab
  shot arabic-everyday
  key ctrl+Home shift+End ctrl+c ctrl+Tab
  # The bottom first, then up: line 52 comes to stand in the middle.
  key ctrl+End; for ((i = 0; i < 40; i++)); do key Up; done
  for ((i = 0; i < 11; i++)); do key Down; done; key End
  shot arabic-untyped
  key ctrl+v
  shot arabic-typed
}
