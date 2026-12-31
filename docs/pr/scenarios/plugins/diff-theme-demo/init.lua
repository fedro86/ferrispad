local M = { name = "diff-theme-demo", version = "0.1.0", description = "screenshot fixture" }

-- Opening a file named diff-theme.rs shows a diff tab of highlighted Rust
-- code: plain, removed, added and modified lines, marked words, line numbers
-- and the plugin's own buttons (T0255).
local function code(size, pad)
  return table.concat({
    "// Widths of a tab.",
    "use std::fmt;",
    "",
    "fn tab_size(name: &str) -> usize {",
    "    let size = " .. size .. ";",
    "    let pad = " .. pad .. "; // more room",
    '    println!("{name}: {size}");',
    "    size + pad",
    "}",
    "",
  }, "\n")
end

function M.on_document_open(api, path)
  if not path:match("diff%-theme%.rs$") then
    return nil
  end
  local function side(label, size, pad, color)
    return {
      label = label,
      content = code(size, pad),
      line_numbers = true,
      highlights = {
        { line = 5, color = color, spans = { { start = 15, ["end"] = 17 } } },
        { line = 6, color = "modified" },
      },
    }
  end
  return {
    split_view = {
      title = "Review: tab sizes",
      display_mode = "tab",
      left = side("before", 11, 4, "removed"),
      right = side("after", 13, 6, "added"),
      actions = {
        { label = "Accept", action = "accept" },
        { label = "Reject", action = "reject" },
      },
    },
  }
end

return M
