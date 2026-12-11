# Scenario: a plugin's tree view whose node labels hold '/' and '\' (T0175).
#
# A fixture plugin, "tree-labels", shows a tree when a document opens:
# "a/b.txt", "c\d.txt", a folder "notes/2026" with a child, and an
# ordinary "plain.txt". Shows whether each label is one node, drawn as
# written.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(notes.txt)

d=$XDG_CONFIG_HOME/ferrispad/plugins/tree-labels
mkdir -p "$d"
cat > "$d/plugin.toml" <<'TOML'
name = "tree-labels"
version = "0.1.0"
description = "Screenshot fixture: tree labels with slashes"

[permissions]
TOML
cat > "$d/init.lua" <<'LUA'
local M = { name = "tree-labels", version = "0.1.0", description = "screenshot fixture" }
local function tree()
  return {
    title = "labels",
    persistent = true,
    expand_depth = -1,
    root = { label = "project", expanded = true, children = {
      { label = "a/b.txt" },
      { label = "c\\d.txt" },
      { label = "notes/2026", children = { { label = "january.txt" } } },
      { label = "plain.txt" },
    } },
  }
end
function M.on_document_open(api, path)
  return { tree_view = tree() }
end
return M
LUA

scenario() {
  wait_idle 20
  shot tree
}
