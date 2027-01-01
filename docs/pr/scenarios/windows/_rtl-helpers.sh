# Sourced by the right-to-left Windows scenarios (T0232): the app started on
# fixtures, and keys held and released one by one.
#
# Environment: THEME=light|dark (light), FONT=<a name for settings.json>
# (the default font, Courier New), FONT_SIZE (18).

# press STEP…: keys as a keyboard sends them, by scan code (SendInput), in the
# desktop session: "+rshift" down, "-rshift" up, "300" waits so many ms,
# "click" and "wheel" where the pointer is, "nudge" moves it a little, "~rshift" a held key's repeats for
# a second. (QEMU's own keyboard drops the repeats, and winvm's `key` has no
# right Shift.) It returns when the last step is done.
press_ps1() {
  cat <<'PS1'
Add-Type -Namespace T0232 -Name In -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx; public int dy; public int mouseData; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
[StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
[StructLayout(LayoutKind.Explicit, Size = 40)] public struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public MOUSEINPUT mi; [FieldOffset(8)] public KEYBDINPUT ki; }
[DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] inputs, int size);
public static void Key(ushort scan, bool up) { INPUT[] i = new INPUT[1]; i[0].type = 1; i[0].ki.wScan = scan; i[0].ki.dwFlags = 8u | (up ? 2u : 0u); SendInput(1, i, 40); }
public static void Mouse(uint flags, int data) { INPUT[] i = new INPUT[1]; i[0].mi.dwFlags = flags; i[0].mi.mouseData = data; SendInput(1, i, 40); }
public static void Move(int dx, int dy) { INPUT[] i = new INPUT[1]; i[0].mi.dwFlags = 1; i[0].mi.dx = dx; i[0].mi.dy = dy; SendInput(1, i, 40); }
'@
$codes = @{ ctrl = 0x1D; lshift = 0x2A; rshift = 0x36; s = 0x1F; esc = 0x01; k = 0x25 }
foreach ($step in $args) {
  $step = [string]$step
  if ($step -match '^\d+$') { Start-Sleep -Milliseconds ([int]$step); continue }
  if ($step -eq 'click') { [T0232.In]::Mouse(2, 0); Start-Sleep -Milliseconds 40; [T0232.In]::Mouse(4, 0) }
  elseif ($step -eq 'wheel') { [T0232.In]::Mouse(0x800, -120) }
  elseif ($step -eq 'nudge') { [T0232.In]::Move(4, 3); Start-Sleep -Milliseconds 200 }
  else {
    $scan = [uint16]$codes[$step.Substring(1)]
    if ($step[0] -eq '~') { 1..30 | ForEach-Object { [T0232.In]::Key($scan, $false); Start-Sleep -Milliseconds 33 } }
    else { [T0232.In]::Key($scan, $step[0] -eq '-') }
  }
  Start-Sleep -Milliseconds 50
}
Set-Content C:\t\pressed.txt done
PS1
}

press() {
  local i
  run 'del C:\t\pressed.txt 2>nul & ver' > /dev/null
  # Headless: a console window, also a hidden one, takes the keyboard.
  launch 'C:\Windows\System32\conhost.exe' --headless \
    'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -NoProfile \
    -ExecutionPolicy Bypass -File 'C:\t\press.ps1' "$@"
  for ((i = 0; i < 90; i++)); do
    sleep 1
    if run 'if exist C:\t\pressed.txt echo yes' | grep -q yes; then sleep 1; return 0; fi
  done
  echo "press $*: not done" >&2
  return 1
}

ctrl_rshift() { press +ctrl +rshift -rshift -ctrl; }
ctrl_lshift() { press +ctrl +lshift -lshift -ctrl; }

times() { local i k=(); for ((i = 0; i < $1; i++)); do k+=("$2"); done; key "${k[@]}"; }
line() { key ctrl+Home; (($1 == 1)) || times $(($1 - 1)) Down; key Home; }

# start_app FIXTURE…: the files from ../fixtures, the last one in front.
start_app() {
  local appdata dir mode f args=() here
  here=$(dirname "${BASH_SOURCE[0]}")
  case ${THEME:-light} in light) mode=Light ;; dark) mode=Dark ;; *) echo "THEME: light or dark" >&2; return 1 ;; esac
  appdata=$(run 'echo %APPDATA%' | tr -d '\r')
  [[ $appdata == [A-Z]:\\* ]] || { echo "no APPDATA: $appdata" >&2; return 1; }
  dir=$(mktemp -d)
  cat > "$dir/settings.json" <<JSON
{"theme_mode": "$mode", "font_size": ${FONT_SIZE:-18}, "tabs_enabled": true,
 ${FONT:+\"font\": \"$FONT\",}
 "auto_check_updates": false, "auto_check_plugin_updates": false,
 "session_restore": "Off",
 "window": {"x": 40, "y": 40, "width": 1100, "height": 700, "maximized": false}}
JSON
  put "$dir/settings.json" "$appdata\\ferrispad\\settings.json"
  press_ps1 > "$dir/press.ps1"
  put "$dir/press.ps1" 'C:\t\press.ps1'
  rm -r "$dir"
  for f in "$@"; do
    put "$here/../fixtures/$f" "C:\\t\\$f"
    args+=("C:\\t\\$f")
  done
  launch "$APP" "${args[@]}"
  wait_window 'FerrisPad' 60
  sleep 5
  # The click on the title bar leaves the keyboard in the editor.
  focus 'FerrisPad' 30
}
