-- Its save hook always fails (T0271).
local M = { name = "2-broken", version = "0.1.0", description = "Fails at a save" }

function M.on_document_save()
  error("no formatter found")
end

return M
