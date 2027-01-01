# Scenario: a plugin whose on_document_save returns the whole file as it is
# on disk (T0267), with only the last ten lines of notes.log open, from a
# saved session. A line of the tail is changed, then File > Save. Before:
# nothing is said, and the file has its first thirty lines twice. After: the
# file has the tab's text, and a notice says that the plugin's change was
# left out. save-hook-tail-narrow.sh sets smallest_window. The log has the
# file's line count. Steps: _session-part-steps.sh.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Full"'
OPEN_FILES=()
tail_lines=10

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_session-part-steps.sh"

mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/save-hook-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"
seq -f 'line %03g of the notes' 1 40 > "$notes"
write_session "$(tail_entry)"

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
  shot saved
  # shellcheck disable=SC2154  # shoot.sh sets log
  echo "notes.log: $(wc -l < "$notes") lines, 'line 001' $(grep -c 'line 001' "$notes") time(s), 'my edit' $(grep -c 'my edit' "$notes") time(s)" >> "$log"
}
