# Scenario: text with no right-to-left character, which our fork of FLTK must
# draw exactly as before (pixel-identical shots, master vs a branch that
# changes the fork). No character here is of a right-to-left script, so none
# of these lines gets to the bidi hook: FLTK looks at the bytes of CJK and
# symbols a little longer, then draws the line on its own path, as Latin with
# accents, Greek and Cyrillic (T0224, T0226).
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/ltr-unchanged.sh <outdir>
#
# Shots:
#   ltr-scripts       as opened, the cursor at the start;
#   ltr-cursor-cjk    the cursor after the 8th character of the CJK line;
#   ltr-selection     from the Greek line's 3rd character to the CJK line's 6th.

SETTINGS_EXTRA=""
OPEN_FILES=(ltr-scripts.txt)

scenario() {
  shot ltr-scripts
  key ctrl+Home Down Down Down Home
  local i
  for ((i = 0; i < 8; i++)); do key Right; done
  shot ltr-cursor-cjk
  key ctrl+Home Down Home Right Right Right
  key shift+Down shift+Down shift+Right shift+Right shift+Right
  shot ltr-selection
}
