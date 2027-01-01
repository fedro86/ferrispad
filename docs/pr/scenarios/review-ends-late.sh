# Scenario: a review that ends after a plugin's view took its place (T0270).
# An MCP client proposes an edit of notes.txt, a second launch opens
# diff-theme.rs, for which a fixture plugin shows a diff tab, and the client
# calls reload_file, which ends the review: "tab-after" must be as
# "tab-before". Then a click on the document's tab, and a letter typed:
# "document" must show the document with it. Then the same with a docked view,
# for diff-me.txt: "panel-after" must be as "panel-before".

# Its settings, files, plugin and the mcp function.
# shellcheck source=docs/pr/scenarios/active-tab-after-review.sh
source "$(dirname "${BASH_SOURCE[0]}")/active-tab-after-review.sh"
cp -r "$scenario_dir/plugins/diff-theme-demo" "$XDG_CONFIG_HOME/ferrispad/plugins/"

# late FILE NAME: the review, the view that FILE brings, the review's end.
late() {
  # shellcheck disable=SC2154  # shoot.sh sets work, app_env, bin and log
  local notes=$work/files/notes.txt
  mcp preview_edit "{\"path\": \"$notes\", \"old_string\": \"Never\", \"new_string\": \"Not\"}"
  wait_idle 20
  cp "$scenario_dir/fixtures/$1" "$work/files/"
  # shellcheck disable=SC2154
  (cd "$work/files" && exec env -i "${app_env[@]}" timeout 20 "$bin" "$1") >>"$log" 2>&1 \
    || die "the second launch did not hand the file over"
  wait_idle 20
  shot "$2-before"
  mcp reload_file "{\"path\": \"$notes\"}"
  wait_idle 20
  shot "$2-after"
}

scenario() {
  wait_idle
  late diff-theme.rs tab
  click 400 45
  xdotool mousemove 1919 1199
  type "x"
  wait_idle 20
  shot document
  late diff-me.txt panel
}
