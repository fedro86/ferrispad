# Scenario: a line of about 5,900 bytes with Arabic and Latin words, wrapped.
# Up to T0226 a line over 4096 bytes kept FLTK's own drawing; T0227 lays it out
# like a short one (the limit is 16384 bytes now).
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/rtl-long.sh <outdir> \
#       --before origin/ticket/T0226 --font 18
#
# Shots:
#   long-cursor     the cursor after the 14th character: 8 letters into the
#                   Arabic that follows "Start ";
#   long-selection  the next 20 characters selected, over "FerrisPad";
#   long-typed      "abc" typed there: the line is laid out again.

SETTINGS_EXTRA=""
OPEN_FILES=(rtl-long.txt)

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

scenario() {
  local i
  key ctrl+Home
  for ((i = 0; i < 14; i++)); do key Right; done
  shot long-cursor
  for ((i = 0; i < 20; i++)); do key shift+Right; done
  shot long-selection
  key Left
  type "abc"
  shot long-typed
}
