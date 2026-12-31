# Scenario: Redo in a text field after an Undo and new changes (T0264).
#
# In the Find field: "hello", an "X" typed before the last two letters, and
# Undo. Then Backspace at the end, and Redo. One Backspace, not the four of
# the ticket's example, with which FerrisPad could crash before T0264. End
# comes before every shot: the cursor would hide a thin letter.
#
# Shots:
#   undone    "hello", after the Undo;
#   redo      after Backspace and Ctrl+Shift+Z: "hell" (before T0264 "helXl");
#   redo-2    after "ing", Ctrl+Z and Ctrl+Shift+Z: "helling", undone and redone.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(notes.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$scenario_dir/_dialog-helpers.sh"

scenario() {
  key ctrl+f
  focus 'Find'
  click_in 'Find' 200 35
  type "hello"
  key Left Left
  type "X"
  key ctrl+z End
  shot undone 'Find'
  key BackSpace ctrl+shift+z End
  shot redo 'Find'
  type "ing"
  key ctrl+z ctrl+shift+z End
  shot redo-2 'Find'
}
