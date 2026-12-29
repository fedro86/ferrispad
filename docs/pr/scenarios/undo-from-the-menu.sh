# Scenario: Undo from the Edit menu goes to the change (T0242).
#
# A 200-line file: "typed" at its end, Ctrl+Home, then Edit > Undo. Before
# T0242 the start of the file stays in view (Ln 1), after it the end is (Ln
# 200), with the word gone. Edit > Redo from the start shows the word again.

OPEN_FILES=(generated-undo.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
for ((n = 1; n <= 200; n++)); do
  echo "line $n"
done > "$scenario_dir/fixtures/generated-undo.txt"

# Edit's items are Undo, then Redo.
edit_menu() {
  key ctrl+Home
  menu Edit
  local i
  for ((i = 0; i < $1; i++)); do key Down; done
  key Return
}

scenario() {
  key ctrl+End
  key Left
  type "typed"
  edit_menu 1
  shot undo
  edit_menu 2
  shot redo
}
