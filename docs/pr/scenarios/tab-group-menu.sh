# Scenario: the tab context menu's "Move to group" (T0130).
#
# Before the app starts, this file writes a saved session into the run's
# own XDG_DATA_HOME (shoot.sh's throwaway dirs): an ungrouped tab first,
# then four collapsed groups named "a/b", "R&D", "notes" (blue) and "notes"
# (green), one fixture each. A right-click on the ungrouped tab opens the
# context menu; Down, Down, Right opens "Move to group". Before T0130 the
# names are read as menu syntax ("a/b" a submenu, "R&D" as "RD") and the
# two "notes" give one item; after, each group is one item, as typed.
# Then Down three times and Return picks the fourth item ("notes (Green)"
# after T0130), and the tab bar shows where notes.txt went.
#
#   .claude/skills/new-pr/compare.sh docs/pr/scenarios/tab-group-menu.sh \
#       ~/Code/personal/ferrispad-wt/uitest-T0130 --size 900x500

SETTINGS_EXTRA='"session_restore": "SavedFiles"'
OPEN_FILES=()

fixtures_dir=$(dirname "$scen")/fixtures
session_files=(notes.txt todo.md hello.rs 'R&D.md' 'notes@home.md')
for f in "${session_files[@]}"; do cp "$fixtures_dir/$f" "$work/files/"; done
doc() { # FILE GROUP_INDEX
  printf '{"file_path": "%s", "display_name": "%s", "cursor_position": 0, "temp_file": null, "was_dirty": false, "group_index": %s}' \
    "$work/files/$1" "$1" "$2"
}
session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir"
cat > "$session_dir/session.json" <<EOF
{"version": 1, "active_index": 0, "documents": [
  $(doc notes.txt null),
  $(doc todo.md 0),
  $(doc hello.rs 1),
  $(doc 'R&D.md' 2),
  $(doc 'notes@home.md' 3)
 ], "last_open_directory": null, "groups": [
  {"name": "a/b", "color": "Blue", "collapsed": true},
  {"name": "R&D", "color": "Orange", "collapsed": true},
  {"name": "notes", "color": "Blue", "collapsed": true},
  {"name": "notes", "color": "Green", "collapsed": true}
 ], "instance_id": null}
EOF

scenario() {
  shot tabs
  point 60 47
  xdotool click 3
  wait_idle
  key Down
  key Down
  key Right
  shot_screen move-to-group
  key Down
  key Down
  key Down
  key Return
  shot moved
}
