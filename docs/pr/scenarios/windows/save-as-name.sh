# Windows scenario: Save As suggests a name, with Notepad's filters (T0202).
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
# New documents saved through the native Save As dialog (Ctrl+Shift+S), all
# in C:\t (FerrisPad's last folder, preset by a file opened there). The
# dialog has "Text Documents (*.txt)", selected, and "All Files (*.*)".
# Explorer hides known extensions by default, so the field shows the
# preset "Untitled.txt" as "Untitled".
#   1. the preset kept, Text               -> Untitled.txt
#   2. "notes" typed, Text                 -> notes.txt
#   3. "Makefile" typed, All Files         -> Makefile
#   4. "\"LICENSE\"" typed (quoted), Text  -> LICENSE.txt: the dialog
#      strips the quotes, so All Files is the way to a bare name
#   5. "a.rs" typed, Text                  -> a.rs
#   6. "notes" typed again, Text: notes.txt exists, so FerrisPad asks
#      before replacing it; Cancel keeps the file
# then the folder and the files' contents are listed over SSH. Shots:
#   dialog-narrow   case 1's dialog, FerrisPad at 900x600;
#   dialog-wide     case 2's dialog as it opens, FerrisPad maximized;
#   dialog-notes    case 2 with "notes" typed;
#   dialog-filters  case 3 with the filter list open;
#   dialog-all      case 3 with All Files chosen and "Makefile";
#   quoted-result   after case 4's Save;
#   replace-ask     case 6's question;
#   saved-wide, saved-narrow  FerrisPad after the saves.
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

# Type over the selected preset in the File name field.
name() { key ctrl+a; type_text "$1"; sleep 1; }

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

  launch "$APP" 'C:\t\seed.log'
  wait_window 'FerrisPad' 60
  sleep 5

  # 1. Keep the preset.
  new_doc_save_as 'first'
  park
  shot dialog-narrow
  key Return
  sleep 3

  # 2. "notes" with the Text filter; FerrisPad maximized (widened).
  focus 'FerrisPad' 30
  key super+Up
  sleep 2
  new_doc_save_as 'second'
  park
  shot dialog-wide
  name 'notes'
  park
  shot dialog-notes
  key Return
  sleep 3

  # 3. "Makefile" with All Files. A click opens "Save as type" (the dialog
  # sits at 0,23 over the maximized window); Alt+T went to the address bar.
  new_doc_save_as 'third'
  name 'Makefile'
  click 380 385
  sleep 2
  park
  shot dialog-filters
  key Down
  key Return
  sleep 1
  park
  shot dialog-all
  key Return
  sleep 3

  # 4. A quoted name with the Text filter.
  new_doc_save_as 'fourth'
  name '"LICENSE"'
  key Return
  sleep 3
  park
  shot quoted-result
  windows
  # Whatever is up (an error, the dialog still open, nothing): close it.
  key Escape
  sleep 1
  key Escape
  sleep 1

  # 5. "a.rs" with the Text filter.
  new_doc_save_as 'fifth'
  name 'a.rs'
  key Return
  sleep 3

  # 6. "notes" again: notes.txt exists.
  new_doc_save_as 'sixth'
  name 'notes'
  key Return
  sleep 3
  park
  shot replace-ask
  windows
  key Escape
  sleep 2

  park
  shot saved-wide
  focus 'FerrisPad' 30
  key super+Down
  sleep 2
  park
  shot saved-narrow

  echo "== C:\\t after the saves"
  run 'dir /b C:\t'
  echo "== contents"
  run 'for %f in (C:\t\*) do @(echo --- %~nxf & type "%f" & echo.)'
}
