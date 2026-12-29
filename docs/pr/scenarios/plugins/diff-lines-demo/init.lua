local M = { name = "diff-lines-demo", version = "0.1.0", description = "screenshot fixture" }

-- Opening a file named diff-me.txt shows a diff tab with a removed, an added
-- and a modified line, two of them with a changed word (T0247).
function M.on_document_open(api, path)
  if not path:match("diff%-me%.txt$") then
    return nil
  end
  return {
    split_view = {
      title = "Review: tab sizes",
      display_mode = "tab",
      left = {
        label = "before",
        content = "fn tab_size() {\n    let size = 11;\n    let pad = 4;\n    size + pad\n}\n",
        highlights = {
          { line = 2, color = "removed", spans = { { start = 15, ["end"] = 17 } } },
          { line = 3, color = "modified" },
        },
      },
      right = {
        label = "after",
        content = "fn tab_size() {\n    let size = 13;\n    let pad = 6;\n    size + pad\n}\n",
        highlights = {
          { line = 2, color = "added", spans = { { start = 15, ["end"] = 17 } } },
          { line = 3, color = "modified" },
        },
      },
    },
  }
end

return M
