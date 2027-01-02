# Scenario: a file with Windows line endings (T0278), "hello" and "world".
# The status bar tells what the text does not show: the column counts the CR
# that the cursor has passed, and "Mixed" says that a line ending is broken.
#
# Shots:
#   end         the End key: Col 6 (before T0278 Col 7, at the same place);
#   selected    Shift+End from the start: 5 characters (before, 6);
#   typed       End, then X: Windows (CRLF) (before, Mixed);
#   new-line    End, Enter, X: the same;
#   joined      Backspace at the start of line 2: the same.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(crlf-hello.txt)

scenario() {
  key ctrl+Home
  key End
  shot end
  key Home
  key shift+End
  shot selected
  key End
  type "X"
  shot typed
  key ctrl+z
  key ctrl+Home
  key End
  key Return
  type "X"
  shot new-line
  key ctrl+z
  key ctrl+z
  key ctrl+Home
  key Down
  key BackSpace
  shot joined
}
