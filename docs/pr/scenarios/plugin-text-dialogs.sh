# Scenario: plugin text with '@', '&' and line breaks in the tree header,
# the diagnostics rows and the Plugin Manager's Installed rows (T0176).
#
# A fixture plugin, "Tree Notes", shows a tree and three diagnostics when
# a document opens. Its version, description, tree title and diagnostic
# messages hold '@', '&' or a line break. The registry comes from a cache
# file, so the Plugin Manager fetches nothing.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(notes.txt)

p=$XDG_CONFIG_HOME/ferrispad/plugins
mkdir -p "$p/tree-notes" "$XDG_CONFIG_HOME/ferrispad/cache"
scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
cp "$scenario_dir/plugins/registry-cache.json" "$XDG_CONFIG_HOME/ferrispad/cache/plugins.json"
cat > "$p/tree-notes/plugin.toml" <<'TOML'
name = "Tree Notes"
version = "1.0@beta"
description = "Syncs notes for R&D@home.\nSecond line of the description"

[permissions]
TOML
cat > "$p/tree-notes/init.lua" <<'LUA'
local M = { name = "Tree Notes", version = "1.0@beta", description = "screenshot fixture" }
local function tree()
  return {
    title = "Files@x\nsecond line",
    persistent = true,
    root = { label = "project", expanded = true, children = {
      { label = "plain.txt" },
    } },
  }
end
local function diags()
  return {
    { line = 1, column = 4, message = "first\nsecond line of the message", level = "error" },
    { line = 2, column = 9, message = "R&D@home stays whole", level = "warning" },
    { line = 3, column = 1, message = "third", level = "info" },
  }
end
function M.on_document_open(api, path)
  return { tree_view = tree(), diagnostics = diags() }
end
return M
LUA

win() { xdotool search --all --onlyvisible --pid "$pid" --name "$1" | tail -1; }
esc_in() { xdotool windowfocus --sync "$(win "$1")"; wait_idle; key Escape; }

scenario() {
  wait_idle 20
  shot main
  # Plugins → General → Plugin Manager… (Installed tab)
  click 224 14; click 223 41; click 524 113; shot manager '^Plugin Manager$'
  esc_in '^Plugin Manager$'
}
