# Scenario: a settings.json that cannot be read (T0144).
#
# Once the first window is up, the run's settings.json is made 0000 and a
# second FerrisPad starts with --new-window. That second instance cannot
# read its settings: it starts with the defaults, a smaller window at the
# top left, and after T0144 shows a warning toast for 4 s. The log says
# whether the file survived (checksum before and after). The shot crops
# the screen at the first window, so it shows the second one over it.

SETTINGS_EXTRA=""
OPEN_FILES=(hello.rs)

scenario() {
  local f=$XDG_CONFIG_HOME/ferrispad/settings.json before after p i
  cp "$fixtures/notes.txt" "$work/files/"
  before=$(sha256sum < "$f")
  chmod 000 "$f"
  (cd "$work/files" && exec env -i "${app_env[@]}" "$bin" --new-window notes.txt) >>"$log" 2>&1 &
  p=$!
  for i in $(seq 1 50); do
    xdotool search --all --onlyvisible --pid "$p" --name FerrisPad >/dev/null 2>&1 && break
    sleep 0.2
  done
  sleep 0.8
  shot second-window
  kill "$p" 2>/dev/null || true
  wait "$p" 2>/dev/null || true
  chmod 600 "$f"
  after=$(sha256sum < "$f")
  if [ "$before" = "$after" ]; then
    echo "settings.json: unchanged" >>"$log"
  else
    echo "settings.json: replaced" >>"$log"
  fi
}
