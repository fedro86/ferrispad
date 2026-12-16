# Scenario: Open Lines on a file too large to edit whole, with CRLF line
# endings and a Latin-1 "é" on its first line (T0208). Lines 2-10000 are
# all UTF-8: before the fix, Open Lines read the whole file up to line
# 10000 as UTF-8 and refused it for the "é" on line 1; now they open, each
# line with its CRLF ending. latin1-lines-refused.sh asks for lines
# 1-10000, whose own bytes are not UTF-8: refused before and after, with
# the new message. The fixture is generated: about 2.4 MB, over the 1 MB
# editable limit set below. Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 1'
OPEN_FILES=(generated-latin1-lines.txt)
LATIN1_FIRST=${LATIN1_FIRST:-2}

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
  # The File Too Large dialog (450x298): its fourth row, at y 209-239,
  # holds "Open Lines:" (x 15 to at least 115), then the start line field
  # (80 px wide, "1") and the end line field ("10000").
  if [ "$LATIN1_FIRST" != 1 ]; then
    click_in '^File Too Large$' 160 224
    key End
    key BackSpace
    type "$LATIN1_FIRST"
  fi
  click_in '^File Too Large$' 50 224
  wait_idle
  shot opened
}
