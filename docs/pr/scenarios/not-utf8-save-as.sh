# Scenario: File → Save As of a large file with a byte that is not UTF-8
# (T0210): the question comes before the file dialog, and Enter answers
# Cancel, which opens no dialog. Shoot it on the branch only (shoot.sh):
# on master Save As opens the native file dialog at once, which
# shoot.sh's shims refuse.
# Steps: _not-utf8-steps.sh.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_not-utf8-steps.sh"

scenario() {
  open_large
  # File → Save As... (the fourth item).
  menu File; click 30 136
  wait_idle
  shot save-as-question '^Bytes That Are Not UTF-8$'
  focus '^Bytes That Are Not UTF-8$'; key Return
  editor
  shot after-cancel
}
