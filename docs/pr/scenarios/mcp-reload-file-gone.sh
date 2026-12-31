# Scenario: MCP's reload_file when the file is gone (T0261), for a tab
# without edits. Before: a message box, and the client has no answer until
# the user closes it, or an error after 10 seconds. After: a notice over the
# editor, and the answer says at once why nothing was reloaded. The answer
# goes to the log. Steps: _mcp-call.sh.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(notes.txt)

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_mcp-call.sh"

scenario() {
  local file=$work/files/notes.txt call
  rm "$file"
  mcp_call reload_file "$file" &
  call=$!
  sleep 1
  shot_screen gone
  wait "$call"
}
