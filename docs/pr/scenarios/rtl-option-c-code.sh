# Scenario: highlighting colours, tabs and a selection inside right-to-left
# runs, in a right-to-left paragraph (T0224, a spike of option C).
#
# fixtures/rtl-code.rs: Rust with an Arabic comment, an Arabic string, tabs
# and Persian digits, highlighted by syntect.
#
# Shots:
#   code-ltr       as opened (left to right, the patched layout for the
#                  lines with Arabic);
#   code-rtl       after Ctrl + Right Shift;
#   code-rtl-sel   line 3, 6 characters selected from inside the string.

SETTINGS_EXTRA=""
OPEN_FILES=(rtl-code.rs)
# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

scenario() {
  shot code-ltr
  key ctrl+Shift_R
  shot code-rtl
  key ctrl+Home Down Down Home
  local i
  for ((i = 0; i < 11; i++)); do key Left; done
  for ((i = 0; i < 6; i++)); do key shift+Left; done
  shot code-rtl-sel
}
