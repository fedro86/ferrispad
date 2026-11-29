# Scenario: a settings.json that cannot be read (T0144).
#
# Once the first window is up, the run's settings.json is made 0000 and a
# second FerrisPad starts with --new-window. That second instance cannot
# read its settings: it starts with the defaults, a smaller window, and
# after T0144 shows a warning toast for 4 s. Then, in the second instance:
# File → Settings… (after T0144 the dialog says the file could not be
# read), Save (after T0144 a confirm asks; Escape keeps the file), and a
# graceful quit with Ctrl+Q, so the close-time saves run too. The log says
# whether the file survived (checksum before and after).
#
# Shots: the screen at the first window, with the second one over it; the
# second instance's Settings dialog; its confirm, when there is one.

SETTINGS_EXTRA=""
OPEN_FILES=(hello.rs)

# The second instance's window whose title matches $1.
win_of_p() { xdotool search --all --onlyvisible --pid "$p" --name "$1" 2>/dev/null | tail -1; }

# Crop the screen at the second instance's window $2, as shot does.
shot_p() {
  local w file=$out/$1-$theme.png geo x y wd h
  w=$(win_of_p "$2")
  [ -n "$w" ] || { echo "no window '$2' of the second instance" >>"$log"; return 1; }
  geo=$(xdotool getwindowgeometry --shell "$w")
  x=$(sed -n 's/^X=//p' <<<"$geo"); y=$(sed -n 's/^Y=//p' <<<"$geo")
  wd=$(sed -n 's/^WIDTH=//p' <<<"$geo"); h=$(sed -n 's/^HEIGHT=//p' <<<"$geo")
  import -window root -crop "${wd}x${h}+${x}+${y}" +repage "$file"
  save_png "$file" "${wd}x${h}"
}

# Click at $2,$3 inside the second instance's window $1.
click_p() {
  xdotool mousemove --window "$(win_of_p "$1")" "$2" "$3"; sleep 0.2
  xdotool click 1; sleep 0.8
}

# Wait up to 10 s for the second instance's window $1.
wait_win_p() {
  local i
  for i in $(seq 1 50); do
    [ -n "$(win_of_p "$1")" ] && return 0
    sleep 0.2
  done
  return 1
}

scenario() {
  local f=$XDG_CONFIG_HOME/ferrispad/settings.json before after i
  cp "$fixtures/notes.txt" "$work/files/"
  before=$(sha256sum < "$f")
  chmod 000 "$f"
  (cd "$work/files" && exec env -i "${app_env[@]}" "$bin" --new-window notes.txt) >>"$log" 2>&1 &
  p=$!
  wait_win_p FerrisPad
  sleep 0.8
  shot second-window

  # File → Settings… in the second instance, then its Save.
  sleep 3.5   # the toast is gone, so the menu is where it always is
  click_p FerrisPad 20 12
  click_p FerrisPad 40 328
  if wait_win_p '^Settings$'; then
    shot_p settings-dialog '^Settings$'
    # Save: below the notice on the branch, 24 px higher on master.
    if [ -n "$(win_of_p '^Settings$')" ]; then
      local h
      h=$(xdotool getwindowgeometry --shell "$(win_of_p '^Settings$')" | sed -n 's/^HEIGHT=//p')
      click_p '^Settings$' 475 $((h - 31))
    fi
    if wait_win_p '^Replace settings.json\?$'; then
      shot_p confirm '^Replace settings.json\?$'
      xdotool windowfocus --sync "$(win_of_p '^Replace settings.json\?$')"; xdotool key Escape
      echo "confirm: answered Keep for this session (Escape)" >>"$log"
      sleep 0.8
    else
      echo "confirm: none (the dialog saved at once)" >>"$log"
    fi
  else
    echo "settings dialog: did not open" >>"$log"
  fi

  # A graceful quit of the second instance.
  xdotool windowfocus --sync "$(win_of_p FerrisPad)"; xdotool key ctrl+q
  for i in $(seq 1 25); do
    kill -0 "$p" 2>/dev/null || break
    sleep 0.2
  done
  if kill -0 "$p" 2>/dev/null; then
    echo "second instance: still running after Ctrl+Q; killed" >>"$log"
    kill "$p" 2>/dev/null || true
  else
    echo "second instance: quit" >>"$log"
  fi
  wait "$p" 2>/dev/null || true

  chmod 600 "$f"
  after=$(sha256sum < "$f")
  if [ "$before" = "$after" ]; then
    echo "settings.json: unchanged" >>"$log"
  else
    echo "settings.json: replaced" >>"$log"
  fi
}
