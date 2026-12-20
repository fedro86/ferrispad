# Scenario: rtl-option-c-wrap.sh with word wrap off (T0224): a line wider
# than the window, right to left.
#
# Shots:
#   nowrap-rtl     after Ctrl + Right Shift;
#   nowrap-rtl-end the cursor at the long line's end.

SETTINGS_EXTRA='"word_wrap_enabled": false'
OPEN_FILES=(rtl-wrap.txt)
# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

scenario() {
  key ctrl+Shift_R
  shot nowrap-rtl
  key ctrl+Home End
  shot nowrap-rtl-end
}
