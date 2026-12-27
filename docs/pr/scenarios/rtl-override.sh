# Scenario: letters inside an explicit override (T0226). Line 1 of the fixture
# is "left <RLO>WXYZ<PDF> right" (U+202E and U+202C, both invisible), which the
# bidi algorithm shows as "left ZYXW right": line 2 is that text, typed. Line 3
# is Hebrew with a left-to-right override in it.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/rtl-override.sh <outdir> --font 18
#
# Shots:
#   override-plain    as opened: lines 1 and 2 look the same;
#   override-cursor   the cursor after the W and the X of line 1: between the
#                     Y and the X, counting from the left "ZY|XW";
#   override-select   the W and the X of line 1 selected: "XW" on screen;
#   override-hebrew   two letters inside the override of line 3 selected.

SETTINGS_EXTRA=""
OPEN_FILES=(rtl-override.txt)

right() { local i; for ((i = 0; i < $1; i++)); do key Right; done; }

scenario() {
  shot override-plain
  key ctrl+Home; right 8
  shot override-cursor
  key ctrl+Home; right 6; key shift+Right shift+Right
  shot override-select
  key ctrl+Home Down Down Home; right 6; key shift+Right shift+Right
  shot override-hebrew
}
