local M = { name = "terminal-demo", version = "0.1.0", description = "screenshot fixture" }

-- The opened file is printed by `cat` in the terminal panel, so its ANSI
-- color codes reach the terminal exactly as a program would send them.
local function colors(path)
  return { terminal_view = { title = "colors", command = "cat", args = { path } } }
end

function M.on_menu_action(api, action, path, content)
  return colors(path)
end

return M
