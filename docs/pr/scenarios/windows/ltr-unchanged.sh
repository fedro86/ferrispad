# Windows scenario: text with no right-to-left character, which our fork of
# FLTK must draw as FLTK does (T0232): ../ltr-unchanged.sh on Windows. Run it
# on two builds and compare the shots; the clock in the taskbar is outside
# the window (1100x700 at 40, 40 plus the title bar).
#
#   W=.agents/skills/winvm/winvm.sh
#   $W scenario docs/pr/scenarios/windows/ltr-unchanged.sh <outdir> --app <FerrisPad.exe>
#
# Shots: ltr-scripts, ltr-cursor-cjk, ltr-selection, as in ../ltr-unchanged.sh.

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-helpers.sh"

scenario() {
  start_app ltr-scripts.txt
  key ctrl+Home
  shot ltr-scripts
  line 4; times 8 Right
  shot ltr-cursor-cjk
  line 2; times 3 Right
  key shift+Down shift+Down shift+Right shift+Right shift+Right
  shot ltr-selection
}
