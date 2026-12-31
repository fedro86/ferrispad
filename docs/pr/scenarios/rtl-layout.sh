# Scenario: lines with right-to-left text as the editor lays them out, in the
# default reading order and in "Right to Left" (T0232): the Linux side of
# windows/rtl-layout.sh, with the same steps.
#
#   .agents/skills/new-pr/shoot.sh target/debug/FerrisPad <outdir> \
#       docs/pr/scenarios/rtl-layout.sh --theme light --font 18 --size 1100x700
#
# Shots:
#   mixed               rtl-mixed.txt as opened, each line in its own direction;
#   mixed-cursor        line 2 (Arabic), the cursor after its 3rd letter;
#   mixed-select-ar     line 3, 8 characters selected from its start;
#   mixed-select-he     line 5 (Hebrew), the same;
#   mixed-latin-cursor  line 8 (Latin first), the cursor inside the Arabic word;
#   rtl-mixed           after Ctrl + Right Shift;
#   rtl-mixed-select-ar line 3 again, 8 characters selected;
#   mixed-again         after Ctrl + Left Shift: as "mixed";
#   signs, signs-select, rtl-signs   rtl-signs.txt, its first line selected, and
#                       right to left;
#   override, override-select, override-select-he   rtl-override.txt, two
#                       letters selected inside the override of lines 1 and 3.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(rtl-signs.txt rtl-override.txt rtl-mixed.txt)
# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

times() { local i; for ((i = 0; i < $1; i++)); do key "$2"; done; }
line() { key ctrl+Home; times $(($1 - 1)) Down; key Home; }
ctrl_rshift() { key ctrl+Shift_R; }
ctrl_lshift() { key ctrl+Shift_L; }
scenario() { rtl_layout_steps; }

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-layout-steps.sh"
