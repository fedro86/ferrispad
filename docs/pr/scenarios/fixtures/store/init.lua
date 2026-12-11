-- A plugin's entry point.
local M = {}

function M.on_document_open(api, path)
  api:set_status("Opened " .. path)
end

return M
