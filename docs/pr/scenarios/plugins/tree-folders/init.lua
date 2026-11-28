local M = { name = "tree-folders", version = "0.1.0", description = "screenshot fixture" }

local function tree()
  return {
    title = "folders",
    persistent = true,
    expand_depth = 1,
    root = { label = "project", expanded = true, children = {
      { label = "src", children = {
        { label = "main.rs" },
        { label = "lib.rs" },
      } },
      { label = "docs", children = {
        { label = "guide.md" },
      } },
      { label = "README.md" },
    } },
  }
end

function M.on_document_open(api, path)
  return { tree_view = tree() }
end

return M
