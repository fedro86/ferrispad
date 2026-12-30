local M = { name = "edit-pane-demo", version = "0.1.0", description = "screenshot fixture" }

-- Opening a file named diff-me.txt shows a split view below the document,
-- its right pane editable (T0250).
function M.on_document_open(api, path)
  if not path:match("diff%-me%.txt$") then
    return nil
  end
  return {
    split_view = {
      title = "Review: tab sizes",
      display_mode = "panel",
      left = { label = "before", content = "let size = 11;\nlet pad = 4;\n" },
      right = {
        label = "after, editable",
        content = "let size = 13;\nlet pad = 6;\n",
        read_only = false,
      },
      actions = { { label = "Reject", action = "reject" } },
    },
  }
end

return M
