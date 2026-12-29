# Scenario: a rename to a name that is taken, from a plugin's tree (T0252).
#
# A fixture plugin lists the folder of the open files and renames with the
# steps and the message of the published File Explorer plugin (0.7.2).
# notes.txt is renamed to todo.md, which exists: before T0252 the tree is
# left with one file and todo.md has the text of notes.txt; after it a
# message, and both files. The log lists the files and their first lines.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(notes.txt todo.md)

. "$(dirname "${BASH_SOURCE[0]}")/_dialog-helpers.sh"

d=$XDG_CONFIG_HOME/ferrispad/plugins/file-explorer
mkdir -p "$d"
cat > "$d/plugin.toml" <<'TOML'
name = "file-explorer"
version = "0.1.0"
description = "Screenshot fixture: a tree with Rename"

[permissions]
TOML
cat > "$d/init.lua" <<'LUA'
local M = { name = "file-explorer", version = "0.1.0", description = "screenshot fixture" }
local function tree(api)
  local root, children = api:get_project_root(), {}
  for _, e in ipairs(api:list_dir(root) or {}) do
    children[#children + 1] = { label = e.name }
  end
  return { tree_view = {
    title = "files", persistent = true, expand_depth = -1,
    root = { label = "files", expanded = true, children = children },
    context_menu = {
      { label = "Rename...", action = "rename", target = "file", input = "Rename to:", prefill_name = true },
    },
  } }
end
function M.on_document_open(api) return tree(api) end
function M.on_widget_action(api, _, action, _, data)
  if action ~= "rename" then return {} end
  local root = api:get_project_root()
  local ok, err = api:rename(root .. "/" .. data.node_path[1], root .. "/" .. data.input_text)
  if not ok then
    return { status_message = { level = "error",
      text = "[File Explorer] Failed to rename: " .. (err or "unknown error") } }
  end
  return tree(api)
end
return M
LUA

list_files() { (cd "$work/files" && head -n 1 -- *); }

scenario() {
  wait_idle 20
  shot tree
  echo "--- before the rename"; list_files
  point 80 119
  xdotool click 3; wait_idle
  key Down; key Return; wait_idle
  shot dialog 'Rename'
  focus 'Rename'
  key ctrl+a
  type todo.md
  key Return
  wait_idle 3
  shot renamed
  echo "--- after the rename"; list_files
}
