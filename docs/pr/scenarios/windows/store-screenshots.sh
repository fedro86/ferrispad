# Windows scenario: the Microsoft Store screenshots (T0184).
#
# FerrisPad on the Windows 11 desktop, in the middle of the Bloom
# wallpaper, at 1920x1080. Run it in the winvm test VM
# (.claude/skills/winvm), with the release's .exe:
#
#   W=.claude/skills/winvm/winvm.sh
#   gh release download <version> -p '*windows-x64.exe' -D /tmp/fp
#   WINVM_SCREEN=1920x1080 $W scenario docs/pr/scenarios/windows/store-screenshots.sh \
#       <outdir> --app /tmp/fp/FerrisPad-v<version>-windows-x64.exe
#
# STORE_THEMES picks the themes, as "<light|dark>:<SyntaxTheme setting name>"
# words. STORE_WALLPAPER (light|dark: the light or the dark Bloom) and
# STORE_WINMODE (light|dark: Windows' own mode, the taskbar) set the
# desktop; empty, each follows the theme's mode. The defaults are the Store
# listing's set, chosen by the user: Solarized Dark on the light Bloom,
# Windows in light mode. STORE_STAGES picks the shots, from the basics to
# the tabs:
#   welcome       the welcome file, tab bar off;
#   highlighting  editor.rs in a tab next to the welcome file;
#   tabs          three tab groups: "core" and "plugins" collapsed, "ui"
#                 open with editor.rs, tabs.rs and theme.rs, and the "+".
# Each shot is <outdir>/<n>-<stage>-<theme>.png, the whole screen.
# The content is docs/pr/scenarios/fixtures/store/; the desktop is set by
# store-desktop.ps1, in the logged-on session.

STORE_THEMES=${STORE_THEMES:-dark:SolarizedDark}
STORE_WALLPAPER=${STORE_WALLPAPER-light}
STORE_WINMODE=${STORE_WINMODE-light}
STORE_STAGES=${STORE_STAGES:-welcome highlighting tabs}
# The window: 1440x860 inside its frame, in the middle of the work area
# (1920x1032 above the taskbar). x/y are the client area's origin.
STORE_WIN='{"x": 240, "y": 100, "width": 1440, "height": 860, "maximized": false}'
STORE_FONT=${STORE_FONT:- Consolas}
STORE_FONT_SIZE=${STORE_FONT_SIZE:-18}

store_dir='C:\store'
store_fixtures=$(cd "$(dirname "$scen")/../fixtures/store" && pwd)
store_tmp=$(mktemp -d)

# store_desktop WALLPAPER WINMODE (each light|dark): the Bloom wallpaper,
# Windows' mode, no icons, 1920x1080.
store_desktop() {
  local wall='C:\Windows\Web\Wallpaper\Windows\img0.jpg' dark=0
  [[ $1 == dark ]] && wall='C:\Windows\Web\Wallpaper\Windows\img19.jpg'
  [[ $2 == dark ]] && dark=1
  run "del /q C:\\t\\desk.log 2>nul & exit /b 0" >/dev/null
  launch 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -NoProfile \
    -ExecutionPolicy Bypass -WindowStyle Hidden -File 'C:\t\store-desktop.ps1' \
    -Wallpaper "$wall" -Dark "$dark"
  local i
  for i in $(seq 30); do
    run 'type C:\t\desk.log 2>nul' 2>/dev/null | grep -q done && break
    sleep 2
  done
  run 'type C:\t\desk.log'
  # Explorer redraws the taskbar and the wallpaper after its restart.
  sleep 8
}

# store_kill: no FerrisPad left from the stage before (by the .exe's name).
store_kill() {
  run "taskkill /f /im ${APP##*\\} >nul 2>&1 & exit /b 0" >/dev/null
}

# store_doc FILE GROUP_INDEX: one session document.
store_doc() {
  printf '{"file_path": "%s\\\\%s", "display_name": "%s", "cursor_position": 0, "temp_file": null, "was_dirty": false, "group_index": %s}' \
    "${store_dir//\\/\\\\}" "$1" "$1" "$2"
}

# store_stage STAGE MODE THEME N: settings and session, then FerrisPad.
store_stage() {
  local stage=$1 mode=$2 theme=$3 n=$4 tabs=true active=0 docs groups='[]'
  local restore=SavedFiles args=() title='^editor\.rs - FerrisPad$'
  case $stage in
    welcome)
      # With the tab bar off there is no session: the file opens on the
      # command line.
      tabs=false restore=Off args=("$store_dir\\welcome.txt")
      title='^welcome\.txt - FerrisPad$'
      docs='[]' ;;
    highlighting)
      active=1
      docs="[$(store_doc welcome.txt null), $(store_doc editor.rs null)]" ;;
    tabs)
      active=6
      docs="[$(store_doc main.rs 0), $(store_doc state.rs 0), $(store_doc settings.rs 0),
             $(store_doc init.lua 1), $(store_doc hooks.lua 1),
             $(store_doc welcome.txt null),
             $(store_doc editor.rs 2), $(store_doc tabs.rs 2), $(store_doc theme.rs 2)]"
      groups='[{"name": "core", "color": "Blue", "collapsed": true},
               {"name": "plugins", "color": "Green", "collapsed": true},
               {"name": "ui", "color": "Orange", "collapsed": false}]' ;;
    *) echo "unknown stage $stage" >&2; return 1 ;;
  esac
  local mode_name=Light slot=syntax_theme_light
  [[ $mode == dark ]] && { mode_name=Dark; slot=syntax_theme_dark; }
  cat > "$store_tmp/settings.json" <<JSON
{"theme_mode": "$mode_name", "$slot": "$theme",
 "font": "$STORE_FONT", "font_size": $STORE_FONT_SIZE,
 "tabs_enabled": $tabs, "session_restore": "$restore",
 "highlighting_enabled": true, "line_numbers_enabled": true,
 "highlight_current_line": true,
 "auto_check_updates": false, "auto_check_plugin_updates": false,
 "window": $STORE_WIN}
JSON
  cat > "$store_tmp/session.json" <<JSON
{"version": 1, "active_index": $active, "documents": $docs,
 "last_open_directory": null, "groups": $groups, "instance_id": null}
JSON
  store_kill
  sleep 2
  put "$store_tmp/settings.json" "$APPDATA_DIR\\ferrispad\\settings.json"
  put "$store_tmp/session.json" "$APPDATA_DIR\\ferrispad\\session\\default\\session.json"
  launch "$APP" "${args[@]}"
  # The file's own title: the window shows "Untitled" until the deferred
  # open (the first start of a run is slow, while Defender scans the .exe).
  wait_window "$title" 90
  # Highlighting runs in chunks after the window paints.
  sleep 8
  # The pointer's tip on the screen's right edge, over the wallpaper: the
  # arrow, drawn right of its tip, falls off the screen. (The bottom-right
  # corner is the taskbar's "Show desktop", which shows a tooltip.)
  move 1919 540
  sleep 1
  windows
  shot "$n-$stage-${theme}"
}

scenario() {
  APPDATA_DIR=$(run 'echo %APPDATA%' | tr -d '\r')
  [[ $APPDATA_DIR == [A-Z]:\\* ]] || { echo "no APPDATA: $APPDATA_DIR" >&2; return 1; }
  local f
  for f in "$store_fixtures"/*; do put "$f" "$store_dir\\$(basename "$f")"; done
  put "$(dirname "$scen")/store-desktop.ps1" 'C:\t\store-desktop.ps1'

  local word mode theme stage n desk last=""
  for word in $STORE_THEMES; do
    mode=${word%%:*} theme=${word#*:}
    desk="${STORE_WALLPAPER:-$mode} ${STORE_WINMODE:-$mode}"
    # shellcheck disable=SC2086  # two words on purpose
    [[ $desk == "$last" ]] || store_desktop $desk
    last=$desk
    n=1
    for stage in $STORE_STAGES; do
      store_stage "$stage" "$mode" "$theme" "$n"
      n=$((n + 1))
    done
  done
  store_kill
  rm -f "$store_tmp"/*.json
  rmdir "$store_tmp"
}
