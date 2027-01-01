# Scenario: which tab is drawn as active when a split or diff tab goes
# (T0269). An MCP client proposes an edit of notes.txt with preview_edit, then
# calls reload_file, which closes the review: "reloaded" must show the tab of
# notes.txt as the active one. Then a second review, and a second launch opens
# diff-me.txt, for which the fixture plugin plugins/edit-pane-demo shows a
# docked view in the review's place: "docked" must show the tab of diff-me.txt
# as the active one, and no review tab. The answers go to the log.

SETTINGS_EXTRA='"plugins_enabled": true, "single_instance": true, "session_restore": "Off"'
OPEN_FILES=(todo.md notes.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/edit-pane-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

# mcp TOOL ARGUMENTS: a client's call, and its answer in the log.
mcp() {
  local port token reply
  { read -r port; read -r token; } < "$XDG_CONFIG_HOME/ferrispad/mcp-port"
  exec 3<>"/dev/tcp/127.0.0.1/$port"
  printf '{"auth":"%s"}\n' "$token" >&3
  printf '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"%s","arguments":%s}}\n' "$1" "$2" >&3
  IFS= read -r -t 10 reply <&3 || die "$1 did not answer"
  exec 3>&-
  # shellcheck disable=SC2154  # shoot.sh sets log
  echo "$1: $reply" >> "$log"
}

scenario() {
  # shellcheck disable=SC2154  # shoot.sh sets work
  local notes=$work/files/notes.txt
  local edit="{\"path\": \"$notes\", \"old_string\": \"Never\", \"new_string\": \"Not\"}"
  wait_idle
  mcp preview_edit "$edit"
  wait_idle 20
  shot review
  mcp reload_file "{\"path\": \"$notes\"}"
  wait_idle 20
  shot reloaded

  mcp preview_edit "$edit"
  wait_idle 20
  cp "$scenario_dir/fixtures/diff-me.txt" "$work/files/"
  # shellcheck disable=SC2154  # shoot.sh sets app_env and bin
  (cd "$work/files" && exec env -i "${app_env[@]}" timeout 20 "$bin" diff-me.txt) >>"$log" 2>&1 \
    || die "the second launch did not hand the file over"
  wait_idle 20
  shot docked
}
