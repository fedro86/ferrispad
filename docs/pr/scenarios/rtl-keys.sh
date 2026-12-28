# Scenario: the arrow keys in right-to-left text (T0229). The keys go by the
# screen: Left moves the cursor left, also through a Latin word.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/rtl-keys.sh <outdir> \
#       --before origin/ticket/T0227 --font 18
#
# Shots, all from the end of the file's order on which the line starts:
#   keys-left        line 2 (Arabic), Home, then Left four times;
#   keys-latin       line 3, Home, then Left once and Right ten times: out of
#                    the first Arabic word and into "FerrisPad";
#   keys-shift       from there, Shift+Right ten times: to the end of
#                    "FerrisPad" and into the Arabic after it;
#   keys-ctrl        line 7 (Persian), Home, then Ctrl+Left twice.

SETTINGS_EXTRA=""
OPEN_FILES=(rtl-mixed.txt)

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

times() { local i; for ((i = 0; i < $1; i++)); do key "$2"; done; }
line() { key ctrl+Home; times $(($1 - 1)) Down; key Home; }

scenario() {
  line 2; times 4 Left
  shot keys-left
  line 3; key Left; times 10 Right
  shot keys-latin
  times 10 shift+Right
  shot keys-shift
  line 7; times 2 ctrl+Left
  shot keys-ctrl
}
