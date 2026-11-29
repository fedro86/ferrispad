# Scenario: a font size typed digit by digit (T0145).
#
# File → Settings…, Font Size: select all and type "18" (master turned the
# "1" into "6" at once). Then type "3" and press Tab: leaving the field
# applies the 6–96 range, so it reads "6". Then Change… opens the font
# picker, where "18" is typed the same way and the preview follows.
# Coordinates: the Settings dialog at font 16 (settings.sh).

SETTINGS_EXTRA=""
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

scenario() {
  editor; menu File; click 40 328
  click_in '^Settings$' 60 369
  key ctrl+a; type 18; wait_idle
  shot settings-typed-18 '^Settings$'
  key ctrl+a; type 3; key Tab; wait_idle
  shot settings-left-3 '^Settings$'
  click_in '^Settings$' 254 308
  click_in '^Choose Font$' 414 67
  key ctrl+a; type 18; wait_idle
  shot picker-typed-18 '^Choose Font$'
  close '^Choose Font$'; close '^Settings$'
}
