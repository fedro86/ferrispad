# Scenario: five tabs, then the window squeezed to 200 and 140 px wide
# (T0143). Xvfb has no window manager, so the window's size range is not
# enforced here: the shots show the tab bar's own guard, which drops tabs
# and then arrows from view instead of drawing them over each other, as with
# a window manager that ignores the minimum.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(hello.rs editor.rs notes.txt todo.md sample.ps1)

scenario() {
  xdotool windowsize "$wid" 200 300; wait_idle
  shot w200
  xdotool windowsize "$wid" 140 300; wait_idle
  shot w140
}
