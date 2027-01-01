# Windows scenario: Ctrl + Shift + Esc (Task Manager) and a Ctrl + Shift + key
# that another program registered for the whole system leave the reading order
# as it is (T0257).
#
#   W=.agents/skills/winvm/winvm.sh
#   $W scenario docs/pr/scenarios/windows/task-manager-keys.sh <outdir> --app <FerrisPad.exe>
#
# Shots. The status bar says "Right to Left", or nothing for the default:
#   1-right-esc        Ctrl + Right Shift + Esc, Task Manager closed again: the
#                      default;
#   2-right-esc-shift-first   the same, Shift up before Esc: the default;
#   3-right-alone      Ctrl + Right Shift: Right to Left;
#   4-left-esc         Ctrl + Left Shift + Esc: still Right to Left;
#   5-left-esc-shift-first    the same, Shift up before Esc: still so;
#   6-left-registered  Ctrl + Left Shift + K, which another program has: still so;
#   7-left-registered-shift-first   the same, Shift up before K: still so;
#   8-left-alone       Ctrl + Left Shift: the default.

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-helpers.sh"

# Another program that has Ctrl + Shift + K, with no window.
hotkey_ps1() {
  cat <<'PS1'
Add-Type -Namespace T0257 -Name Hot -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool RegisterHotKey(IntPtr h, int id, uint mod, uint vk);
'@
Set-Content C:\t\hotkey.txt ([T0257.Hot]::RegisterHotKey([IntPtr]::Zero, 1, 6, 0x4B))
Start-Sleep -Seconds 3600
PS1
}

# Task Manager runs elevated: it is closed from here, not by keys.
close_task_manager() {
  local i
  for ((i = 0; i < 20; i++)); do
    if run 'taskkill /f /im Taskmgr.exe 2>&1' | grep SUCCESS > /dev/null; then sleep 1; return 0; fi
    sleep 1
  done
  echo "Task Manager did not open" >&2
  return 1
}

scenario() {
  local dir i
  start_app rtl-mixed.txt
  dir=$(mktemp -d)
  hotkey_ps1 > "$dir/hotkey.ps1"
  put "$dir/hotkey.ps1" 'C:\t\hotkey.ps1'
  rm -r "$dir"
  launch 'C:\Windows\System32\conhost.exe' --headless \
    'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -NoProfile \
    -ExecutionPolicy Bypass -File 'C:\t\hotkey.ps1'
  # Ready before the first key: a guest that has just booted is slow.
  for ((i = 0; i < 45; i++)); do
    if run 'type C:\t\hotkey.txt 2>nul & ver' | grep True > /dev/null; then break; fi
    sleep 2
  done
  ((i < 45)) || { echo "Ctrl + Shift + K is not registered" >&2; return 1; }
  press +ctrl +rshift +esc -esc -rshift -ctrl
  close_task_manager
  shot 1-right-esc
  press +ctrl +rshift +esc -rshift -esc -ctrl
  close_task_manager
  shot 2-right-esc-shift-first
  ctrl_rshift
  shot 3-right-alone
  press +ctrl +lshift +esc -esc -lshift -ctrl
  close_task_manager
  shot 4-left-esc
  press +ctrl +lshift +esc -lshift -esc -ctrl
  close_task_manager
  shot 5-left-esc-shift-first
  press +ctrl +lshift +k -k -lshift -ctrl
  shot 6-left-registered
  press +ctrl +lshift +k -lshift -k -ctrl
  shot 7-left-registered-shift-first
  ctrl_lshift
  shot 8-left-alone
}
