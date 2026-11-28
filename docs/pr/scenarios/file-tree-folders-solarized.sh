# Scenario: file-tree-folders.sh on Solarized (light) and Solarized (dark)
# (T0126), a second pair of built-in themes besides the Base16 Ocean one.

. "$(dirname "${BASH_SOURCE[0]}")/file-tree-folders.sh"
SETTINGS_EXTRA="$SETTINGS_EXTRA, \"syntax_theme_light\": \"SolarizedLight\", \"syntax_theme_dark\": \"SolarizedDark\""
