# Scenario: the line ending in the status bar and Format → Line Endings
# (T0220). A CRLF file (Windows Notepad's) shows "Windows (CRLF)" after the
# zoom; Enter types a CRLF, so it stays Windows (CRLF); the menu checks it;
# Unix (LF) converts the whole text (the tab shows unsaved changes). Then
# a narrow window: the line ending is left out before the zoom and Ln/Col.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(crlf-notes.rs)

# line_endings_menu: Format → Line Endings open (Format's third item).
line_endings_menu() {
  menu Format
  for _ in 1 2 3; do xdotool key Down; sleep 0.1; done
  xdotool key Right
  sleep 0.3
  wait_idle
}

scenario() {
  shot crlf
  # A new line at the end of line 3 ("fn main() {"), typed with Enter.
  click 600 300
  key ctrl+End
  key Return
  type "// a new line, still CRLF"
  shot crlf-enter
  line_endings_menu
  shot line-endings-menu
  # Unix (LF): the second item.
  xdotool key Down
  sleep 0.1
  xdotool key Return
  wait_idle
  shot converted-lf
  line_endings_menu
  shot line-endings-menu-lf
  key Escape Escape Escape
  xdotool windowsize "$wid" 520 400
  wait_idle
  shot narrow
}
