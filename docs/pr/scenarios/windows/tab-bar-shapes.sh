# Windows scenario: the tab bar's rounded shapes (T0153).
#
# Run it in the winvm test VM (.claude/skills/winvm), with a Windows build
# of FerrisPad, e.g. CI's artifact:
#
#   W=.claude/skills/winvm/winvm.sh
#   $W fetch-build master /tmp/fp-master
#   THEME=light TAB_SIZE=13 $W scenario docs/pr/scenarios/windows/tab-bar-shapes.sh \
#       <outdir> --app /tmp/fp-master/<artifact>/FerrisPad.exe
#   python3 docs/pr/scenarios/windows/shape-edges.py <outdir>/tab-bar.png
#   python3 docs/pr/scenarios/windows/corner-coverage.py <outdir>/tab-bar.png --size 13
#
# shape-edges.py looks for pixels past the shapes' straight edges (T0153),
# corner-coverage.py at how round their corners are (T0157); both read
# shoot.sh's shots of docs/pr/scenarios/tab-bar-shapes.sh too.
#
# THEME is light or dark (default light), TAB_SIZE the tab bar's text size
# (default 13, the app's default). SCALE, when set (e.g. 1.5), is FLTK's
# display scale, through the FLTK_SCALING_FACTOR user variable (T0157);
# pass the same --scale to corner-coverage.py.
#
# The bar holds an unnamed expanded group (an orange pill with a dot) of
# two tabs, a collapsed named group (a blue chip), and two ungrouped tabs,
# the first of them active. Groups come from a saved session that the
# scenario writes into the guest's %APPDATA% before FerrisPad starts, with
# "session_restore": "SavedFiles". One shot of the screen, then the window
# is left to the run's shutdown.

scenario() {
  local theme=${THEME:-light} size=${TAB_SIZE:-13} scale=${SCALE:-} mode appdata dir f
  case $theme in light) mode=Light ;; dark) mode=Dark ;; *) echo "THEME: light or dark" >&2; return 1 ;; esac
  echo "== theme $theme, tab-bar text size $size${scale:+, scale $scale}"
  [[ -z $scale || $scale =~ ^[1-3](\.[0-9]+)?$ ]] || { echo "SCALE: a number from 1 to 3" >&2; return 1; }

  appdata=$(run 'echo %APPDATA%' | tr -d '\r')
  [[ $appdata == [A-Z]:\\* ]] || { echo "no APPDATA: $appdata" >&2; return 1; }
  echo "== APPDATA: $appdata"

  run 'mkdir C:\t 2>nul & (echo a)> C:\t\a.txt & (echo b)> C:\t\b.txt & (echo c)> C:\t\c.txt & (echo d)> C:\t\d.txt & (echo e)> C:\t\e.txt'

  dir=$(mktemp -d)
  cat > "$dir/settings.json" <<EOF
{"theme_mode": "$mode", "font_size": 16, "tabs_enabled": true,
 "auto_check_updates": false, "auto_check_plugin_updates": false,
 "session_restore": "SavedFiles", "tab_font_size": $size,
 "window": {"x": 40, "y": 40, "width": 1100, "height": 600, "maximized": false}}
EOF
  doc() {
    printf '{"file_path": "C:\\\\t\\\\%s", "display_name": "%s", "cursor_position": 0, "temp_file": null, "was_dirty": false, "group_index": %s}' "$1" "$1" "$2"
  }
  {
    printf '{"version": 1, "active_index": 3, "documents": [\n'
    doc a.txt 0; printf ',\n'
    doc b.txt 0; printf ',\n'
    doc c.txt 1; printf ',\n'
    doc d.txt null; printf ',\n'
    doc e.txt null; printf '\n'
    printf '], "groups": [\n'
    printf '{"name": "", "color": "Orange", "collapsed": false},\n'
    printf '{"name": "core", "color": "Blue", "collapsed": true}\n'
    printf ']}\n'
  } > "$dir/session.json"
  for f in settings.json session.json; do
    echo "-- $f"; cat "$dir/$f"
  done
  put "$dir/settings.json" "$appdata\\ferrispad\\settings.json"
  put "$dir/session.json" "$appdata\\ferrispad\\session\\default\\session.json"

  if [[ -n $scale ]]; then
    run "setx FLTK_SCALING_FACTOR $scale"
  fi
  launch "$APP"
  wait_window 'FerrisPad' 60
  sleep 5
  # The pointer away from the bar, so nothing is hovered: a click in the
  # editor's text. (A click, as when T0153 was shot: until T0155, `move`
  # as a run's first pointer command blocked on QMP.)
  click 640 400
  sleep 2
  windows
  shot tab-bar
}
