# Windows scenario: the signs of the bidi control characters (T0228), and their
# names in a line that is too long for the layout, where FLTK draws them itself
# (T0232: Windows drew a dashed box on each side of a name).
#
#   W=.agents/skills/winvm/winvm.sh
#   $W scenario docs/pr/scenarios/windows/bidi-signs.sh <outdir> --app <FerrisPad.exe>
#
# Shots:
#   signs        bidi-controls.txt: a flag or a named box at each control;
#   selected     the same, all selected;
#   long         a line over 16 KB: each control's name in guillemets, no box.

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-helpers.sh"

# Not in git, as every generated-* there.
LONG=generated-bidi-long.txt
awk 'BEGIN { x = sprintf("%17000s", ""); gsub(/ /, "x", x)
  printf "\342\200\216 one \342\200\217 two \342\201\246in\342\201\251 "
  printf "\327\220\327\221 \342\201\247 abc \342\201\251 \327\222\327\223 "
  printf "\342\200\256abc\342\200\254 end %s\n", x }' \
  > "$(dirname "${BASH_SOURCE[0]}")/../fixtures/$LONG"

scenario() {
  start_app "$LONG" bidi-controls.txt
  shot signs
  key ctrl+a
  shot selected
  key ctrl+Tab
  sleep 3
  key ctrl+Home
  shot long
}
