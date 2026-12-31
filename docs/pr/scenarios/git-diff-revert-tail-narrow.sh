# Scenario: git-diff-revert-tail-refused.sh with the main window in its
# smallest size when the question is answered (T0262): the message must show
# whole. The window has the size that the menu bar needs, 316x400; it is
# squeezed after the click on the docked view's button, which it would cut.

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/git-diff-revert-tail-refused.sh"

scenario() {
  click 300 200
  key ctrl+Home
  type 'my edit, '
  key ctrl+shift+d
  wait_idle 20
  click 900 433
  wait_idle
  # shellcheck disable=SC2154  # shoot.sh sets wid
  xdotool windowsize "$wid" 316 400
  wait_idle
  click_in '^Revert to HEAD$' 247 112
  # At once: the message goes away by itself.
  shot refused
}
