# Scenario: MCP's reload_file when the file is gone, for a file with a long
# name in the smallest window, 364 x 271 (T0261). The notice shows whole, its
# name shortened in the middle. Steps: _mcp-call.sh. Another name:
# mcp-reload-file-gone-rtl.sh.

LONG_FIXTURE=${LONG_FIXTURE:-generated-night-shift-export-from-the-warehouse-scanner-2026-12-31.txt}
SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=("$LONG_FIXTURE")

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"
# shellcheck source=/dev/null
source "$scenario_dir/_mcp-call.sh"
gen_fixture "$LONG_FIXTURE" 93

scenario() {
  local file=$work/files/$LONG_FIXTURE call
  xdotool windowsize "$wid" 364 271
  wait_idle
  rm "$file"
  mcp_call reload_file "$file" &
  call=$!
  sleep 1
  shot gone-min
  wait "$call"
}
