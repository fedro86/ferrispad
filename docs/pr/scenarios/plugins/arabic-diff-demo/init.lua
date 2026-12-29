local M = { name = "arabic-diff-demo", version = "0.1.0", description = "screenshot fixture" }

-- Opening arabic-dots.txt shows a diff tab: Arabic letters on the right only,
-- and many lines, so rows of two heights would drift apart (T0234).
function M.on_document_open(api, path)
  if not path:match("arabic%-dots%.txt$") then
    return nil
  end
  local left, right = {}, {}
  for i = 1, 24 do
    left[i] = "line " .. i .. " of the text"
    right[i] = i % 6 == 0 and "line " .. i .. ": يصل إلي بيت" or left[i]
  end
  return {
    split_view = {
      title = "Review: a translation",
      display_mode = "tab",
      left = { label = "before", content = table.concat(left, "\n"), line_numbers = true },
      right = { label = "after", content = table.concat(right, "\n"), line_numbers = true },
    },
  }
end

return M
