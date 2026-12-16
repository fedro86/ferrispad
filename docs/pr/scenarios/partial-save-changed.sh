# Scenario: lines 2-10000 of a large log opened, then another program
# inserts a line at the start of the file, and the part is saved (T0209).
# Before: saved at the old offsets, silently. After: refused, with a
# message. Steps: _partial-save-steps.sh.

change_the_file() { sed -i '1i inserted by another program' "$1"; }

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_partial-save-steps.sh"
