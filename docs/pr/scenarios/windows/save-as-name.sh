# Windows scenario: Save As suggests a name without forcing it (T0202).
#
# Run it in the winvm test VM (.claude/skills/winvm) with a Windows build of
# FerrisPad, e.g. the native ARM64 one of a branch's release.yml run:
#
#   W=.claude/skills/winvm/winvm.sh
#   WINVM_FETCH_WORKFLOW=release.yml WINVM_FETCH_ARTIFACT=windows-bin-arm64 \
#       $W fetch-build ticket/T0202 /tmp/fp-branch
#   THEME=light $W scenario docs/pr/scenarios/windows/save-as-name.sh \
#       <outdir> --app /tmp/fp-branch/<artifact>/FerrisPad-<v>-windows-arm64.exe
#
# Three new documents, each saved through the native Save As dialog
# (Ctrl+Shift+S), all in C:\t (FerrisPad's last folder, preset by a file
# opened there). Explorer hides known extensions by default, so the field
# shows the preset "Untitled.txt" as "Untitled":
#   1. the preset name kept           -> C:\t\Untitled.txt
#   2. "Untitled" typed over the preset -> C:\t\Untitled (no extension)
#   3. "Makefile" typed over it       -> C:\t\Makefile
# then the folder is listed over SSH. Shots:
#   dialog-narrow   case 1's dialog, FerrisPad at 900x600;
#   dialog-wide     case 2's dialog as it opens, FerrisPad maximized;
#   dialog-no-ext   case 2's name field with "Untitled" typed;
#   dialog-makefile case 3's name field;
#   saved-wide, saved-narrow  FerrisPad after the three saves.
# Before each shot the pointer's tip goes on the screen's right edge, at the
# height of FerrisPad's status bar (maximized) or the wallpaper (narrow):
# the arrow, drawn right of its tip, falls off the screen. The bottom-right
# corner is the taskbar's "Show desktop", which shows a tooltip.

new_doc_save_as() {
  focus 'FerrisPad' 30
  key ctrl+t
  sleep 1
  type_text "$1"
  sleep 1
  key ctrl+shift+s
  wait_window '^Save As$' 30
  sleep 3
}

park() { move 1279 742; sleep 1; }

scenario() {
  local theme=${THEME:-light} mode appdata dir
  case $theme in light) mode=Light ;; dark) mode=Dark ;; *) echo "THEME: light or dark" >&2; return 1 ;; esac
  echo "== theme $theme"

  appdata=$(run 'echo %APPDATA%' | tr -d '\r')
  [[ $appdata == [A-Z]:\\* ]] || { echo "no APPDATA: $appdata" >&2; return 1; }
  run 'mkdir C:\t 2>nul & (echo seed)> C:\t\seed.log'

  dir=$(mktemp -d)
  cat > "$dir/settings.json" <<JSON
{"theme_mode": "$mode", "font_size": 16, "tabs_enabled": true,
 "auto_check_updates": false, "auto_check_plugin_updates": false,
 "window": {"x": 40, "y": 40, "width": 900, "height": 600, "maximized": false}}
JSON
  put "$dir/settings.json" "$appdata\\ferrispad\\settings.json"

  # Opening a file in C:\t makes it FerrisPad's last folder, where the
  # dialog then starts.
  launch "$APP" 'C:\t\seed.log'
  wait_window 'FerrisPad' 60
  sleep 5

  # 1. Keep the preset.
  new_doc_save_as 'first'
  park
  shot dialog-narrow
  key Return
  sleep 3

  # 2. Type the bare name: FerrisPad maximized first (widened).
  focus 'FerrisPad' 30
  key super+Up
  sleep 2
  new_doc_save_as 'second'
  park
  shot dialog-wide
  # Explorer hides known extensions by default: the field shows "Untitled"
  # for the preset "Untitled.txt". Typing the bare name is what removes it.
  key ctrl+a
  type_text 'Untitled'
  sleep 1
  park
  shot dialog-no-ext
  key Return
  sleep 3

  # 3. Type a name without an extension over the preset.
  new_doc_save_as 'third'
  key ctrl+a
  type_text 'Makefile'
  sleep 1
  park
  shot dialog-makefile
  key Return
  sleep 3

  park
  shot saved-wide
  focus 'FerrisPad' 30
  key super+Down
  sleep 2
  park
  shot saved-narrow

  echo "== C:\\t after the three saves"
  run 'dir /b C:\t'
  echo "== Explorer's HideFileExt (1: known extensions hidden)"
  run 'reg query HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced /v HideFileExt'
  echo "== contents"
  run 'for %f in (C:\t\Untitled.txt C:\t\Untitled C:\t\Makefile) do @(echo --- %f & type "%f" & echo.)'
}
