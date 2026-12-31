# Scenario: Save As onto a file that exists, in zenity's chooser (T0251).
# Steps: _save-as-replace-steps.sh. Needs shoot.sh's SAVE_AS_DIALOG opt-in,
# container only.

SAVE_AS_DIALOG=zenity
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_save-as-replace-steps.sh"
