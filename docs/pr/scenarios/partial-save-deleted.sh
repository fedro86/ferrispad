# Scenario: lines 2-10000 of a large log opened, then the file is deleted,
# and the part is saved (T0209). Before: "Error saving file: No such file
# or directory". After: the file is named, and Save As is suggested.
# Steps: _partial-save-steps.sh.

change_the_file() { rm -- "$1"; }

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_partial-save-steps.sh"
