# Scenario: Redo after an Undo and new typing (T0248), in a new document.
#
# "hello world" with an "a" typed before it; everything after the "a" is
# deleted, and Undo brings it back. Then "bc" is typed after the "a", and
# Redo: with the key, and from the Edit menu.
#
# Shots:
#   typed       "abchello world", after the Undo and the typing;
#   redo-key    after Ctrl+Shift+Z: the same text (before T0248 "ald");
#   redo-menu   the same steps in another tab, Redo from the Edit menu.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(notes.txt)

steps() {
  key ctrl+t
  type "hello world"
  key Home
  type "a"
  key shift+End
  key Delete
  key ctrl+z
  key Home
  key Right
  type "bc"
  wait_idle
}

scenario() {
  steps
  shot typed
  key ctrl+shift+z
  wait_idle
  shot redo-key
  steps
  menu Edit
  key Down
  key Down
  key Return
  wait_idle
  shot redo-menu
}
