# Scenario: save-hook-tail.sh with the main window in its smallest size, the
# 316x400 that the menu bar needs (T0267): the notice must show whole.

smallest_window=1
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/save-hook-tail.sh"
