# Windows scenario: the encoding in the status bar, File → Reopen with
# Encoding and File → Save with Encoding (T0221), on a file in Windows'
# "ANSI" code page.
#
# Run it in the winvm test VM (.agents/skills/winvm), with a Windows build
# of FerrisPad, e.g. CI's x64 build of the branch (winvm.sh fetch-build):
#
#   W=.agents/skills/winvm/winvm.sh
#   THEME=dark $W scenario docs/pr/scenarios/windows/encoding.sh \
#       <outdir> --app <FerrisPad.exe>
#
# Windows PowerShell 5.1 writes C:\t\ansi.txt with [Text.Encoding]::Default,
# the system's ANSI code page (Windows-1252 on an English Windows), as
# Notepad's "ANSI" does; its bytes are printed. Shots:
#   notepad-ansi   the file in Windows Notepad, which names its encoding;
#   opened         FerrisPad opens it: "UTF-8 (invalid bytes)", the toast;
#   reopened       File → Reopen with Encoding → Windows-1252: the text
#                  right, "Windows-1252";
#   save-menu      File → Save with Encoding open;
#   utf16          after Save with Encoding → UTF-16 LE (bytes printed);
#   notepad-utf16  the file in Notepad again, which reads it as UTF-16 LE.

# The pointer out of the shots (see zoom.sh).
park() { move 0 799; sleep 1; }

# bytes FILE: the file's bytes in hex, on one line.
bytes() {
  run "powershell -NoProfile -Command \"[BitConverter]::ToString([IO.File]::ReadAllBytes('$1'))\"" | tr -d '\r'
}

# file_item N [RIGHT]: FerrisPad's File menu (maximized: the menu bar's
# first item), its Nth item highlighted, its submenu opened with RIGHT.
file_item() {
  click "${MENU_X:-22}" "${MENU_Y:-42}"
  sleep 1
  local i
  for ((i = 0; i < $1; i++)); do key down; done
  if [ "${2:-}" = RIGHT ]; then key right; fi
  sleep 1
}

scenario() {
  local theme=${THEME:-light} mode appdata dir hex
  case $theme in light) mode=Light ;; dark) mode=Dark ;; *) echo "THEME: light or dark" >&2; return 1 ;; esac
  echo "== theme $theme"

  appdata=$(run 'echo %APPDATA%' | tr -d '\r')
  [[ $appdata == [A-Z]:\\* ]] || { echo "no APPDATA: $appdata" >&2; return 1; }
  run 'mkdir C:\t 2>nul' || true
  # "Order 4821: un caffè, 3,50 €" and "naïve résumé", CRLF, in the ANSI
  # code page. The non-ASCII characters by number: the command line stays
  # ASCII.
  run "powershell -NoProfile -Command \"\$s = 'Order 4821: un caff' + [char]0xE8 + ', 3,50 ' + [char]0x20AC + [char]13 + [char]10 + 'na' + [char]0xEF + 've r' + [char]0xE9 + 'sum' + [char]0xE9 + [char]13 + [char]10; [IO.File]::WriteAllText('C:\\t\\ansi.txt', \$s, [Text.Encoding]::Default)\""
  hex=$(bytes 'C:\t\ansi.txt')
  echo "ansi.txt: $hex"
  [[ $hex == *-E8-* && $hex == *-80-* ]] || { echo "not written in Windows-1252" >&2; return 1; }

  launch 'C:\Windows\notepad.exe' 'C:\t\ansi.txt'
  wait_window 'Notepad' 60
  sleep 5
  focus 'Notepad' 30
  key super+up
  sleep 3
  park
  shot notepad-ansi
  key alt+f4
  sleep 3

  dir=$(mktemp -d)
  cat > "$dir/settings.json" <<EOS
{"theme_mode": "$mode", "font_size": 16, "tabs_enabled": true,
 "auto_check_updates": false, "auto_check_plugin_updates": false,
 "session_restore": "Off",
 "window": {"x": 40, "y": 40, "width": 900, "height": 600, "maximized": false}}
EOS
  put "$dir/settings.json" "$appdata\\ferrispad\\settings.json"

  launch "$APP" 'C:\t\ansi.txt'
  wait_window 'FerrisPad' 60
  sleep 2
  focus 'FerrisPad' 30
  key super+up
  sleep 2
  park
  shot opened
  # File: New, Open..., Open Recent, Save, Save As..., Save with Encoding,
  # Reload, Reload All, Reopen with Encoding (the ninth); Windows-1252 is
  # its fourth encoding.
  file_item 9 RIGHT
  key down down down ret
  sleep 2
  park
  shot reopened
  echo "after Reopen with Encoding: $(bytes 'C:\t\ansi.txt')"
  # No park here: moving the pointer off the menu takes its highlight away,
  # and the keys would then walk the File menu instead.
  file_item 6 RIGHT
  shot save-menu
  # UTF-16 LE: the third item (UTF-8, UTF-8 with BOM, UTF-16 LE).
  key down down ret
  sleep 2
  park
  shot utf16
  echo "after Save with Encoding UTF-16 LE: $(bytes 'C:\t\ansi.txt')"
  close 'FerrisPad'
  sleep 3

  launch 'C:\Windows\notepad.exe' 'C:\t\ansi.txt'
  wait_window 'Notepad' 60
  sleep 5
  focus 'Notepad' 30
  key super+up
  sleep 3
  park
  shot notepad-utf16
  key alt+f4
  sleep 2
}
