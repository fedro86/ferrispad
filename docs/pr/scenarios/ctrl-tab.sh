# Scenario: Ctrl+Tab and Ctrl+Shift+Tab with the editor focused (T0156).
#
# Two files open on the command line; a click puts the keyboard in the
# editor, at the start of hello.rs. Before T0156 Ctrl+Tab typed a tab there
# and the first tab stayed active. After, Ctrl+Tab activates notes.txt and
# Ctrl+Shift+Tab goes back to hello.rs, its text unchanged.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(hello.rs notes.txt)

scenario() {
  click 300 140; key ctrl+Home
  shot start
  key ctrl+Tab
  shot after-ctrl-tab
  key ctrl+shift+Tab
  shot after-ctrl-shift-tab
}
