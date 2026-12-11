# Scenario: the plugin permission request at startup (T0167).
#
# A fixture plugin, "Python Lint", asks to run four commands: a plain one,
# one with '@', one with '&', and one with an invisible zero-width space
# after "mypy". Its description has a line break. Shows how the prompt
# draws the plugin's name, its description and each command it asks for.
# The prompt is closed with Escape, so nothing is approved.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=()

d=$XDG_CONFIG_HOME/ferrispad/plugins/python-lint
mkdir -p "$d"
printf 'return {}\n' > "$d/init.lua"
cat > "$d/plugin.toml" <<TOML
name = "Python Lint"
version = "1.0.0"
description = "Lints Python files.\nRuns on every save."

[permissions]
execute = ["ruff", "npm@10", "R&D-check", "mypy$(printf '\342\200\213')"]
TOML

scenario() {
  shot prompt '^Plugin Permission Request$'
  local w
  w=$(xdotool search --all --onlyvisible --pid "$pid" --name '^Plugin Permission Request$' | tail -1)
  xdotool windowfocus --sync "$w"; wait_idle
  key Escape
}
