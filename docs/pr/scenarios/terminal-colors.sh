# Scenario: colored terminal output on the theme's background (T0181).
#
# The fixture plugin plugins/terminal-demo (Plugins → Terminal Demo →
# Show Colors) prints the opened fixture
# terminal-colors.ans with `cat` in the terminal panel: the 16 ANSI colors,
# an `ls`-like line, a test run, 256-color and RGB samples, reverse video
# and colored cell backgrounds. `cat` is approved for it in settings.json,
# so no permission prompt opens.

SETTINGS_EXTRA='"plugins_enabled": true, "plugin_approvals": {"dir:terminal-demo": {"approved_commands": ["cat"], "denied_commands": []}}'
OPEN_FILES=(terminal-colors.ans)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/terminal-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

scenario() {
  wait_idle 20
  # Plugins → Terminal Demo → Show Colors
  click 224 14
  click 244 89
  click 505 137
  wait_idle 20
  shot terminal-colors
}
