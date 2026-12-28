# Scenario: zoom and the word wrap switch keep the cursor in view (T0246).
#
# A file of long lines, a click in the last row of the window. Ctrl+= three
# times, then, from a click in the last row again, View > Toggle Word Wrap.
# Before T0246 the cursor (Ln/Col in the status bar) is out of the window after
# both, below it and to its right; after T0246 it is in view.

OPEN_FILES=(generated-cursor.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
for ((n = 1; n <= 60; n++)); do
  echo "line $n: $(printf 'some words to wrap at the edge, %.0s' {1..8})"
done > "$scenario_dir/fixtures/generated-cursor.txt"

scenario() {
  key ctrl+Home
  click 400 690
  key ctrl+equal ctrl+equal ctrl+equal
  shot zoomed
  key ctrl+0 ctrl+Home
  click 400 690
  menu View
  key Down Down Return
  shot unwrapped
}
