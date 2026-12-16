# Scenario: the tail of a large log opened, then another program appends
# lines to the file, and the window gets the focus again (T0209). The tab
# has no edits, so it reloads without asking. Before: a part had no file
# time to compare, so the tab kept the old lines. After: it shows the
# appended lines. The focus goes to the Find dialog and back to the main
# window (no window manager: xdotool). Fixture: _partial-save-steps.sh.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_partial-save-steps.sh"

scenario() {
  # The File Too Large dialog (450x298): "Open Tail" at y 169-199.
  click_in '^File Too Large$' 225 184
  wait_idle
  click 120 111; key ctrl+End
  shot opened
  seq -f 'appended %g by another program' 1 5 >> "$work/files/generated-app-log.txt"
  key ctrl+f
  wait_idle
  close '^Find'
  editor
  wait_idle
  key ctrl+End
  shot reloaded
}
