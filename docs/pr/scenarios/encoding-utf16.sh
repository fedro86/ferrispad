# Scenario: a UTF-16 LE file with its byte order mark (T0221), as Windows
# Notepad's "UTF-16 LE" writes it. Before: its open was refused, its bytes
# not being UTF-8. After: it opens as text, and the status bar says
# "UTF-16 LE". The fixture is generated (iconv), CRLF line endings.
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(generated-utf16le.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

utf16_fixture() {
  local f=$scenario_dir/fixtures/generated-utf16le.txt
  {
    printf '\xff\xfe'
    printf 'Notes in UTF-16 LE\r\ncafé, naïve, Übergröße\r\nПривет, 日本語, 😀\r\n' \
      | iconv -f UTF-8 -t UTF-16LE
  } > "$f"
  [ "$(head -c 2 "$f" | od -An -tx1 | tr -d ' ')" = fffe ] \
    || die "utf16 fixture: no UTF-16 LE byte order mark"
}
utf16_fixture

scenario() {
  shot opened
  if xdotool search --all --onlyvisible --pid "$pid" --name '^Error$' >/dev/null; then
    shot refused '^Error$'
    close '^Error$'
  fi
}
