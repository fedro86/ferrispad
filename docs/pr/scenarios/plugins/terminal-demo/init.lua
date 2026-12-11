local M = { name = "terminal-demo", version = "0.1.0", description = "screenshot fixture" }

-- The opened file is printed by `cat` in the terminal panel, so its ANSI
-- color codes reach the terminal exactly as a program would send them.
function M.on_document_open(api, path)
  return { terminal_view = { title = "colors", command = "cat", args = { path } } }
end

return M
