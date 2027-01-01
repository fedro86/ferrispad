# Scenario: a click on a diagnostic of the last line, in a file with no newline
# at its end (T0272). The status bar and the cursor must show line 3; before,
# line 2. A copy of the fixture plugin plugins/tree-demo, made in the run's
# throwaway config dir, keeps only its warning, put on line 3, and no tree.

SETTINGS_EXTRA='"plugins_enabled": true'
OPEN_FILES=(last-line.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/tree-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"
sed -i -E '/level = "(error|info|hint)"/d; s/line = 2/line = 3/; s/tree_view = tree\(\), //' \
  "$XDG_CONFIG_HOME/ferrispad/plugins/tree-demo/init.lua"

scenario() {
  wait_idle 20
  # The panel's first row, 101 px above the window's bottom.
  # shellcheck disable=SC2154  # shoot.sh sets win_h
  click 150 $((win_h - 101))
  shot last-line
}
