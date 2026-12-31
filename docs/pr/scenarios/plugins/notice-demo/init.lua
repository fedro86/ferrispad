local M = { name = "notice-demo", version = "0.1.0", description = "screenshot fixture" }
local count = 0

-- Every call shows a numbered notice and the green "All checks passed" bar.
function M.on_menu_action(api, action, path, content)
  count = count + 1
  return {
    status_message = { level = "info", text = "Check number " .. count },
    diagnostics = {},
  }
end

return M
