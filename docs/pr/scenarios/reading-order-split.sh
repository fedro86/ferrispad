# Scenario: the reading order in a split view (T0231). The fixture plugin
# plugins/diff-demo opens a diff tab for fixtures/diff-me.txt; Ctrl + Right
# Shift lays out both panes from the right, and the file's own tab too.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/reading-order-split.sh <outdir> --font 18

SETTINGS_EXTRA="\"plugins_enabled\": true"
OPEN_FILES=(diff-me.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/diff-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  wait_idle 20
  shot split-plain
  click 300 400
  key ctrl+Shift_R
  shot split-rtl
}
