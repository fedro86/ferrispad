# Scenario: every tab group color in the tab bar (T0180): four expanded
# groups (a named pill, its tab with the color underline) and three
# collapsed ones (a chip with "name (1)"), from a saved session written
# into the run's own XDG_DATA_HOME before the app starts. Then the pointer
# on a pill and on a chip, for their hover color.
#
#   .claude/skills/new-pr/compare.sh docs/pr/scenarios/tab-group-colors.sh \
#       ~/Code/personal/ferrispad-wt/uitest-T0180 --size 1400x400

SETTINGS_EXTRA='"session_restore": "SavedFiles"'
OPEN_FILES=()

fixtures_dir=$(dirname "$scen")/fixtures
session_files=(notes.txt todo.md hello.rs 'R&D.md' 'notes@home.md' editor.rs diff-me.txt sample.ps1)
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
  $(doc 'notes@home.md' 3),
  $(doc editor.rs 4),
  $(doc diff-me.txt 5),
  $(doc sample.ps1 6)
 ], "last_open_directory": null, "groups": [
  {"name": "red", "color": "Red", "collapsed": false},
  {"name": "orange", "color": "Orange", "collapsed": false},
  {"name": "yellow", "color": "Yellow", "collapsed": true},
  {"name": "green", "color": "Green", "collapsed": false},
  {"name": "blue", "color": "Blue", "collapsed": true},
  {"name": "purple", "color": "Purple", "collapsed": false},
  {"name": "grey", "color": "Grey", "collapsed": true}
 ], "instance_id": null}
EOF

scenario() {
  shot groups
  # The pointer on the "green" pill, on the "blue (1)" chip, then on the ×
  # of the inactive tab "todo.md" (positions at --size 1400x400, font 16).
  point 516 50
  wait_idle
  shot hover-pill
  point 726 50
  wait_idle
  shot hover-chip
  point 218 50
  wait_idle
  shot hover-close
}
