# Scenario: a minified JSON of one line of 20 KB, word wrap off, and one click
# far along it (T0237). Before, FLTK measured the line from its start for each
# letter up to the click: the shot is taken after 8 seconds, with the window
# still frozen. After, the cursor is where the click was.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/long-line-click.sh <outdir>
#
# Shots:
#   long-line-end     the cursor at the end of the line (End);
#   long-line-click   8 seconds after a click in the middle of the window.

SETTINGS_EXTRA='"word_wrap_enabled": false, "session_restore": "Off"'
OPEN_FILES=(generated-long-line.json)

long_line() {
  local i
  printf '['
  for ((i = 1000; i < 1540; i++)); do
    printf '{"id":%d,"name":"item %d","ok":true},' "$i" "$i"
  done
  printf '{}]\n'
}
long_line > "$(dirname "${BASH_SOURCE[0]}")/fixtures/generated-long-line.json"

scenario() {
  key ctrl+Home End
  shot long-line-end
  # Not `click`: it waits until the app is idle, half a minute or more before.
  point 600 83
  xdotool click 1
  sleep 8
  shot long-line-click
}
