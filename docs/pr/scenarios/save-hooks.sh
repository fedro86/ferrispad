# Scenario: three plugins with an on_document_save (T0271): the first and the
# third add a line with their name, the one between them fails. A line of
# notes.txt is changed, then File > Save. Before: the file has the third's
# line only, and nothing is said. After: it has both lines, and the failure is
# shown. The log has the file after the save; the editor shows the tab's text,
# which a save does not change. save-hooks-narrow.sh sets smallest_window.

SETTINGS_EXTRA='"plugins_enabled": true'

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir"/plugins/save-hooks/* "$XDG_CONFIG_HOME/ferrispad/plugins/"
OPEN_FILES=(notes.txt)

scenario() {
  click 300 200
  key ctrl+Home
  type 'my edit, '
  if [ -n "${smallest_window:-}" ]; then
    # shellcheck disable=SC2154  # shoot.sh sets wid
    xdotool windowsize "$wid" 316 400
    wait_idle
  fi
  menu File; click 21 112 # Save
  # At once: the notice goes away by itself.
  shot "saved${smallest_window:+-narrow}"
  # shellcheck disable=SC2154  # shoot.sh sets work and log
  { echo "notes.txt after the save:"; cat "$work/files/notes.txt"; } >> "$log"
}
