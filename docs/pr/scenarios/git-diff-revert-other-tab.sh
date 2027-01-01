# Scenario: Revert to HEAD in a diff whose document is not the active one
# (T0274). The published Git Diff plugin, in tabs, in a real git repository:
# HEAD has notes.txt and todo.md without their last line. The diff of todo.md
# is opened, then the one of notes.txt, then the tab of todo.md, the diff's
# tab, and Revert to HEAD. "reverted": before, todo.md loses its line and
# notes.txt keeps its own; after, notes.txt is in front, as at HEAD. "typed":
# an x typed then, without a click in the editor, goes into the document in
# front. "notes" and "todo": the two documents then.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Off",
  "plugin_approvals": {"dir:git-diff": {"approved_commands": ["git"]}},
  "plugin_configs": {"git-diff": {"params": {"display_mode": "tab"}}}'
OPEN_FILES=(notes.txt todo.md)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"
mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins"
cp -r "$scenario_dir/../../../tests/fixtures/official_plugins/git-diff" \
  "$XDG_CONFIG_HOME/ferrispad/plugins/"

# shoot.sh copies the whole files over these, before the app starts.
# shellcheck disable=SC2154  # shoot.sh sets work
in_repo() { GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 git -C "$work/files" "$@"; }
in_repo init -q
for name in "${OPEN_FILES[@]}"; do
  head -n -1 "$scenario_dir/fixtures/$name" > "$work/files/$name"
done
in_repo add .
in_repo -c user.name=T -c user.email=t@example.com commit -q -m notes

tab() { click "$1" 49; xdotool mousemove 1919 1199; wait_idle; }
NOTES=40 TODO=125 DIFF=985 # the places of the tabs
diff_of() { tab "$1"; key ctrl+shift+d; wait_idle 20; }
# revert X: the button at X, then its answer. Then the main window is active
# again, as a window manager does it.
revert() {
  click "$1" 108
  focus '^Revert to HEAD$'
  xdotool key Return
  sleep 1
  focus_main
  xdotool mousemove 1919 1199
  wait_idle
}

scenario() {
  wait_idle 20
  diff_of "$TODO"
  diff_of "$NOTES"
  tab "$TODO"
  tab "$DIFF"
  shot diff
  revert 948
  shot reverted
  xdotool key x
  wait_idle
  shot typed
  tab "$NOTES"
  shot notes
  tab "$TODO"
  shot todo
}
