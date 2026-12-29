# Scenario: the signs of the invisible bidi control characters (T0228): the
# overrides, embeddings and isolates with their ends, and the three marks.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/bidi-controls.sh <outdir> --font 18
#
# Shots:
#   signs-text        bidi-controls.txt: one line per character, then a line of
#                     ordinary Arabic and one of Hebrew with marks;
#   signs-selected    the same, all of it selected;
#   signs-code        bidi-controls.rs, "Trojan Source" style code, highlighted:
#                     line 4 is a comment to its end;
#   signs-code-part   the selection from the middle of line 4 to that of line 5;
#   signs-cursor      the cursor right after the RLO of line 7.

SETTINGS_EXTRA=""
OPEN_FILES=(bidi-controls.txt bidi-controls.rs)

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

times() { local i n=$1; shift; for ((i = 0; i < n; i++)); do key "$@"; done; }

scenario() {
  shot signs-code
  key ctrl+Home; times 3 Down; times 12 Right; key shift+Down
  shot signs-code-part
  key ctrl+Home; times 6 Down; key Home; times 22 Right
  shot signs-cursor
  key ctrl+Tab
  wait_idle
  key ctrl+Home
  shot signs-text
  key ctrl+a
  shot signs-selected
}
