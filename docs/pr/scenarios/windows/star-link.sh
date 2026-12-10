# Windows scenario: the start page's star link (T0160).
#
# Run it in the winvm test VM (.claude/skills/winvm), with a Windows build
# of FerrisPad, e.g. CI's artifact:
#
#   W=.claude/skills/winvm/winvm.sh
#   $W fetch-build pr/<n> /tmp/fp-branch
#   $W scenario docs/pr/scenarios/windows/star-link.sh <outdir> \
#       --app /tmp/fp-branch/<artifact>/FerrisPad.exe
#
# Shots:
#   start-page  the start page at 100 %, the link below the cards;
#   hover       the pointer on the link (STAR_X, STAR_Y: screen
#               coordinates; unset, no hover and no click);
#   clicked     after a click on the link. The guest has no network:
#               Windows starts the default browser, or asks for one.
# The window is placed at (40, 30), 1100x700, on the guest's 1280x800
# screen, light theme, at the default sizes.

scenario() {
  local appdata dir

  appdata=$(run 'echo %APPDATA%' | tr -d '\r')
  [[ $appdata == [A-Z]:\\* ]] || { echo "no APPDATA: $appdata" >&2; return 1; }

  dir=$(mktemp -d)
  cat > "$dir/settings.json" <<JSON
{"theme_mode": "Light", "font_size": 16, "tabs_enabled": true,
 "auto_check_updates": false, "auto_check_plugin_updates": false,
 "window": {"x": 40, "y": 30, "width": 1100, "height": 700, "maximized": false}}
JSON
  put "$dir/settings.json" "$appdata\\ferrispad\\settings.json"
  rm -f "$dir/settings.json"
  rmdir "$dir"

  launch "$APP"
  wait_window 'FerrisPad' 60
  sleep 5
  shot start-page
  if [ -n "${STAR_X:-}" ]; then
    move "$STAR_X" "$STAR_Y"
    sleep 1
    shot hover
    click "$STAR_X" "$STAR_Y"
    sleep 20
    windows
    shot clicked
  fi
}
