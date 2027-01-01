# Scenario: save-hooks.sh with the main window in its smallest size, the
# 316x400 that the menu bar needs (T0271): the message must show whole.

smallest_window=1
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/save-hooks.sh"
