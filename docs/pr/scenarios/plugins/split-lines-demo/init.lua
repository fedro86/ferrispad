local M = { name = "split-lines-demo", version = "0.1.0", description = "screenshot fixture" }

-- Opening a file named diff-me.txt shows a diff tab of twelve lines a side,
-- line numbers on (T0219: they follow the view zoom).
local function lines(value)
  local out = {}
  for i = 1, 12 do
    out[#out + 1] = string.format("let size_%d = %d;", i, value + i)
  end
  return table.concat(out, "\n") .. "\n"
end

function M.on_document_open(api, path)
  if not path:match("diff%-me%.txt$") then
    return nil
  end
  return {
    split_view = {
      title = "Review: sizes",
      display_mode = "tab",
      left = { label = "before", content = lines(10), line_numbers = true },
      right = { label = "after", content = lines(20), line_numbers = true },
    },
  }
end

return M
