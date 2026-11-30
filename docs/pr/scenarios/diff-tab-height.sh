# Scenario: an open diff tab leaves the window's height alone (T0150).
#
# From ferrispad-90's review probe. The fixture plugin plugins/diff-demo
# opens a diff tab (a split view in tab mode) for fixtures/diff-me.txt;
# then eight clicks on the diff tab, each one a Message, so eight loop
# turns that each read the minimum window size. Before T0150 every turn
# grew the window by three text lines, until the screen stopped it and the
# status bar was pushed off. Window: settings.json's 1100x740 (shoot.sh).

SETTINGS_EXTRA="\"plugins_enabled\": true"
OPEN_FILES=(diff-me.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  wait_idle 20
  shot diff-open
  # The diff tab sits left of the "+" at the bar's right end (y ~ 46).
  for _ in 1 2 3 4 5 6 7 8; do
    click 980 46
  done
  point 600 400
  wait_idle
  shot diff-after-8-clicks
}
