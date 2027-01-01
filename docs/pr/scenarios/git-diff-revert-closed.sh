# Scenario: Revert to HEAD in the diff of a document that was closed (T0274),
# in the smallest window, 364 x 271. As git-diff-revert-other-tab.sh: the diff
# of notes.txt, then its tab is closed, and the revert. Before, the view closes
# and nothing is said. After, a notice says why nothing changed.

# Its settings, files, repository and steps.
# shellcheck source=docs/pr/scenarios/git-diff-revert-other-tab.sh
source "$(dirname "${BASH_SOURCE[0]}")/git-diff-revert-other-tab.sh"

scenario() {
  wait_idle 20
  diff_of "$NOTES"
  click 76 50 # the x of its tab
  wait_idle
  tab "$DIFF"
  # shellcheck disable=SC2154  # shoot.sh sets wid
  xdotool windowsize "$wid" 364 271
  wait_idle
  shot open
  revert 212
  shot closed
}
