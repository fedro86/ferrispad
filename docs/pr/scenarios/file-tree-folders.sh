# Scenario: the file tree's open/close boxes (T0126). The fixture plugin
# plugins/tree-folders shows a tree with "project" open (a "−" box) and
# the folders "src" and "docs" closed (a "+" box each). It is copied into
# the run's throwaway config dir here, at source time.

SETTINGS_EXTRA='"plugins_enabled": true'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/tree-folders" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  wait_idle 20
  shot tree-folders
}
