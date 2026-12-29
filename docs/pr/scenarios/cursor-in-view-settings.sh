# Scenario: a Save in the Settings dialog keeps the cursor and the place in the
# file (T0246).
#
# A file of 20,000 long lines, a click far down in it, then File > Settings:
# Save with nothing changed, and Save with word wrap switched off. Before T0246
# both put the cursor at Ln 1, Col 1 (status bar), and the second one moves the
# view.

OPEN_FILES=(generated-cursor.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
source "$scenario_dir/_dialog-helpers.sh"
python3 -I -c '
import sys
with open(sys.argv[1], "w") as f:
    for n in range(1, 20001):
        f.write(f"line {n}: " + "some words to wrap at the edge, " * (12 + n % 7) + "\n")
' "$scenario_dir/fixtures/generated-cursor.txt"

settings() { menu File; click 40 377; }
save() { click_in '^Settings$' 475 611; editor; wait_idle; }

scenario() {
  key ctrl+End
  for _ in {1..20}; do key Prior; done
  click 400 400
  shot start
  settings
  save
  shot saved-unchanged
  key ctrl+End
  for _ in {1..20}; do key Prior; done
  click 400 400
  settings
  click_in '^Settings$' 340 73
  save
  shot saved-wrap-off
}
