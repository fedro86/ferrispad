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
# CONSOLE_HOST=conhost runs cmd in the classic console instead of Windows
# Terminal (the default here, as on Windows 11).
#
# The steps follow #276's recipe: FerrisPad becomes the handler of .txt
# files for the test user; a.txt is opened from Explorer, the window is
# minimized; b.txt is opened from Explorer; c.txt is typed into cmd; keys
# are typed; d.txt is opened from Explorer and keys are typed again.
# One shot after each step, and the list of windows and the foreground
# window (the one with the keyboard) in scenario.log.
# With T0136, an open from Explorer goes to the running window (b.txt and
# d.txt become tabs of the first window, restored and activated, and keys
# typed then land in it), while a launch from a console gets a window of
# its own, as on Linux (the user's rule, 2026-11-30). Before T0136 every
# open is a window of its own.

scenario() {
  # Where cmd opens: Windows Terminal (Windows 11's default) or the classic
  # console. Pinned, so a run does not depend on "Let Windows decide":
  # CONSOLE_HOST=conhost winvm.sh scenario … for the classic one.
  echo "== console host: ${CONSOLE_HOST:-terminal}"
  console_host "${CONSOLE_HOST:-terminal}"

  # Three files, and FerrisPad offered as a handler of .txt files for this
  # user. Windows 11 protects the default app (UserChoice, with a hash,
  # guarded by the UCPD driver): only the user's own choice in the "Select
  # an app" dialog sets it, so the scenario makes that choice the way the
  # user does, on the first open.
  run 'mkdir C:\t 2>nul & (echo alpha& echo second line)> C:\t\a.txt & (echo beta& echo second line)> C:\t\b.txt & (echo gamma& echo second line)> C:\t\c.txt'
  run "reg add HKCU\\Software\\Classes\\FerrisPad.txt\\shell\\open\\command /ve /d \"\\\"$APP\\\" \\\"%1\\\"\" /f >nul"
  run 'reg add HKCU\Software\Classes\.txt\OpenWithProgids /v FerrisPad.txt /t REG_NONE /f >nul'

  echo "== a.txt from Explorer: choose FerrisPad, Always"
  explorer_open 'C:\t\a.txt'
  # The dialog draws its frame first and its content seconds later (a
  # click on the frame alone falls through to the default, Notepad), and
  # on a loaded host it can take longer than 15 s to appear at all. So:
  # up to three tries of shot, choose, wait; the second one opens the file
  # again in case the first open was lost.
  # FerrisPad is the dialog's one "New" suggested app (first row under
  # "Suggested apps"), then "Always". At 1280x800, the guest's screen.
  local try
  for try in 1 2 3; do
    sleep 15
    # The dialog may open behind, its taskbar button flashing (Explorer was
    # started by a task, not by the user, so Windows keeps the foreground
    # from it). From the second try, a click on that button (the first
    # after the pinned apps, at the start of a run) brings it forward.
    (( try == 1 )) || { click 885 776; sleep 3; }
    shot 0-select-an-app
    click 560 365
    sleep 1
    click 539 630
    wait_window 'a\.txt.*FerrisPad' 20 && break
    (( try < 3 )) || return 1
    echo "== the dialog was not ready (try $try); again"
    (( try == 2 )) && explorer_open 'C:\t\a.txt'
  done
  sleep 2
  foreground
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
  foreground
  shot 3-b-from-explorer

  echo "== c.txt typed into cmd: with T0136, a window of its own (a console launch)"
  launch 'C:\Windows\System32\cmd.exe' /k 'cd /d C:\t'
  # A launched program does not get the keyboard by itself: click its
  # title bar first.
  focus 'cmd\.exe|Command Prompt' 30
  sleep 1
  type_text "$APP c.txt"
  key Return
  sleep 5
  windows
  # Which window has the keyboard: FerrisPad's (it was brought forward)
  # or still cmd's?
  foreground
  shot 4-c-from-cmd

  echo "== keys typed now: where do they go?"
  # No click and no focus: the keys go to whichever window has the
  # keyboard. In FerrisPad they become a line of c.txt; in cmd they run
  # and write a file; if nothing is activated, they are lost.
  type_text 'echo cmdgot> C:\t\cmdgot.txt'
  key Return
  sleep 2
  run 'if exist C:\t\cmdgot.txt (echo keys: cmd got them) else (echo keys: cmd did not get them)'
  foreground
  shot 5-keys-after-c

  echo "== d.txt from Explorer: with T0136, a tab of the first window, activated"
  run '(echo delta& echo second line)> C:\t\d.txt'
  explorer_open 'C:\t\d.txt'
  sleep 5
  windows
  foreground
  # The keys land in d.txt when its window was activated.
  type_text 'typed after d.txt '
  sleep 1
  foreground
  shot 6-d-from-explorer
}
