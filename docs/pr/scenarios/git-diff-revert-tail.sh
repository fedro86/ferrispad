# Scenario: the Git Diff plugin with only the last ten lines of notes.log
# open (T0262), from a saved session. The plugin is the published one
# (tests/fixtures/official_plugins/git-diff), the repository a real one. A
# line of the tail is changed, then Show Git Diff, Revert to HEAD and
# File > Save. Before: the tab gets all forty lines, and the file has its
# first thirty twice. After: the tab is as at HEAD, and git finds no change.
# GIT_DIFF_PLUGIN=<folder> takes another version of the plugin.
# git-diff-revert-tail-refused.sh sets change_the_rest. The log has the
# file's line count and git's own diff. Steps: _session-part-steps.sh.

SETTINGS_EXTRA='"plugins_enabled": true, "session_restore": "Full",
  "plugin_approvals": {"dir:git-diff": {"approved_commands": ["git"]}}'
OPEN_FILES=()
tail_lines=10

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_session-part-steps.sh"
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

mkdir -p "$XDG_CONFIG_HOME/ferrispad/plugins/git-diff"
plugin=${GIT_DIFF_PLUGIN:-$scenario_dir/../../../tests/fixtures/official_plugins/git-diff}
cp "$plugin/init.lua" "$plugin/plugin.toml" "$XDG_CONFIG_HOME/ferrispad/plugins/git-diff/"

in_repo() { GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 git -C "$work/files" "$@"; }
seq -f 'line %03g of the notes' 1 40 > "$notes"
in_repo init -q
in_repo add notes.log
in_repo -c user.name=T -c user.email=t@example.com commit -q -m notes
[ -z "${change_the_rest:-}" ] || sed -i "$change_the_rest" "$notes"
write_session "$(tail_entry)"

scenario() {
  click 300 200
  key ctrl+Home
  type 'my edit, '
  key ctrl+shift+d
  wait_idle 20
  shot diff
  # Revert to HEAD, in the docked view's title row, then in the question.
  click 900 433
  wait_idle
  click_in '^Revert to HEAD$' 247 112
  focus_main
  wait_idle
  shot reverted
  menu File; click 21 112 # Save
  wait_idle
  shot saved
  # shellcheck disable=SC2154  # shoot.sh sets log
  {
    echo "notes.log: $(wc -l < "$notes") lines, 'line 001' $(grep -c 'line 001' "$notes") time(s)"
    in_repo diff --stat
  } >> "$log"
}
