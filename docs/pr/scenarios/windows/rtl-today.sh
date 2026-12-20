# Windows scenario: how FerrisPad draws right-to-left text today, next to
# Windows Notepad's left-to-right and right-to-left reading orders (T0222,
# a study). The same fixture and steps as docs/pr/scenarios/rtl-today.sh.
#
# Run it in the winvm test VM (.agents/skills/winvm) with a Windows build
# of FerrisPad, e.g. the native ARM64 one of a branch's release.yml run:
#
#   W=.agents/skills/winvm/winvm.sh
#   WINVM_FETCH_WORKFLOW=release.yml WINVM_FETCH_ARTIFACT=windows-bin-arm64 \
#       $W fetch-build ticket/T0222 /tmp/fp-branch
#   $W scenario docs/pr/scenarios/windows/rtl-today.sh <outdir> \
#       --app /tmp/fp-branch/<artifact>/FerrisPad-<v>-windows-arm64.exe
#
# PROBE=1 runs the throwaway probe build of proto/T0222-shift-keys instead
# (never merged): it presses Ctrl + Right Shift, Ctrl + Left Shift and Right
# Shift alone and prints the probe's %TEMP%\t0222-keys.log.
#
# winvm's `key` has no right-hand Shift, so the Shift presses come from
# keys.ps1 below: SendInput with the keys' hardware scan codes (Ctrl 0x1D,
# Left Shift 0x2A, Right Shift 0x36), as a keyboard sends them. It runs in
# the desktop session (launch), hidden; SendInput goes to the foreground
# window, which `focus` made FerrisPad or Notepad.
#
# Shots (the guest's 1280x800 screen):
#   rtl-plain .. cursor-latin-mixed  as in rtl-today.sh;
#   notepad-ltr     Notepad with the fixture, as opened;
#   notepad-rtl     Notepad after Ctrl + Right Shift;
#   probe           (PROBE=1) the probe's title after the presses.

keys_ps1() {
  cat <<'PS1'
param([string]$Combo)
Add-Type -Namespace T0222 -Name Kbd -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
[StructLayout(LayoutKind.Explicit, Size = 40)] public struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public KEYBDINPUT ki; }
[DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] inputs, int size);
public static void Scan(ushort scan, bool up) {
  INPUT[] i = new INPUT[1]; i[0].type = 1; i[0].ki.wScan = scan; i[0].ki.dwFlags = 0x0008u | (up ? 0x0002u : 0u);
  SendInput(1, i, System.Runtime.InteropServices.Marshal.SizeOf(typeof(INPUT)));
  System.Threading.Thread.Sleep(80);
}
'@
$codes = @{ ctrl = 0x1D; lshift = 0x2A; rshift = 0x36 }
$keys = $Combo.Split('+') | ForEach-Object { [uint16]$codes[$_] }
foreach ($k in $keys) { [T0222.Kbd]::Scan($k, $false) }
[array]::Reverse($keys)
foreach ($k in $keys) { [T0222.Kbd]::Scan($k, $true) }
PS1
}

# press COMBO: ctrl+rshift, ctrl+lshift, rshift…
press() {
  launch 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -NoProfile \
    -ExecutionPolicy Bypass -WindowStyle Hidden -File 'C:\t\keys.ps1' "$1"
  sleep 4
}

line() {
  local n=$1 keys=(ctrl+Home) i
  for ((i = 1; i < n; i++)); do keys+=(Down); done
  key "${keys[@]}" Home
}
right() { local k=() i; for ((i = 0; i < $1; i++)); do k+=(Right); done; key "${k[@]}"; }
sright() { local k=() i; for ((i = 0; i < $1; i++)); do k+=(shift+Right); done; key "${k[@]}"; }

scenario() {
  local appdata dir
  appdata=$(run 'echo %APPDATA%' | tr -d '\r')
  [[ $appdata == [A-Z]:\\* ]] || { echo "no APPDATA: $appdata" >&2; return 1; }
  run 'mkdir C:\t 2>nul & echo ok'
  dir=$(mktemp -d)
  keys_ps1 > "$dir/keys.ps1"
  put "$dir/keys.ps1" 'C:\t\keys.ps1'
  put "$(dirname "${BASH_SOURCE[0]}")/../fixtures/rtl-mixed.txt" 'C:\t\rtl-mixed.txt'
  cat > "$dir/settings.json" <<JSON
{"theme_mode": "Light", "font_size": 18, "tabs_enabled": true,
 "auto_check_updates": false, "auto_check_plugin_updates": false,
 "window": {"x": 40, "y": 40, "width": 1100, "height": 700, "maximized": false}}
JSON
  put "$dir/settings.json" "$appdata\\ferrispad\\settings.json"

  launch "$APP" 'C:\t\rtl-mixed.txt'
  wait_window 'FerrisPad|T0222' 60
  sleep 5
  focus 'FerrisPad|T0222' 30
  # The click on the title bar leaves the keyboard in the editor.
  if [[ ${PROBE:-} == 1 ]]; then
    press ctrl+rshift
    press ctrl+lshift
    press rshift
    shot probe
    echo "---- %TEMP%\\t0222-keys.log"
    run 'type %TEMP%\t0222-keys.log'
    echo "----"
    return 0
  fi
  key ctrl+Home
  shot rtl-plain
  line 2; right 3
  shot cursor-ar-3
  key End
  shot cursor-ar-end
  line 2; sright 5
  shot select-ar-word
  line 3; right 4; sright 16
  shot select-ar-mixed
  line 5; sright 8
  shot select-he-mixed
  line 6; key End shift+Left shift+Left shift+Left shift+Left
  shot select-fa-digits
  line 8; right 8
  shot cursor-latin-mixed
  close 'FerrisPad'
  sleep 3

  launch 'C:\Windows\System32\notepad.exe' 'C:\t\rtl-mixed.txt'
  wait_window 'Notepad' 60
  sleep 5
  focus 'Notepad' 30
  shot notepad-ltr
  press ctrl+rshift
  shot notepad-rtl
  press ctrl+lshift
  shot notepad-ltr-again
}
