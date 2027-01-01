# Scenario: the last document closes with a diff tab there (T0273). The fixture
# plugin plugins/diff-theme-demo opens a read-only diff tab for
# fixtures/diff-theme.rs. "open": both tabs. "front": the x of the document's
# tab. "closed": the x of the diff tab. Then the file again, a click on its tab,
# which puts the diff behind it ("document"), and its x: "behind". Before T0273
# "front" has a strip of the start page in the tab bar's place, and "behind" is
# the start page, with no way back to the diff. "find": Ctrl+F then, a notice with
# the diff alone, nothing on the start page.

SETTINGS_EXTRA='"plugins_enabled": true, "single_instance": true, "session_restore": "Off"'
OPEN_FILES=(diff-theme.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-theme-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

# press X: a click in the tab bar, then the pointer out of the way.
press() {
  click "$1" 45
  xdotool mousemove 1919 1199
  wait_idle
}

scenario() {
  wait_idle 20
  xdotool mousemove 1919 1199
  wait_idle
  shot open
  press 101
  shot front
  press 1045
  shot closed
  # shellcheck disable=SC2154  # shoot.sh sets work, app_env, bin and log
  (cd "$work/files" && exec env -i "${app_env[@]}" timeout 20 "$bin" diff-theme.rs) >>"$log" 2>&1 \
    || die "the second launch did not hand the file over"
  wait_idle 20
  press 50
  shot document
  press 101
  shot behind
  key ctrl+f
  wait_idle
  shot find
}
