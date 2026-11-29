# Scenario: five tabs, then the main window made narrower and shorter, then
# wider again (T0142). On X11 the event loop runs during a resize, so before
# and after T0142 must look the same here: this guards against a regression.
# The macOS live resize it fixes cannot be reproduced under Xvfb.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(hello.rs editor.rs notes.txt todo.md sample.ps1)

scenario() {
  shot wide
  xdotool windowsize "$wid" 620 480; wait_idle
  shot narrow
  xdotool windowsize "$wid" 1100 740; wait_idle
  shot wide-again
}
