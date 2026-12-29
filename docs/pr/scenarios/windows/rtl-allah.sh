# Windows scenario: the word "الله" (T0232). In Courier New, FerrisPad's
# default font, it is one ligature as wide as one letter: one press of Left went
# over the whole word, and clicks in it missed.
#
#   W=.agents/skills/winvm/winvm.sh
#   FONT_SIZE=48 $W scenario docs/pr/scenarios/windows/rtl-allah.sh <outdir> --app <FerrisPad.exe>
#
# Shots: allah-0 … allah-4, the cursor at the start of line 1 and after each
# press of Left: it must go left each time. allah-select: the word selected in
# line 2.

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-helpers.sh"

scenario() {
  local i
  start_app rtl-allah.txt
  key ctrl+Home
  shot allah-0
  for i in 1 2 3 4; do
    key Left
    shot "allah-$i"
  done
  line 2; times 4 Left; times 4 shift+Left
  shot allah-select
}
