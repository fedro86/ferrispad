# Scenario: a diff tab with Arabic letters on its right side only (T0234): the
# two sides scroll together by lines, so their rows have one height.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/arabic-diff.sh <outdir>

SETTINGS_EXTRA="\"plugins_enabled\": true"
OPEN_FILES=(arabic-dots.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/arabic-diff-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"
# shellcheck source=/dev/null
source "$scenario_dir/_rtl-arabic-font.sh"

scenario() {
  wait_idle 20
  shot arabic-diff
}
