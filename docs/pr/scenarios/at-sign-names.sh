# Scenario: file names with '@' (T0165). FLTK reads '@' in a widget label
# as a symbol code: the last lone '@' hides the rest of the label, and "@@"
# draws as one '@'. Three generated fixtures with the same kind of name:
# a 1.5 MB one over the 1 MB warning (Large File Warning), a 3 MB one over
# the 2 MB editable limit (File Too Large), and a small one left open, for
# the status bar's path. Helpers: _dialog-helpers.sh.

SMALL='generated-@work notes a@@b @home.txt'
WARN='generated-@work notes a@@b @warn.log'
LARGE='generated-@work notes a@@b @big.log'
SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 2'
OPEN_FILES=("$SMALL" "$WARN" "$LARGE")

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"
gen_fixture "$SMALL" 2048
gen_fixture "$WARN" 1536000
gen_fixture "$LARGE" 3072000

scenario() {
  shot large-file-warning '^Large File Warning$'
  close '^Large File Warning$'
  shot too-large '^File Too Large$'
  close '^File Too Large$'
  editor
  shot status-bar
}
