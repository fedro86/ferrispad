-- At a save, gives back the whole file as it is on disk (T0267).
local M = { name = "save-hook-demo", version = "0.1.0", description = "Returns the whole file at a save" }

function M.on_document_save(api, path)
  return api:read_file(path)
end

return M
