# Scenario: Open Lines on a file too large to edit whole, with CRLF line
# endings and a Latin-1 "é" on its first line (T0208). Before the fix,
# Open Lines read the file as UTF-8 lines and refused it with "Failed to
# read file chunk"; now lines 1-10000 open, the "é" shown as "�", each
# line with its CRLF ending, as a whole open shows them. The fixture is
# generated: about 2.7 MB, over the 1 MB editable limit set below.
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 1'
OPEN_FILES=(generated-latin1-lines.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

latin1_fixture() {
  local f=$scenario_dir/fixtures/generated-latin1-lines.txt
  printf 'Order 4821, caf\xe9 in Latin-1\r\n' > "$f"
  seq -f 'line %06g of a file with Windows line endings' 2 50000 \
    | sed 's/$/\r/' >> "$f"
  [ "$(head -c 16 "$f" | tail -c 1 | od -An -tx1 | tr -d ' ')" = e9 ] \
    || die "latin1-lines fixture: byte 16 is not the Latin-1 é"
  [ "$(wc -c < "$f")" -gt 1048576 ] || die "latin1-lines fixture: not over 1 MB"
}
latin1_fixture

scenario() {
  # The File Too Large dialog (450x298): "Open Lines:" is the first widget
  # of its fourth row, at y 209-239; its fields hold 1 and 10000.
  click_in '^File Too Large$' 50 224
  wait_idle
  shot opened
}
