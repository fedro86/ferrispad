# Windows scenario: the line ending in the status bar and Format → Line
# Endings (T0220), on a file Windows Notepad wrote.
#
# Run it in the winvm test VM (.agents/skills/winvm), with a Windows build
# of FerrisPad, e.g. the ARM64 one of a build-only release.yml run on the
# branch:
#
#   W=.agents/skills/winvm/winvm.sh
#   THEME=dark WINVM_MEM=4G $W scenario docs/pr/scenarios/windows/line-endings.sh \
#       <outdir> --app <FerrisPad-…-windows-arm64.exe>
#
# Notepad writes C:\t\notepad.txt (three typed lines; its bytes are
# printed, to show the CRLFs), then FerrisPad opens it. Shots:
#   notepad          the file in Notepad, saved;
#   narrow-crlf      a 640x520 FerrisPad window: "Windows (CRLF)";
#   narrow-enter     after Enter and a typed line: still Windows (CRLF);
#   max-crlf         maximized (super+Up);
#   max-menu         Format → Line Endings open, Windows (CRLF) checked;
#   max-lf           after Unix (LF): "Unix (LF)", the tab modified;
#   new-tab          a new tab (the tab bar's "+"): Windows (CRLF), the
#                    platform's.
# The bytes FerrisPad saves are printed after Ctrl+S (a file that exists,
# so no dialog): LF only.

# The pointer out of the shots (see zoom.sh).
park() { move 0 799; sleep 1; }

# bytes FILE: the file's bytes in hex, on one line.
bytes() {
  run "powershell -NoProfile -Command \"[BitConverter]::ToString([IO.File]::ReadAllBytes('$1'))\"" | tr -d '\r'
}

# FerrisPad's menu bar, maximized: Format is the fourth item. Opens
# Format → Line Endings by the keyboard from there.
line_endings_menu() {
  click "$1" "$2"
  sleep 1
  key down down down right
  sleep 1
}

scenario() {
  local theme=${THEME:-light} mode appdata dir hex
  case $theme in light) mode=Light ;; dark) mode=Dark ;; *) echo "THEME: light or dark" >&2; return 1 ;; esac
  echo "== theme $theme"

  appdata=$(run 'echo %APPDATA%' | tr -d '\r')
  [[ $appdata == [A-Z]:\\* ]] || { echo "no APPDATA: $appdata" >&2; return 1; }
  run 'mkdir C:\t 2>nul & type nul > C:\t\notepad.txt' || true

  # Notepad writes the file.
  launch 'C:\Windows\notepad.exe' 'C:\t\notepad.txt'
  wait_window 'Notepad' 60
  sleep 5
  focus 'Notepad' 30
  type_text 'Written by Windows Notepad.'
  key ret
  type_text 'Its lines end with CRLF.'
  key ret
  type_text 'Third line.'
  key ctrl+s
  sleep 3
  park
  shot notepad
  key alt+f4
  sleep 3
  hex=$(bytes 'C:\t\notepad.txt')
  echo "notepad.txt: $hex"
  [[ $hex == *0D-0A* ]] || { echo "Notepad wrote no CRLF" >&2; return 1; }

  dir=$(mktemp -d)
  cat > "$dir/settings.json" <<EOS
{"theme_mode": "$mode", "font_size": 16, "tabs_enabled": true,
 "auto_check_updates": false, "auto_check_plugin_updates": false,
 "session_restore": "Off",
 "window": {"x": 40, "y": 40, "width": 640, "height": 520, "maximized": false}}
EOS
  put "$dir/settings.json" "$appdata\\ferrispad\\settings.json"

  launch "$APP" 'C:\t\notepad.txt'
  wait_window 'FerrisPad' 60
  sleep 5
  focus 'FerrisPad' 30
  park
  shot narrow-crlf
  key ctrl+end ret
  type_text 'Typed in FerrisPad, after Enter.'
  sleep 1
  park
  shot narrow-enter
  focus 'FerrisPad' 30
  key super+up
  sleep 3
  park
  shot max-crlf
  line_endings_menu "${MENU_X:-160}" "${MENU_Y:-42}"
  shot max-menu
  key down ret
  sleep 2
  park
  shot max-lf
  key ctrl+s
  sleep 2
  echo "after Unix (LF) and Ctrl+S: $(bytes 'C:\t\notepad.txt')"
  # A new tab, by the tab bar's "+" (maximized: its right end).
  click "${PLUS_X:-1258}" "${PLUS_Y:-76}"
  sleep 2
  park
  shot new-tab
}
