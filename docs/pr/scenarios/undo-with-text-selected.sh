# Scenario: Undo from the Edit menu with text selected (T0256), in a new
# document.
#
# "one three", then "two " typed before "three", which is then selected. Edit >
# Undo takes "two " out.
#
# Shots:
#   undo    after the Undo: nothing is selected, as with Ctrl+Z (before T0242
#           "three" stays selected);
#   typed   after a "q": "one qthree" (before T0242 "one q").

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(notes.txt)

scenario() {
  key ctrl+t
  type "one three"
  key Home
  key ctrl+Right
  type "two "
  key shift+End
  menu Edit
  key Down
  key Return
  wait_idle
  shot undo
  type "q"
  wait_idle
  shot typed
}
