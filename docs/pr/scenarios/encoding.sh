# Scenario: a Windows-1252 file (T0221), as Notepad's "ANSI" writes it on a
# Western system. Before: its open was refused ("stream did not contain
# valid UTF-8"). After: it opens with each byte that is not UTF-8 shown as
# U+FFFD, the status bar says "UTF-8 (invalid bytes)" and a toast points at
# File → Reopen with Encoding. Then that submenu, Windows-1252 (the text is
# right, the status bar says "Windows-1252"), a "→" typed and File → Save
# refused with a message that names it, File → Save with Encoding, and a
# narrow window, then a narrower one (the encoding is left out first). The fixture is generated
# and opened from the run's own copy (shoot.sh): a save changes that copy,
# never the repository's file. Menu items are reached with the arrow keys.
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(generated-windows-1252.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

windows_1252_fixture() {
  local f=$scenario_dir/fixtures/generated-windows-1252.txt
  printf 'Order 4821 from Milano: un caff\xe9, due cornetti\r\nPrice: 3,50 \x80 \x96 \x93thanks\x94\r\nna\xefve r\xe9sum\xe9, \xdcbergr\xf6\xdfe\r\n' > "$f"
  [ "$(head -c 32 "$f" | tail -c 1 | od -An -tx1 | tr -d ' ')" = e9 ] \
    || die "windows-1252 fixture: byte 32 is not the Windows-1252 é"
}
windows_1252_fixture

# file_item N: File's Nth item highlighted (1 is New), and with RIGHT its
# submenu opened.
file_item() {
  menu File
  for _ in $(seq "$1"); do xdotool key Down; sleep 0.1; done
  if [ "${2:-}" = RIGHT ]; then xdotool key Right; sleep 0.3; fi
  wait_idle
}

scenario() {
  # The toast lasts 4 s: shoot as soon as the window is idle.
  shot opened
  if xdotool search --all --onlyvisible --pid "$pid" --name '^Error$' >/dev/null; then
    # Before T0221: the open was refused; nothing more to show.
    shot refused '^Error$'
    close '^Error$'
    return
  fi
  # File: New, Open..., Open Recent, Save, Save As..., Save with Encoding,
  # Reload, Reload All, Reopen with Encoding (the ninth).
  file_item 9 RIGHT
  shot reopen-menu
  # Windows-1252: the fourth encoding.
  for _ in 1 2 3; do xdotool key Down; sleep 0.1; done
  xdotool key Return
  wait_idle
  shot reopened
  # "→" at the start of the text, then File → Save (the fourth item).
  click 300 60; key ctrl+Home; type '→ '
  file_item 4
  xdotool key Return
  wait_idle
  if xdotool search --all --onlyvisible --pid "$pid" --name '^Error$' >/dev/null; then
    shot save-refused '^Error$'
    close '^Error$'
    editor
  fi
  key ctrl+z
  file_item 6 RIGHT
  shot save-menu
  key Escape Escape Escape
  xdotool windowsize "$wid" 520 400
  wait_idle
  shot narrow
  xdotool windowsize "$wid" 420 400
  wait_idle
  shot narrower
}
