# Scenario: the official plugins load and run (T0218).
#
# Installs the five official plugins (file-explorer, yaml-json-viewer,
# git-diff, rust-lint and python-lint) from a checkout of
# fedro86/ferrispad-plugins at target/ferrispad-plugins (gitignored); the
# run stops if it is missing:
#
#   git clone --depth 1 https://github.com/fedro86/ferrispad-plugins target/ferrispad-plugins
#
# shoot.sh sources a scenario on the host with a clean environment, so the
# checkout is found next to the scenario, not through a variable. The
# plugins' commands are approved in settings.json, so no permission prompt
# opens.
#
# yaml-json-viewer's "Default Expand Depth" is "2.5": the plugin passes
# tonumber() of it, 2.5, as the tree's expand_depth, the one place where an
# official plugin can hand FerrisPad a number with a fraction (mlua 0.10
# truncated it; mlua 0.12.2 refuses it unless FerrisPad truncates it). The
# shot cannot show the depth: the YAML panel opens its first level only,
# whatever the depth, on master too. The unit tests check the value.
#
# Shows the Plugins menu (every plugin loaded), the YAML tree of
# fixtures/nested.yaml (opened by the plugin when the file opens, then by
# Ctrl+Shift+Y), the file explorer (Ctrl+Shift+E, the scan_dir API), and
# Rust Lint's "Run All Checks" on fixtures/hello.rs: cargo is not on the
# run's PATH, so the plugin says so in a status banner.

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
official=$scenario_dir/../../../target/ferrispad-plugins
[ -d "$official/yaml-json-viewer" ] || { echo "no checkout of fedro86/ferrispad-plugins at $official" >&2; exit 2; }

approve() { printf '"dir:%s": {"approved_commands": [%s], "denied_commands": []}' "$1" "$2"; }
SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off",
  "plugin_configs": {"yaml-json-viewer": {"params": {"expand_depth": "2.5"}}},
  "plugin_approvals": {'"$(approve git-diff '"git"'), $(approve rust-lint '"cargo"'), $(approve python-lint '"ruff", "pyright"')"'}'
OPEN_FILES=(hello.rs nested.yaml)

mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
for p in file-explorer yaml-json-viewer git-diff rust-lint python-lint; do
  cp -r "$official/$p" "$XDG_CONFIG_HOME/ferrispad/plugins/"
done

scenario() {
  wait_idle 20
  menu Plugins
  shot plugins-menu
  key Escape
  key ctrl+shift+y
  wait_idle 20
  shot yaml-tree
  key ctrl+shift+e
  wait_idle 20
  shot file-explorer
  click 300 49   # the hello.rs tab
  wait_idle 20
  # Plugins → Rust Lint → Run All Checks
  menu Plugins
  click 227 160
  wait_idle
  shot rust-lint-menu
  click 514 208
  wait_idle 30
  shot rust-lint-run
}
