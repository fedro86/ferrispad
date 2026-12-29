# Windows scenario: Save As onto a file that exists (T0251).
#
#   THEME=light $W scenario docs/pr/scenarios/windows/save-as-replace.sh \
#     <outdir> --app <FerrisPad-…-windows-….exe>
#
# In C:\t, a.rs and notes.txt hold "old". Two new documents are saved
# through the native Save As dialog: as "a.rs" (the name the dialog
# returns) and as "notes" (FerrisPad adds .txt). After each, the shot
# (as-typed, txt-added), the open windows, and the file, which is what
# tells whether it was replaced before anyone was asked. Escape then
# closes a question, if one is up.

save_as_name() { # save_as_name TEXT NAME FILE SHOT
  focus 'FerrisPad' 30
  key ctrl+t
  sleep 1
  type_text "$1"
  sleep 1
  key ctrl+shift+s
  wait_window '^Save As$' 30
  sleep 3
  key ctrl+a
  type_text "$2"
  sleep 1
  key Return
  sleep 3
  move 1279 742
  sleep 1
  shot "$4"
  windows
  echo "== $4: $3 holds: $(run "type C:\\t\\$3" | tr -d '\r')"
  key Escape
  sleep 2
}

scenario() {
  local theme=${THEME:-light} mode appdata dir
  case $theme in light) mode=Light ;; dark) mode=Dark ;; *) echo "THEME: light or dark" >&2; return 1 ;; esac
  echo "== theme $theme"
  appdata=$(run 'echo %APPDATA%' | tr -d '\r')
  [[ $appdata == [A-Z]:\\* ]] || { echo "no APPDATA: $appdata" >&2; return 1; }
  run 'mkdir C:\t 2>nul & (echo seed)> C:\t\seed.log & (echo old)> C:\t\a.rs & (echo old)> C:\t\notes.txt'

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
  save_as_name first a.rs a.rs as-typed
  save_as_name second notes notes.txt txt-added
}
