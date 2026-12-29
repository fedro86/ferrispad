# Scenario: the other scripts that take a fallback font: Chinese, Japanese,
# Korean, Hindi, Thai, emoji, Hebrew (T0234). A file without Arabic letters must
# be pixel-identical before and after; in the second file, which has some, all
# lines stand on one baseline.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/fallback-fonts.sh <outdir>
#
# Shots:
#   fallback-alone     the file without Arabic letters;
#   fallback-arabic    the same lines under Arabic ones, in another tab;
#   fallback-back      the first tab again.

SETTINGS_EXTRA=""
OPEN_FILES=(arabic-and-others.txt fallback-fonts.txt)

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

scenario() {
  key ctrl+Home
  shot fallback-alone
  key ctrl+Tab
  wait_idle
  shot fallback-arabic
  key ctrl+Tab
  wait_idle
  shot fallback-back
}
