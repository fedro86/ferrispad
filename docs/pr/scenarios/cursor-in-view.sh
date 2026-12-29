# Scenario: zoom and the word wrap switch keep the cursor in view (T0246).
#
# A file of 20,000 long lines. Three parts:
#
# - a click in the last row of the window, then Ctrl+= three times; the same
#   click, then View > Toggle Word Wrap. Before T0246 the cursor (Ln/Col in the
#   status bar) is out of the window after both, below it and to its right;
# - far down in the file, a click and one Ctrl+=. Before, the view goes to
#   other lines;
# - word wrap off and the view scrolled sideways, a click in the middle and one
#   Ctrl+=: the sideways position stays, before and after.

OPEN_FILES=(generated-cursor.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
python3 -I -c '
import sys
with open(sys.argv[1], "w") as f:
    for n in range(1, 20001):
        f.write(f"line {n}: " + "some words to wrap at the edge, " * (12 + n % 7) + "\n")
' "$scenario_dir/fixtures/generated-cursor.txt"

scenario() {
  key ctrl+Home
  click 400 690
  key ctrl+equal ctrl+equal ctrl+equal
  shot zoomed
  key ctrl+0 ctrl+End
  for _ in {1..20}; do key Prior; done
  click 400 400
  shot far-start
  key ctrl+equal
  shot far-zoomed
  key ctrl+0 ctrl+Home
  click 400 690
  menu View
  key Down Down Return
  shot unwrapped
  key ctrl+Home End
  click 500 300
  shot sideways-start
  key ctrl+equal
  shot sideways-zoomed
}
