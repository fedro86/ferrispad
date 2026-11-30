# Scenario: the dot of unsaved changes in the close mark's slot (T0154).
#
# Four tabs from a saved session, a.txt to d.txt, a.txt active. A click on
# a tab and a typed character make b.txt and then c.txt dirty, then d.txt
# becomes the active tab, clean. Shots:
#   dirty-inactive  a clean, b and c dirty (inactive), d clean and active;
#   dirty-active    c, dirty, is the active tab;
#   hover-dot       the pointer on b.txt's dot: the slot shows the close
#                   mark on its hover square;
#   close-prompt    the whole screen after a click on that dot: the
#                   unsaved-changes prompt.
# The clicks are at text size 13 in a 1100x740 window, on each tab's label
# both on master (where a dirty tab grows by "● ") and on T0154's branch.
# (Ctrl+Tab is not used: under Xvfb the keys stayed in a.txt.) DOT_X and
# DOT_Y put the pointer on b.txt's slot on the branch.

SETTINGS_EXTRA='"session_restore": "SavedFiles"'

docs=()
for f in a b c d; do
  printf '%s\n' "$f" > "$work/files/$f.txt"
  docs+=("{\"file_path\": \"$work/files/$f.txt\", \"display_name\": \"$f.txt\", \"cursor_position\": 0, \"temp_file\": null, \"was_dirty\": false, \"group_index\": null}")
done
session_dir=$XDG_DATA_HOME/ferrispad/session/default
mkdir -p "$session_dir"
{
  printf '{"version": 1, "active_index": 0, "documents": [\n'
  (IFS=,; printf '%s\n' "${docs[*]}")
  printf '], "groups": []}\n'
} > "$session_dir/session.json"

scenario() {
  wait_idle 20
  click 85 49
  type x
  click 150 49
  type x
  click 215 49
  point 600 400
  point 601 400
  wait_idle
  shot dirty-inactive
  click 150 49
  point 600 400
  wait_idle
  shot dirty-active
  # b.txt's slot: point twice (FLTK's first event there is the Enter, the
  # second a Move, which draws the hover).
  point "${DOT_X:-108}" "${DOT_Y:-51}"
  point "$(( ${DOT_X:-108} + 1 ))" "${DOT_Y:-51}"
  wait_idle
  shot hover-dot
  # A click on the dot closes b.txt, which has unsaved changes: the
  # unsaved-changes prompt (a themed FLTK dialog, no file dialog). On
  # master the same click lands on b.txt's label and selects it.
  click "$(( ${DOT_X:-108} + 1 ))" "${DOT_Y:-51}"
  sleep 1
  wait_idle
  shot_screen close-prompt
}
