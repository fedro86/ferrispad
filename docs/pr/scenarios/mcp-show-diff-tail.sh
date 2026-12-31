# Scenario: MCP's show_diff with only the last ten lines of notes.log open
# (T0254). Another program changes the last line and adds one, then a client
# calls show_diff as the bridge does, with the port and token of the run's
# own FerrisPad. Before: the 90 lines before the tail show as added. After:
# the changed line and the new one. Then the tail's own tab. The answer goes
# to the log. Steps: _session-part-steps.sh, _mcp-call.sh.

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()
tail_lines=10

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_session-part-steps.sh"
# shellcheck source=/dev/null
source "$scenario_dir/_mcp-call.sh"

seq -f 'line %03g of the notes' 1 100 > "$notes"
write_session "$(tail_entry)"

scenario() {
  sed -i '$s/.*/line 100, changed by another program/' "$notes"
  echo 'line 101, new' >> "$notes"
  mcp_call show_diff "$notes"
  wait_idle 20
  shot diff
  click 60 45
  wait_idle
  shot tab
}
