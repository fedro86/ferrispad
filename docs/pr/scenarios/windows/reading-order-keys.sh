# Windows scenario: Ctrl + Right Shift and Ctrl + Left Shift as a real keyboard
# sends them, with the repeats of a held key, and what must not count as one
# (T0232, from the review of T0231).
#
#   W=.agents/skills/winvm/winvm.sh
#   $W scenario docs/pr/scenarios/windows/reading-order-keys.sh <outdir> --app <FerrisPad.exe>
#
# Shots. The status bar says "Right to Left", or nothing for the default:
#   1-right          Ctrl + Right Shift, quick: Right to Left;
#   2-left           Ctrl + Left Shift, quick: the default;
#   3-held           both held for a second, Shift up first: Right to Left;
#                    then back to the default;
#   4-click          both held, a click, held on, up: still the default;
#   5-wheel          the same with a notch of the wheel;
#   6-ctrl-first     both held, Ctrl up, Shift held on, up: Right to Left; then
#                    back to the default;
#   7-both-shifts    Ctrl and both Shifts, a click, the left one up, the right
#                    one held on, up: the default;
#   8-quick-ctrl-first   quick, Ctrl up first: Right to Left; then back;
#   9-ctrl-first-click   as 6, with a click while Shift is held on: the default;
#   10-ctrl-first-letter   as 6, with an S typed there: the default;
#   11-other-shift   both held, Ctrl up, the left Shift down too, up: the default;
#   12-shift-alone   a click cancels, all up, the right Shift alone: the default;
#   13-mouse-moved   as 6, with the mouse moved a little: Right to Left.

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-helpers.sh"

scenario() {
  start_app rtl-mixed.txt
  ctrl_rshift
  shot 1-right
  ctrl_lshift
  shot 2-left
  press +ctrl +rshift 300 '~rshift' -rshift -ctrl
  shot 3-held
  ctrl_lshift
  move 700 500
  press +ctrl +rshift 300 '~rshift' click '~rshift' -rshift -ctrl
  shot 4-click
  press +ctrl +rshift 300 '~rshift' wheel '~rshift' -rshift -ctrl
  shot 5-wheel
  press +ctrl +rshift 300 '~rshift' -ctrl '~rshift' -rshift
  shot 6-ctrl-first
  ctrl_lshift
  press +ctrl +lshift +rshift 300 click -lshift 100 '~rshift' -rshift -ctrl
  shot 7-both-shifts
  press +ctrl +rshift -ctrl -rshift
  shot 8-quick-ctrl-first
  ctrl_lshift
  press +ctrl +rshift 300 '~rshift' -ctrl '~rshift' click '~rshift' -rshift
  shot 9-ctrl-first-click
  press +ctrl +rshift 300 '~rshift' -ctrl '~rshift' +s -s '~rshift' -rshift
  shot 10-ctrl-first-letter
  press +ctrl +rshift 300 '~rshift' -ctrl '~rshift' +lshift '~lshift' -lshift -rshift
  shot 11-other-shift
  press +ctrl +rshift click -ctrl -rshift 100 +rshift '~rshift' -rshift
  shot 12-shift-alone
  press +ctrl +rshift 300 '~rshift' nudge -ctrl '~rshift' nudge -rshift
  shot 13-mouse-moved
}
