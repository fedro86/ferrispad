# Scenario: the trust badge of an installed official plugin (T0174).
#
# The folder "python-lint" holds an official plugin as FerrisPad 0.9.10
# and earlier installed it: its .source file says tier "official" and
# carries no proof. A screenshot fixture has no signed registry checksums,
# so the registry (a cache file, so nothing is fetched) lists another
# version, and the plugin cannot be re-verified against it. Shows the
# badge on the Plugin Manager's Installed tab.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=(hello.rs)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/cache"
cp "$scenario_dir/plugins/registry-cache.json" "$XDG_CONFIG_HOME/ferrispad/cache/plugins.json"
d=$XDG_CONFIG_HOME/ferrispad/plugins/python-lint
mkdir -p "$d"
printf 'return {}\n' > "$d/init.lua"
cat > "$d/plugin.toml" <<'TOML'
name = "python-lint"
version = "1.0.0"
description = "Lints Python files"
TOML
cat > "$d/.source" <<'TOML'
tier = "official"
repo = ""
installed_version = "1.0.0"
installed_date = "2026-11-01"
TOML

win() { xdotool search --all --onlyvisible --pid "$pid" --name "$1" | tail -1; }
esc_in() { xdotool windowfocus --sync "$(win "$1")"; wait_idle; key Escape; }

scenario() {
  # Plugins → General → Plugin Manager… (Installed tab)
  click 224 14; click 223 41; click 523 113; shot plugin-manager '^Plugin Manager$'
  esc_in '^Plugin Manager$'
}
