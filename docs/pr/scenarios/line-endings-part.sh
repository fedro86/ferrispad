# Scenario: a part of a CRLF file (T0220). A generated 1.5 MB CRLF log over
# the 1 MB editable limit opens its tail (Open Tail of the File Too Large dialog);
# the status bar names the tail's line ending, and Format → Line Endings →
# Unix (LF) is refused with a message: a part's save writes back only its
# own lines. Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 1'
OPEN_FILES=(generated-crlf.log)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

crlf_fixture() {
  local f=$scenario_dir/fixtures/generated-crlf.log
  if [ "$(stat -c %s "$f" 2>/dev/null)" != 1500000 ]; then
    { yes $'a CRLF log line of plain text 0123456789\r' || true; } | head -c 1500000 > "$f"
  fi
  [ "$(wc -c < "$f")" = 1500000 ] || die "CRLF fixture: not 1500000 bytes"
}
crlf_fixture

scenario() {
  # The File Too Large dialog (450x298): "Open Tail" at y 169-199.
  click_in '^File Too Large$' 225 184
  wait_idle
  shot tail
  menu Format
  for _ in 1 2 3; do xdotool key Down; sleep 0.1; done
  xdotool key Right
  sleep 0.3
  xdotool key Down
  sleep 0.1
  xdotool key Return
  wait_idle
  shot refused '^Line Endings$'
}
