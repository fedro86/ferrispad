# Scenario: "File Too Large" and the read-only viewer (T0106, T0110): a
# generated 3 MB fixture over a 2 MB editable limit, then "View Read-Only".
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 2'
OPEN_FILES=(generated-3000k.log)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"
gen_fixture generated-3000k.log 3072000

scenario() {
  shot too-large '^File Too Large$'
  # "View Read-Only", the first button under the message (y 105-135 before
  # T0162, 117-147 after it, 125-155 after T0164).
  click_in '^File Too Large$' 225 130
  shot readonly-viewer 'Read-Only Viewer\)$'
  close 'Read-Only Viewer\)$'
}
