# Scenario: a large file whose 1 MiB block boundary falls inside a
# character (T0207). The streaming load reads it in 1 MiB blocks; before
# the fix each block was decoded on its own, so the "è" that crosses the
# boundary showed as "��". The fixture is generated: 32 767 lines of
# ASCII (1 048 544 bytes), then a line whose "è" starts at byte 1 048 575,
# so the boundary cuts it after its first byte. A 1 MB warning threshold
# sends it through the Large File Warning and the streaming load.
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 2'
OPEN_FILES=(generated-split-char.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

split_fixture() {
  local f=$scenario_dir/fixtures/generated-split-char.txt
  { yes 'a line of plain text 0123456789' || true; } | head -c 1048544 > "$f"
  # 31 ASCII bytes, then the "è" across the boundary at byte 1 048 576.
  printf 'Order 4821 from Milano: un caff\xc3\xa8, due cornetti\n' >> "$f"
  printf 'Prezzo: 5 \xe2\x82\xac, citt\xc3\xa0: Torino \xf0\x9f\x98\x80\n' >> "$f"
  printf 'Last line.\n' >> "$f"
  [ "$(head -c 1048576 "$f" | tail -c 1 | od -An -tx1 | tr -d ' ')" = c3 ] \
    || die "split-char fixture: byte 1048576 is not the first byte of è"
}
split_fixture

scenario() {
  # The Large File Warning (420x142): Open is its rightmost button (Enter
  # would pick Cancel, the middle one).
  click_in '^Large File Warning$' 363 112
  wait_idle
  # A click gives the editor the keyboard (no window manager here).
  click 400 300
  key ctrl+End
  wait_idle
  shot opened
}
