# Scenario: the Plugin Manager's Installed tab with a plugin that FerrisPad
# does not load (T0177).
#
# Two plugins: the fixture plugins/dialogs-demo (loaded, approved under its
# folder and, for builds before 0.9.11, under its name), and a folder
# "pythoen-lint" whose plugin name, "Pythön Lint", has a letter outside
# ASCII, which 0.9.11 does not load. The registry comes from a cache file,
# so nothing is fetched. Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off", "plugin_approvals": {"dialogs-demo": {"approved_commands": ["ruff"]}, "dir:dialogs-demo": {"approved_commands": ["ruff"]}}'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"
install_demo_plugin
d=$XDG_CONFIG_HOME/ferrispad/plugins/pythoen-lint
mkdir -p "$d"
printf 'return {}\n' > "$d/init.lua"
printf 'name = "Pyth\\u00f6n Lint"\nversion = "1.0.0"\ndescription = "A plugin whose name is not ASCII"\n' > "$d/plugin.toml"

scenario() {
  # Plugins → General → Plugin Manager… (Installed tab).
  click 224 14; click 223 41; click 523 113; shot plugin-manager '^Plugin Manager$'
  close '^Plugin Manager$'
}
