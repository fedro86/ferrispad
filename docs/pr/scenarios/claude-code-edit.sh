# Scenario: an edit by Claude Code, with the hooks its plugin writes (T0263).
# The bridge that Claude Code starts for the MCP tools is connected, as in a
# session. The hook before an edit runs with the edit's event, the file is
# changed, and the hook after it runs. Before: the hooks of version 0.4.0,
# which reach nothing. After: the preview, then the new text in the tab. The
# hooks are copies of the plugin's settings file (tests/fixtures/
# claude_code_plugin/). Exit codes and times go to the log.

SETTINGS_EXTRA='"session_restore": "Off"'
OPEN_FILES=(notes.txt)

hook_files=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../tests/fixtures/claude_code_plugin" && pwd)
hooks=settings-0.4.0.json
# shellcheck disable=SC2154  # shoot.sh sets bin
if "$bin" --help | grep -q -- --mcp-hook; then hooks=settings.local.json; fi

# hook EVENT: what Claude Code does for an Edit of notes.txt.
hook() {
  local command start status=0
  command=$(jq -r --arg e "$1" '.hooks[$e][0].hooks[0].command' "$hook_files/$hooks")
  start=$(date +%s%N)
  jq -nc --arg e "$1" --arg f "$work/files/notes.txt" --arg old "$old" --arg new "$new" \
    '{session_id: "abc123", hook_event_name: $e, tool_name: "Edit",
      tool_input: {file_path: $f, old_string: $old, new_string: $new, replace_all: false}}' |
    HOME=$work/home sh -c "${command//\/path\/to\/FerrisPad/$bin}" || status=$?
  # shellcheck disable=SC2154  # shoot.sh sets log
  echo "$hooks $1: exit $status, $((($(date +%s%N) - start) / 1000000)) ms" >> "$log"
}

scenario() {
  local file=$work/files/notes.txt old new bridge bridge_pid
  # The old hooks look for the port under ~/.config.
  mkdir -p "$work/home"
  ln -s "$XDG_CONFIG_HOME" "$work/home/.config"
  old=$(sed -n 2p "$file")
  new='A line that Claude Code wrote.'
  exec {bridge}> >(exec "$bin" --mcp-server >> "$log")
  bridge_pid=$!
  echo '{"jsonrpc":"2.0","id":1,"method":"initialize"}' >&"$bridge"
  wait_idle

  hook PreToolUse
  wait_idle
  shot preview
  sed -i "2s/.*/$new/" "$file"
  hook PostToolUse
  wait_idle
  shot reloaded
  kill "$bridge_pid"
  exec {bridge}>&-
}
