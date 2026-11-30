# Windows scenario: the dot of unsaved changes in the close slot (T0154).
#
# Run it in the winvm test VM (.claude/skills/winvm), with a Windows build
# of FerrisPad, e.g. CI's artifact:
#
#   W=.claude/skills/winvm/winvm.sh
#   $W fetch-build pr/<n> /tmp/fp-branch
#   THEME=light $W scenario docs/pr/scenarios/windows/tab-dirty-dot.sh \
#       <outdir> --app /tmp/fp-branch/<artifact>/FerrisPad.exe
#
# The bar of docs/pr/scenarios/tab-dirty-dot.sh: four tabs from a saved
# session, a.txt active; a click and a typed character make b.txt and then
# c.txt dirty, then d.txt becomes the active tab, clean. Shots:
#   dirty-inactive  b and c dirty and inactive, d clean and active;
#   hover-dot       the pointer on b.txt's dot.
# The clicks are for the branch's layout at text size 13 (the default), in
# a 1100x600 window at (40, 40) of the guest's 1280x800 screen.

scenario() {
  local theme=${THEME:-light} mode appdata dir f
  case $theme in light) mode=Light ;; dark) mode=Dark ;; *) echo "THEME: light or dark" >&2; return 1 ;; esac
  echo "== theme $theme"

  appdata=$(run 'echo %APPDATA%' | tr -d '\r')
  [[ $appdata == [A-Z]:\\* ]] || { echo "no APPDATA: $appdata" >&2; return 1; }

  run 'mkdir C:\t 2>nul & (echo a)> C:\t\a.txt & (echo b)> C:\t\b.txt & (echo c)> C:\t\c.txt & (echo d)> C:\t\d.txt'

  dir=$(mktemp -d)
  cat > "$dir/settings.json" <<EOF
{"theme_mode": "$mode", "font_size": 16, "tabs_enabled": true,
 "auto_check_updates": false, "auto_check_plugin_updates": false,
 "session_restore": "SavedFiles",
 "window": {"x": 40, "y": 40, "width": 1100, "height": 600, "maximized": false}}
EOF
  {
    printf '{"version": 1, "active_index": 0, "documents": [\n'
    for f in a b c d; do
      printf '{"file_path": "C:\\\\t\\\\%s.txt", "display_name": "%s.txt", "cursor_position": 0, "temp_file": null, "was_dirty": false, "group_index": null}' "$f" "$f"
      [[ $f == d ]] || printf ',\n'
    done
    printf '\n], "groups": []}\n'
  } > "$dir/session.json"
  cat "$dir/session.json"
  put "$dir/settings.json" "$appdata\\ferrispad\\settings.json"
  put "$dir/session.json" "$appdata\\ferrispad\\session\\default\\session.json"

  launch "$APP"
  wait_window 'FerrisPad' 60
  sleep 5
  # b.txt, a character; c.txt, a character; then d.txt.
  click 120 89
  sleep 1
  type_text x
  click 180 89
  sleep 1
  type_text x
  click 230 89
  sleep 1
  # The pointer off the bar (a click in the editor's text; not `move` as a
  # first pointer command, T0155).
  click 640 400
  sleep 2
  shot dirty-inactive
  # b.txt's slot, pointed at twice so FLTK draws the hover.
  move 138 90
  move 139 90
  sleep 2
  shot hover-dot
}
