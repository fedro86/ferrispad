# Scenario: the view zoom (T0219). Ctrl + the mouse wheel over the editor,
# really sent (xdotool holds Control around wheel buttons 4 and 5), and the
# keys Ctrl+= and Ctrl+0; the status bar shows the level next to Ln/Col.
# Then View → Zoom, and a narrow window, zoomed.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(hello.rs)

# ctrl_wheel BUTTON N: N notches of wheel BUTTON (4 up, 5 down) with
# Control held, over the editor. The pointer is moved there first: FLTK must
# see it arrive before the wheel (see point in shoot.sh).
ctrl_wheel() {
  local i
  point 400 250
  for ((i = 0; i < $2; i++)); do
    xdotool keydown Control_L click "$1" keyup Control_L
    sleep 0.1
  done
  # Off the window, so no tooltip or hover shows in the shot.
  xdotool mousemove 1919 1199
  wait_idle
}

scenario() {
  shot zoom-100
  ctrl_wheel 4 3
  shot zoom-in-130
  key ctrl+0
  ctrl_wheel 5 3
  shot zoom-out-70
  key ctrl+0
  key ctrl+equal ctrl+equal
  shot keys-120
  menu View
  for _ in 1 2 3 4 5 6 7 8; do xdotool key Down; sleep 0.1; done
  xdotool key Right
  sleep 0.3
  wait_idle
  shot view-zoom-menu
  key Escape Escape
  xdotool windowsize "$wid" 420 400
  wait_idle
  shot narrow-120
  key ctrl+0
  shot narrow-100
}
