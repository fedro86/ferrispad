# Shared steps of the not-utf8-*.sh scenarios (T0210): a file between the
# Large File Warning and the editable limit, whose first line holds a
# Latin-1 "é" (the byte E9, not UTF-8). The streaming load opens it and
# shows the byte as U+FFFD. Before T0210 nothing said so, and File → Save
# wrote EF BF BD over it without a word; now a toast says so at the open,
# and Save asks first. The fixture is generated (about 1.1 MB, over the
# 1 MB warning set below), and opened from the run's own copy (shoot.sh):
# a save on master changes that copy, never the repository's file. Menu
# items are clicked at their measured places (File menu, 16 px font).
# NOT_UTF8_FIXTURE names the fixture, NOT_UTF8_NUL adds a NUL byte.
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 2'
: "${NOT_UTF8_FIXTURE:=generated-not-utf8.txt}"
OPEN_FILES=("$NOT_UTF8_FIXTURE")

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

not_utf8_fixture() {
  local f=$scenario_dir/fixtures/$NOT_UTF8_FIXTURE
  {
    printf 'Order 4821 from Milano: un caff\xe9, due cornetti\n'
    [ -z "${NOT_UTF8_NUL:-}" ] || printf 'Port: 64839\0 [after NUL]\n'
    { yes 'a line of plain text 0123456789' || true; } | head -c 1100000
  } > "$f"
  [ "$(wc -c < "$f")" -gt 1048576 ] || die "not-utf8 fixture: not over 1 MB"
}
not_utf8_fixture

# The Large File Warning (420x142 with a short name, larger with a long
# one): Open is its rightmost button, 57 px from its right edge and 30 px
# from its bottom.
open_large() {
  local WIDTH HEIGHT
  eval "$(xdotool getwindowgeometry --shell "$(window_of '^Large File Warning$')" | grep -E '^(WIDTH|HEIGHT)=')"
  click_in '^Large File Warning$' $((WIDTH - 57)) $((HEIGHT - 30))
  wait_idle
}
