# Scenario: the "Open in Browser" question of the Plugin Manager's
# "Details" button (T0172).
#
# The Official tab lists two registry entries from a cache file, so nothing
# is fetched: one with a long readme link that has an '@scope' in its path,
# and one whose link has a user name before the host. Each popup is shot,
# then closed with Escape, so no link is ever opened.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off"'
OPEN_FILES=()

mkdir -p "$XDG_CONFIG_HOME/ferrispad/cache"
cat > "$XDG_CONFIG_HOME/ferrispad/cache/plugins.json" <<'JSON'
{"version":1,"updated":"2026-11-28T00:00:00Z","plugins":[
{"name":"long-link","version":"1.0.0","description":"A long readme link","path":"long-link/","author":"ann","license":"MIT","tags":["demo"],"min_ferrispad_version":"0.9.0","readme_url":"https://github.com/fedro86/ferrispad-plugins/tree/main/long-link/docs/@scope/a-really-long-path-segment/that/keeps/going/README.md"},
{"name":"user-name-link","version":"1.0.0","description":"A readme link with a user name","path":"user-name-link/","author":"ann","license":"MIT","tags":["demo"],"min_ferrispad_version":"0.9.0","readme_url":"https://docs@example.invalid/user-name-link/README.md"}
]}
JSON

win() { xdotool search --all --onlyvisible --pid "$pid" --name "$1" | tail -1; }
in_win() { xdotool mousemove --window "$(win "$1")" "$2" "$3"; sleep 0.2; xdotool click 1; wait_idle; }
esc_in() { xdotool windowfocus --sync "$(win "$1")"; wait_idle; key Escape; }

scenario() {
  # Plugins → General → Plugin Manager…, then the Official tab.
  click 224 14; click 223 41; click 330 113
  in_win '^Plugin Manager$' 109 25; shot official '^Plugin Manager$'
  # Row 1 "Details": the long link.
  in_win '^Plugin Manager$' 416 109; shot long-link '^Open in Browser$'
  esc_in '^Open in Browser$'
  # Row 2 "Details": the link with a user name before the host.
  in_win '^Plugin Manager$' 416 179; shot user-name-link '^Open in Browser$'
  esc_in '^Open in Browser$'
  esc_in '^Plugin Manager$'
}
