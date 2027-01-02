# Scenario: every other kind of menu with a row under the pointer (T0276):
# a submenu of the menu bar, a tab's menu, the file tree's menu of a plugin,
# a choice of the Settings dialog and one of a plugin's settings. Before
# T0276 the row can hardly be told from the menu in the light themes, and
# in the dialogs' choices in the dark ones.
# The fixture plugin "tree-menu", with a context menu, is written here;
# plugins/dialogs-demo has the settings. Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off", "plugin_approvals": {"dir:dialogs-demo": {"approved_commands": ["ruff"]}}'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"
install_demo_plugin

d=$XDG_CONFIG_HOME/ferrispad/plugins/tree-menu
mkdir -p "$d"
cat > "$d/plugin.toml" <<'TOML'
name = "tree-menu"
version = "0.1.0"
description = "Screenshot fixture: a tree with a context menu"

[permissions]
TOML
cat > "$d/init.lua" <<'LUA'
local M = { name = "tree-menu", version = "0.1.0", description = "screenshot fixture" }
function M.on_document_open(api, path)
  return { tree_view = {
    title = "project",
    persistent = true,
    expand_depth = -1,
    root = { label = "project", expanded = true, children = {
      { label = "hello.rs" }, { label = "notes.txt" },
    } },
    context_menu = {
      { label = "Open", action = "open", target = "all" },
      { label = "Rename", action = "rename", target = "all" },
      { label = "Delete", action = "delete", target = "all" },
    },
  } }
end
return M
LUA

# The pointer's menu, with its second command highlighted.
open_menu() {
  xdotool click "${1:-3}"; sleep 0.5
  xdotool key Down; sleep 0.2; xdotool key Down; sleep 0.3
}

scenario() {
  wait_idle 20
  menu Format; key Down; key Right; key Down; shot submenu
  key Escape; key Escape; key Escape

  editor; point 290 45; open_menu; shot tab-menu; key Escape
  editor; point 90 119; open_menu; shot tree-menu; key Escape

  editor; menu File; click 40 377
  xdotool mousemove --window "$(window_of '^Settings$')" 150 200; sleep 0.2
  open_menu 1; shot settings-choice '^Settings$'; key Escape; close '^Settings$'

  # Plugins > Dialogs Demo > Settings...
  editor; click 224 14; click 244 89; click 498 113
  xdotool mousemove --window "$(window_of 'Settings$')" 150 232; sleep 0.2
  open_menu 1; shot plugin-choice 'Settings$'
}
