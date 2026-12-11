local M = { name = "surfaces-demo", version = "0.1.0", description = "screenshot fixture" }

-- Opening a file shows a warning toast (it lasts 4 s).
function M.on_document_open(api, path)
  return { status_message = { level = "warning", text = "A warning toast" } }
end

return M
