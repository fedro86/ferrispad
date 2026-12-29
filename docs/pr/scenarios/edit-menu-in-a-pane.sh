# Scenario: the Edit menu in a pane of the split view (T0250). The fixture
# plugin plugins/edit-pane-demo shows a split view with an editable right
# pane below the document fixtures/diff-me.txt. A click in the pane, then
# Edit > Select All and Edit > Cut: before T0250 the document above is
# emptied, after it the pane is. Edit > Undo brings the text back.

SETTINGS_EXTRA="\"plugins_enabled\": true"
OPEN_FILES=(diff-me.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/plugins/edit-pane-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

# Edit's items: Undo, Redo, Cut, Copy, Paste, Select All.
edit_menu() {
  menu Edit
  local i
  for ((i = 0; i < $1; i++)); do key Down; done
  key Return
}

scenario() {
  wait_idle 20
  shot open
  click 900 620
  edit_menu 6
  shot select-all
  edit_menu 3
  shot cut
  edit_menu 1
  shot undo
}
