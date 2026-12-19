# Windows scenario: the view zoom (T0219), Ctrl + the mouse wheel really
# sent, and the zoom level in the status bar.
#
# Run it in the winvm test VM (.agents/skills/winvm), with a Windows build
# of FerrisPad, e.g. the ARM64 one of a build-only release.yml run on the
# branch:
#
#   W=.agents/skills/winvm/winvm.sh
#   THEME=dark WINVM_MEM=4G $W scenario docs/pr/scenarios/windows/zoom.sh \
#       <outdir> --app <FerrisPad-…-windows-arm64.exe>
#
# The Ctrl + wheel is QMP input: the Control key down, wheel notches of the
# usb-tablet, the Control key up, in one session (`ctrl_wheel`). The
# pointer then goes out of the shots (`park`). Shots:
#   narrow-100     a 640x520 window at (40, 40), 100 %;
#   narrow-130     after three Ctrl + wheel up over the editor;
#   max-130        maximized (super+Up), still 130 %;
#   max-70         after six Ctrl + wheel down;
#   max-100        after Ctrl+0.

# ctrl_wheel up|down N X Y: N wheel notches at (X, Y) with Control held.
ctrl_wheel() {
  local dir=$1 n=$2 lines i ctrl
  ctrl() {
    printf '{"execute":"input-send-event","arguments":{"events":[{"type":"key","data":{"down":%s,"key":{"type":"qcode","data":"ctrl"}}}]}}' "$1"
  }
  lines=$(abs_json "$3" "$4")$'\n'$(ctrl true)$'\n'
  for ((i = 0; i < n; i++)); do
    lines+=$(btn_json "wheel-$dir" true)$'\n'$(btn_json "wheel-$dir" false)$'\n'
  done
  lines+=$(ctrl false)
  QMP_GAP=0.15 qmp_session <<< "$lines"
  sleep 1
}

# The pointer out of the shots: QEMU's screendump draws it. At the screen's
# bottom-left corner the arrow is drawn off the screen, over the taskbar's
# empty left end; the bottom-right corner would show the "Show desktop"
# tooltip over a maximized window's status bar.
park() { move 0 799; sleep 1; }

scenario() {
  local theme=${THEME:-light} mode appdata dir
  case $theme in light) mode=Light ;; dark) mode=Dark ;; *) echo "THEME: light or dark" >&2; return 1 ;; esac
  echo "== theme $theme"

  appdata=$(run 'echo %APPDATA%' | tr -d '\r')
  [[ $appdata == [A-Z]:\\* ]] || { echo "no APPDATA: $appdata" >&2; return 1; }

  dir=$(mktemp -d)
  cat > "$dir/hello.rs" <<'EOF'
// Fixture text for PR screenshots. Never put a user's real file here.
fn main() {
    let greeting = "Hello from a FerrisPad screenshot";
    println!("{greeting}");
}
EOF
  cat > "$dir/settings.json" <<EOF
{"theme_mode": "$mode", "font_size": 16, "tabs_enabled": true,
 "auto_check_updates": false, "auto_check_plugin_updates": false,
 "session_restore": "Off",
 "window": {"x": 40, "y": 40, "width": 640, "height": 520, "maximized": false}}
EOF
  put "$dir/hello.rs" 'C:\t\hello.rs'
  put "$dir/settings.json" "$appdata\\ferrispad\\settings.json"

  launch "$APP" 'C:\t\hello.rs'
  wait_window 'FerrisPad' 60
  sleep 5
  focus 'FerrisPad' 30
  park
  shot narrow-100
  ctrl_wheel up 3 360 300
  park
  shot narrow-130
  focus 'FerrisPad' 30
  key super+Up
  sleep 3
  park
  shot max-130
  ctrl_wheel down 6 640 400
  park
  shot max-70
  key ctrl+0
  sleep 1
  shot max-100
  # The saved font size is unchanged.
  run "type \"$appdata\\ferrispad\\settings.json\"" | tr -d '\r' | grep -o '"font_size": *[0-9]*'
}
