local M = { name = "diff-demo", version = "0.1.0", description = "screenshot fixture" }

-- Opening a file named diff-me.txt shows a diff tab, as a review would.
function M.on_document_open(api, path)
  if not path:match("diff%-me%.txt$") then
    return nil
  end
  return {
    split_view = {
      title = "Review: tab sizes",
      display_mode = "tab",
      left = { label = "before", content = "let size = 11;\n" },
      right = { label = "after", content = "let size = 13;\n" },
    },
  }
end

return M
