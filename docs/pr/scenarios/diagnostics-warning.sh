# Scenario: the diagnostics panel with warnings only (T0179): its header is
# the orange warning bar. A copy of the fixture plugin plugins/tree-demo,
# made in the run's throwaway config dir, keeps only its warning.

SETTINGS_EXTRA='"plugins_enabled": true'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/tree-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"
sed -i -E '/level = "(error|info|hint)"/d' "$XDG_CONFIG_HOME/ferrispad/plugins/tree-demo/init.lua"

scenario() {
  wait_idle 20
  shot diagnostics-warning
}
