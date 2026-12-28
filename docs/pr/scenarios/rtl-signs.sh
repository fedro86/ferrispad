# Scenario: Arabic and Hebrew lines with signs and digits before, between and
# after the letters: a comment, a numbered line, brackets (T0226). With
# Vazirmatn as the Arabic font, where a sign has another width next to an
# Arabic letter than alone.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/rtl-signs.sh <outdir> --font 18
#
# Shots:
#   signs-comment     line 1, the two words after "// " selected;
#   signs-number      line 2, the two words after "1. " selected;
#   signs-brackets    line 3, from the first word's 2nd letter to the last word's 1st;
#   signs-cursor      line 1, the cursor before the first Arabic letter.

SETTINGS_EXTRA=""
OPEN_FILES=(rtl-signs.txt)

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-vazirmatn-font.sh"

right() { local i; for ((i = 0; i < $1; i++)); do key Right; done; }

scenario() {
  local i
  key ctrl+Home; right 3; key shift+End
  shot signs-comment
  key ctrl+Home Down Home; right 3; key shift+End
  shot signs-number
  key ctrl+Home Down Down Home; right 1
  for ((i = 0; i < 9; i++)); do key shift+Right; done
  shot signs-brackets
  key ctrl+Home; right 3
  shot signs-cursor
}
