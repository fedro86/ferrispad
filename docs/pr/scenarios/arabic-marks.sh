# Scenario: Arabic with vowel marks, which reach higher and lower than the
# letters, so the rows are higher too (T0234). Noto Sans Arabic as the Arabic
# font.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/arabic-marks.sh <outdir>

SETTINGS_EXTRA=""
OPEN_FILES=(arabic-marks.txt)

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

scenario() { shot arabic-marks; }
