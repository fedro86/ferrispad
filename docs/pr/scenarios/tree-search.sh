# Scenario: typing in the tree panel's search box (T0179).
#
# The fixture plugin plugins/tree-demo opens a tree panel. Its search box
# shows "Find..." until it is clicked. The run clicks it, types "mod", and
# selects what was typed, so the shots show the typed text and the
# selection in the theme's colors. Copied into the run's throwaway config
# dir at source time, as file-tree.sh does.

SETTINGS_EXTRA='"plugins_enabled": true'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/tree-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  wait_idle 20
  shot tree-search-idle
  # The search box, under the panel's header.
  click 110 84
  type mod
  shot tree-search-typed
  key ctrl+a
  shot tree-search-selected
}
