# Scenario: MCP's show_diff with only the last ten lines of notes.log open
# (T0254). Another program changes the last line and adds one, then a client
# calls show_diff as the bridge does, with the port and token of the run's
# own FerrisPad. Before: the 90 lines before the tail show as added. After:
# the changed line and the new one. Then the tail's own tab. The answer goes
# to the log. Steps: _session-part-steps.sh.

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()
tail_lines=10

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_session-part-steps.sh"

seq -f 'line %03g of the notes' 1 100 > "$notes"
write_session "$(tail_entry)"

# show_diff PATH: the call, and its answer in the log.
show_diff() {
  local port token reply
  { read -r port; read -r token; } < "$XDG_CONFIG_HOME/ferrispad/mcp-port"
  exec 3<>"/dev/tcp/127.0.0.1/$port"
  printf '{"auth":"%s"}\n' "$token" >&3
  printf '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"show_diff","arguments":{"path":"%s"}}}\n' "$1" >&3
  IFS= read -r -t 10 reply <&3 || die "show_diff did not answer"
  exec 3>&-
  # shellcheck disable=SC2154  # shoot.sh sets log
  echo "show_diff: $reply" >> "$log"
}

scenario() {
  sed -i '$s/.*/line 100, changed by another program/' "$notes"
  echo 'line 101, new' >> "$notes"
  show_diff "$notes"
  wait_idle 20
  shot diff
  click 60 45
  wait_idle
  shot tab
}
