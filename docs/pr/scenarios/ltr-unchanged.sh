# Scenario: text with no right-to-left character, which the T0224 patch of
# FLTK's text display must draw exactly as before (pixel-identical shots,
# master vs a branch with the patch, such as spike/T0224-rtl-code). Latin with accents, Greek and Cyrillic take FLTK's
# own path at once; CJK and symbols (bytes over 0xD6) ask the bidi hook,
# which sends them back to it.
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
