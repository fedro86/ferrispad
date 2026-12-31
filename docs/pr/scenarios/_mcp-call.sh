# A call to the run's own MCP server (T0254, T0261), not a scenario.

# mcp_call TOOL PATH: calls TOOL with the file PATH as the bridge does, with
# the port and token of the run's own FerrisPad. Its answer goes to the log.
mcp_call() {
  local port token reply
  { read -r port; read -r token; } < "$XDG_CONFIG_HOME/ferrispad/mcp-port"
  exec 3<>"/dev/tcp/127.0.0.1/$port"
  printf '{"auth":"%s"}\n' "$token" >&3
  printf '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"%s","arguments":{"path":"%s"}}}\n' "$1" "$2" >&3
  IFS= read -r -t 15 reply <&3 || die "$1 did not answer"
  exec 3>&-
  # shellcheck disable=SC2154  # shoot.sh sets log
  echo "$1: $reply" >> "$log"
}
