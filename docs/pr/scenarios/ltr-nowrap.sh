# Scenario: left-to-right lines wider than the window, word wrap off, scrolled
# sideways, which our fork of FLTK must do exactly as before (T0230:
# pixel-identical shots, master vs a branch that changes the fork).
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/ltr-nowrap.sh <outdir>
#
# Shots:
#   ltr-nowrap          as opened;
#   ltr-nowrap-wheel    five notches of Shift + wheel down, to the right;
#   ltr-nowrap-end      the cursor at the end of line 3 (End), with tabs;
#   ltr-nowrap-select   its last 12 characters selected;
#   ltr-nowrap-typed    "abc" typed at its end;
#   ltr-nowrap-home     back at its start (Home).

SETTINGS_EXTRA='"word_wrap_enabled": false'
OPEN_FILES=(ltr-long.txt)

scenario() {
  local i
  shot ltr-nowrap
  point 500 300
  xdotool keydown shift
  for ((i = 0; i < 5; i++)); do xdotool click 5; sleep 0.1; done
  xdotool keyup shift
  wait_idle
  shot ltr-nowrap-wheel
  key ctrl+Home Down Down End
  shot ltr-nowrap-end
  for ((i = 0; i < 12; i++)); do key shift+Left; done
  shot ltr-nowrap-select
  key End
  type "abc"
  shot ltr-nowrap-typed
  key Home
  shot ltr-nowrap-home
}
