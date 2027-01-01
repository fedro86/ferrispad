-- At a save, adds a line with its name at the end of the text (T0271).
local M = { name = "3-sign", version = "0.1.0", description = "Signs the text at a save" }

function M.on_document_save(_, _, content)
  return content .. "signed by " .. M.name .. "\n"
end

return M
