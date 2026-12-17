# Scenario: the read-only viewer's Go to Line with a range past the file's
# end, then Open (T0210, ferrispad-a0's review). The fixture is 3 MB of
# 32-byte lines, 93750 of them, over the 2 MB editable limit. Before: the
# label said "Lines 93700-999999", and so did the opened tab's name. After:
# both stop at the file's last line, 93750. The viewer is 900x700: the Go
# to Line field is 100 px wide from x 304, its button after it.
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 2'
VIEWER_FIXTURE=generated-viewer-lines.txt
OPEN_FILES=("$VIEWER_FIXTURE")

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

{ { yes 'a line of plain text 0123456789' || true; } | head -c 3000000; } \
  > "$scenario_dir/fixtures/$VIEWER_FIXTURE"
[ "$(wc -l < "$scenario_dir/fixtures/$VIEWER_FIXTURE")" -eq 93750 ] \
  || die "viewer fixture: not 93750 lines"

scenario() {
  # "View Read-Only", the first button under the message.
  click_in '^File Too Large$' 225 130
  wait_idle
  click_in 'Read-Only Viewer\)$' 354 22
  type '93700-999999'
  click_in 'Read-Only Viewer\)$' 452 22
  wait_idle
  shot viewer 'Read-Only Viewer\)$'
  click_in 'Read-Only Viewer\)$' 450 677
  wait_idle
  if xdotool search --all --onlyvisible --pid "$pid" --name '^Error$' >/dev/null; then
    shot refused '^Error$'
    close '^Error$'
  fi
  editor
  shot opened
}
