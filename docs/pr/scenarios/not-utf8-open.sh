# Scenario: a large file with a byte that is not UTF-8 (T0210), opened,
# then one character typed and File → Save. Before: no word at the open,
# and the save wrote EF BF BD over the byte. After: a toast at the open,
# and the save asks first (the question is shot, then answered with
# Enter, which is Cancel: the tab stays modified and nothing is written).
# Steps: _not-utf8-steps.sh.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_not-utf8-steps.sh"

scenario() {
  open_large
  # The toast lasts 4 s: shoot as soon as the window is idle.
  shot opened
  click 120 111; key ctrl+Home; type 'x'
  # File → Save (the third item).
  menu File; click 21 112
  wait_idle
  if xdotool search --all --onlyvisible --pid "$pid" --name '^Bytes That Are Not UTF-8$' >/dev/null; then
    shot save-question '^Bytes That Are Not UTF-8$'
    focus '^Bytes That Are Not UTF-8$'; key Return
    editor
  fi
  shot after-save
}
