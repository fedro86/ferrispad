# Windows scenario: files opened in the running FerrisPad (T0136, #276).
#
# Run it in the winvm test VM (.claude/skills/winvm), with a Windows
# release build of FerrisPad, e.g. CI's artifact:
#
#   W=.claude/skills/winvm/winvm.sh
#   $W fetch-build pr/276 /tmp/fp-after
#   $W scenario docs/pr/scenarios/windows/single-instance.sh <outdir> \
#       --app /tmp/fp-after/<artifact>/FerrisPad.exe
#
# The steps follow #276's recipe: FerrisPad becomes the handler of .txt
# files for the test user; a.txt is opened from Explorer, the window is
# minimized; b.txt is opened from Explorer, then c.txt is typed into cmd.
# One shot after each step, and the list of windows in scenario.log.
# With T0136, b.txt is a second tab in the restored first window. Before
# it, every open is a window of its own.

scenario() {
  # Three files, and FerrisPad as the .txt handler for this user. A
  # UserChoice key (the "default app" the user picked) would override the
  # HKCU class, so it is removed first.
  run 'mkdir C:\t 2>nul & (echo alpha& echo second line)> C:\t\a.txt & (echo beta& echo second line)> C:\t\b.txt & (echo gamma& echo second line)> C:\t\c.txt'
  run 'reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.txt\UserChoice" /f >nul 2>&1 & ver >nul'
  run "reg add HKCU\\Software\\Classes\\.txt /ve /d FerrisPad.txt /f >nul"
  run "reg add HKCU\\Software\\Classes\\FerrisPad.txt\\shell\\open\\command /ve /d \"\\\"$APP\\\" \\\"%1\\\"\" /f >nul"

  echo "== a.txt from Explorer"
  explorer_open 'C:\t\a.txt'
  wait_window 'a\.txt.*FerrisPad' 60
  sleep 2
  shot 1-a-from-explorer

  echo "== minimized"
  key super+m
  sleep 2
  windows
  shot 2-minimized

  echo "== b.txt from Explorer"
  explorer_open 'C:\t\b.txt'
  sleep 5
  windows
  shot 3-b-from-explorer

  echo "== c.txt typed into cmd"
  launch 'C:\Windows\System32\cmd.exe' /k 'cd /d C:\t'
  wait_window 'cmd\.exe|Command Prompt' 30
  sleep 1
  type_text "$APP c.txt"
  key Return
  sleep 5
  windows
  shot 4-c-from-cmd
}
