# Shared steps of the lines-past-end*.sh and lines-partly-past-end.sh
# scenarios (T0215): the generated 200,000-line log over a 1 MB editable
# limit, and Open Lines FIRST-LAST in the File Too Large dialog. Fixture
# and settings: _partial-save-steps.sh.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_partial-save-steps.sh"

# open_lines FIRST LAST: fill the dialog's two fields, then Open Lines
# (450x298: the button and the fields at y 209-239).
open_lines() {
  click_in '^File Too Large$' 160 224
  key ctrl+a
  type "$1"
  key Tab
  key ctrl+a
  type "$2"
  shot asked '^File Too Large$'
  click_in '^File Too Large$' 50 224
  wait_idle
}
# The Error dialog if the app shows one, then the main window.
shot_result() {
  if xdotool search --all --onlyvisible --pid "$pid" --name '^Error$' >/dev/null 2>&1; then
    shot message '^Error$'
    close '^Error$'
  fi
  shot result
}
