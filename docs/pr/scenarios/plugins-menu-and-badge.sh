# Scenario: the trust badge on the Plugin Manager's Official tab (T0171).
#
# The fixture plugin plugins/dialogs-demo is installed and approved (under
# its folder, and under its name for builds before 0.9.11). The registry
# comes from a cache file, so nothing is fetched. It holds two entries: an
# ordinary one, and one whose author is an e-mail address, with an '@'.
# Shows the Installed tab, then where each Official row draws its badge.
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off", "plugin_approvals": {"dialogs-demo": {"approved_commands": ["ruff"]}, "dir:dialogs-demo": {"approved_commands": ["ruff"]}}'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins" "$XDG_CONFIG_HOME/ferrispad/cache"
cp -r "$scenario_dir/plugins/dialogs-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"
cat > "$XDG_CONFIG_HOME/ferrispad/cache/plugins.json" <<'JSON'
{"version":1,"updated":"2026-11-26T00:00:00Z","plugins":[
{"name":"python-lint","version":"9.9.9","description":"Lints Python files","path":"python-lint/","author":"ann","license":"MIT","tags":["lint"],"min_ferrispad_version":"0.9.0","readme_url":"https://example.invalid/readme"},
{"name":"notes-sync","version":"1.0.0","description":"Syncs notes","path":"notes-sync/","author":"bob@example.org","license":"MIT","tags":["sync"],"min_ferrispad_version":"0.9.0","readme_url":"https://example.invalid/readme"}
]}
JSON

scenario() {
  # Plugins → General → Plugin Manager… (Installed tab), then Official.
  click 224 14; click 223 41; click 523 113; shot plugin-manager '^Plugin Manager$'
  click_in '^Plugin Manager$' 109 25; shot plugin-manager-official '^Plugin Manager$'
  close '^Plugin Manager$'
}
