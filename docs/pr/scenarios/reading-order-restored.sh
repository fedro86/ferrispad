# Scenario: a session brings back a right-to-left document (T0231). Written
# into the run's own XDG_DATA_HOME before the app starts, as
# session-active-tab.sh does: rtl-mixed.txt with "reading_order", and
# notes.txt without it, as in a session from an earlier version.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/reading-order-restored.sh <outdir> --font 18

SETTINGS_EXTRA='"session_restore": "SavedFiles"'
OPEN_FILES=()

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir"
cp "$(dirname "$scen")"/fixtures/{rtl-mixed,notes}.txt "$work/files/"
entry() {
  printf '{"file_path": "%s", "display_name": "%s", "cursor_position": 0, "temp_file": null, "was_dirty": false, "group_index": null%s}' \
    "$work/files/$1" "$1" "$2"
}
cat > "$session_dir/session.json" <<EOF
{"version": 1, "active_index": 0, "documents": [
 $(entry rtl-mixed.txt ', "reading_order": "right-to-left"'),
 $(entry notes.txt '')
], "last_open_directory": null, "groups": [], "instance_id": null}
EOF

scenario() {
  wait_idle
  shot restored
  key ctrl+Tab
  shot restored-other
}
