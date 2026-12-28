# Scenario: the signs of the bidi control characters (T0228) in the read-only
# viewer of large files: a generated 3 MB file over a 2 MB editable limit.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/bidi-controls-viewer.sh \
#       <outdir> --before origin/ticket/T0229
#
# Shot: signs-viewer, the viewer with bidi-controls.txt at the file's start.
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 2'
VIEWER_FIXTURE=generated-bidi-viewer.txt
OPEN_FILES=("$VIEWER_FIXTURE")

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

{
  cat "$scenario_dir/fixtures/bidi-controls.txt"
  { yes 'a line of plain text 0123456789' || true; } | head -c 3000000
} > "$scenario_dir/fixtures/$VIEWER_FIXTURE"

scenario() {
  # "View Read-Only", the first button under the message.
  click_in '^File Too Large$' 225 130
  wait_idle
  shot signs-viewer 'Read-Only Viewer\)$'
}
