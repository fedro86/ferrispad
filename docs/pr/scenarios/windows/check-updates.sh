# Windows scenario: Help → Check for Updates outside a package (T0158).
#
# Run it in the winvm test VM (.claude/skills/winvm), with a Windows build
# of FerrisPad, e.g. CI's artifact:
#
#   W=.claude/skills/winvm/winvm.sh
#   $W fetch-build pr/<n> /tmp/fp-branch
#   $W scenario docs/pr/scenarios/windows/check-updates.sh <outdir> \
#       --app /tmp/fp-branch/<artifact>/FerrisPad.exe
#
# The plain .exe runs from no MSIX package, so the built-in updater checks
# GitHub. The guest has no network: the check fails, and the dialog says
# so. Shots:
#   help-menu   the Help menu open;
#   updates     the dialog after Check for Updates.
# The clicks are for the window as Windows places it (top-left near
# (40, 10)) on the guest's 1280x800
# screen, light theme, at the default sizes.

scenario() {
  local appdata dir

  appdata=$(run 'echo %APPDATA%' | tr -d '\r')
  [[ $appdata == [A-Z]:\\* ]] || { echo "no APPDATA: $appdata" >&2; return 1; }

  dir=$(mktemp -d)
  cat > "$dir/settings.json" <<EOF
{"theme_mode": "Light", "font_size": 16, "tabs_enabled": true,
 "auto_check_updates": false, "auto_check_plugin_updates": false,
 "window": {"x": 40, "y": 40, "width": 1100, "height": 600, "maximized": false}}
EOF
  put "$dir/settings.json" "$appdata\\ferrispad\\settings.json"
  rm -f "$dir/settings.json"
  rmdir "$dir"

  launch "$APP"
  wait_window 'FerrisPad' 60
  sleep 5
  # The menu bar's "Help", the last menu.
  click "${HELP_X:-308}" "${MENU_Y:-55}"
  sleep 2
  shot help-menu
  # Its second item, "Check for Updates...".
  click "$(( ${HELP_X:-308} + 40 ))" "$(( ${MENU_Y:-55} + 48 ))"
  # The check gives up without a network; then the dialog.
  sleep 25
  windows
  shot updates
}
