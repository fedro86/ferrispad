# Scenario: a notice stays its whole time, whatever was shown before it
# (T0268). The fixture plugin plugins/notice-demo shows a numbered notice (4 s)
# and the green "All checks passed" bar (5 s) at every Ctrl+Shift+J. The second
# call comes 3 s after the first.
#
# "second" is 3 s after the second call: before T0268 the timers of the first
# one had hidden both. "over" is 7 s after it: both are gone.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/notice-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  wait_idle 20
  xdotool key --clearmodifiers ctrl+shift+j
  sleep 3
  xdotool key --clearmodifiers ctrl+shift+j
  sleep 3
  shot second
  sleep 4
  shot over
}
