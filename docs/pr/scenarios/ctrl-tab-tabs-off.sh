# Scenario: Ctrl+Tab with tabs off (T0156). File → Next Tab and Previous
# Tab are disabled, so Ctrl+Tab has nothing to do. It must not type a tab,
# and the editor keeps the keyboard: the "x" typed after it lands at the
# start of the first line. Before T0156, the line read "<tab><tab>x". A
# plain Tab after it still indents: "x<tab>y", before and after.

SETTINGS_EXTRA='"tabs_enabled": false, "session_restore": "Off"'
OPEN_FILES=(hello.rs)

scenario() {
  click 300 140; key ctrl+Home
  key ctrl+Tab
  key ctrl+shift+Tab
  type 'x'
  key Tab
  type 'y'
  shot after-ctrl-tab
}
