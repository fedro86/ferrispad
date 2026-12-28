# Scenario: the arrow keys in right-to-left text (T0229). The keys go by the
# screen: Left moves the cursor left, also through a Latin word.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/rtl-keys.sh <outdir> \
#       --before origin/ticket/T0227 --font 18
#
# Shots. The lines start with an Arabic letter, so Home is at their right end:
#   keys-left        line 2 (Arabic), Home, then Left four times;
#   keys-latin       line 3, Home, then Left eight times: over the first Arabic
#                    word and into "FerrisPad";
#   keys-shift       from there, Shift+Left ten times: over "Ferri" and into
#                    the Arabic on its left;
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
  line 3; times 8 Left
  shot keys-latin
  times 10 shift+Left
  shot keys-shift
  line 7; times 2 ctrl+Left
  shot keys-ctrl
}
