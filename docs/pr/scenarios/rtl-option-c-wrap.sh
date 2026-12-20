# Scenario: a long Arabic paragraph with word wrap, right to left (T0224,
# a spike of option C).
#
# fixtures/rtl-wrap.txt: one long Arabic line with "FerrisPad" and "2026"
# in it, then a short Hebrew line. Word wrap is on (the default).
#
# Shots:
#   wrap-ltr       as opened;
#   wrap-rtl       after Ctrl + Right Shift;
#   wrap-rtl-end   the cursor at the paragraph's end (from the Hebrew
#                  line's start, Right: one character back in reading
#                  order).

SETTINGS_EXTRA=""
OPEN_FILES=(rtl-wrap.txt)
# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

scenario() {
  shot wrap-ltr
  key ctrl+Shift_R
  shot wrap-rtl
  key ctrl+End Up Home Right
  shot wrap-rtl-end
}
