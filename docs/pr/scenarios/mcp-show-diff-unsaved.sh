# Scenario: MCP's show_diff for a tab with unsaved edits (T0261). A line is
# typed in notes.txt and not saved, another program changes the file's
# second line, then a client calls show_diff. Before: the tab is loaded from
# the file and the typed line is lost. After: the diff shows, and the tab
# keeps the typed line. Then reload_file, with the same outcome. The answers
# go to the log. Steps: _mcp-call.sh.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(notes.txt)

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_mcp-call.sh"

scenario() {
  local file=$work/files/notes.txt
  type 'my unsaved line'
  key Return
  sed -i '2s/.*/A line changed by another program./' "$file"
  mcp_call show_diff "$file"
  wait_idle 20
  shot diff
  click 60 45
  wait_idle
  shot tab
  mcp_call reload_file "$file"
  wait_idle
}
