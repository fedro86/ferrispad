# Scenario: a plugin's status message (toast) and the split view's accept
# confirmation (T0173).
#
# A fixture plugin, "Notes Check", answers the opening of notes.txt with a
# status message and a split view whose accept button is labelled
# "Use version@2". Shows the toast, then the confirmation the accept button
# asks, which is closed with Escape (Cancel), so nothing is replaced.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(notes.txt)

d=$XDG_CONFIG_HOME/ferrispad/plugins/notes-check
mkdir -p "$d"
cat > "$d/plugin.toml" <<'TOML'
name = "Notes Check"
version = "0.1.0"
description = "Screenshot fixture: a toast and a split view"

[permissions]
TOML
cat > "$d/init.lua" <<'LUA'
local M = { name = "Notes Check", version = "0.1.0", description = "screenshot fixture" }
function M.on_document_open(api, path)
  return {
    status_message = { text = "Checked 2 lines", level = "info" },
    split_view = {
      title = "Review: notes",
      left = { label = "current", content = "Notes for a FerrisPad screenshot.\n" },
      right = { label = "version 2", content = "Notes for a FerrisPad screenshot, version 2.\n" },
      actions = { { label = "Use version@2", action = "accept" } },
    },
  }
end
return M
LUA

win() { xdotool search --all --onlyvisible --pid "$pid" --name "$1" | tail -1; }
esc_in() { xdotool windowfocus --sync "$(win "$1")"; wait_idle; key Escape; }

scenario() {
  # The toast shows for 4 s after the document opens.
  wait_idle 3
  shot toast
  # The split view's accept button, right of its title bar.
  click 883 432; shot accept-confirm '^Use version@2$'
  esc_in '^Use version@2$'
}
