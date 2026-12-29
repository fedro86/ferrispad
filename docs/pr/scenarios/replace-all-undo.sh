# Scenario: Undo and Redo after Replace All (T0249), in a new document.
#
# Three lines typed, the cursor at the end of the second one, then Edit >
# Replace: every "cat" becomes "dog". Undo, Undo again, and Redo twice.
#
# Shots:
#   replaced   "dog" everywhere; before T0249 the cursor is at the start;
#   undo       after Ctrl+Z: "cat" again (before T0249 still "dog");
#   undo-2     after another one: the typing before it is undone;
#   redo       after two Ctrl+Shift+Z: "dog" again.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(notes.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$scenario_dir/_dialog-helpers.sh"

scenario() {
  key ctrl+t
  type "one cat"
  key Return
  type "two cats and a cat"
  key Return
  type "the last cat"
  key Up
  key End
  type "s"
  key ctrl+h
  focus 'Find & Replace'
  click_in 'Find & Replace' 200 35
  type "cat"
  click_in 'Find & Replace' 200 75
  type "dog"
  click_in 'Find & Replace' 70 220
  shot message 'Replace All'
  close 'Replace All'
  close 'Find & Replace'
  editor
  shot replaced
  key ctrl+z
  shot undo
  key ctrl+z
  shot undo-2
  key ctrl+shift+z ctrl+shift+z
  shot redo
}
