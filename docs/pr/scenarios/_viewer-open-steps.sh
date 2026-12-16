# Shared steps of the viewer-open-*.sh scenarios (T0210): a file over the
# 2 MB editable limit, "View Read-Only", then the viewer's "Open
# (editable)". Before T0210 Open took the 1 MiB page as it was cut, as
# text decoded with U+FFFD; now it opens the page's whole lines as Open
# Lines does, and refuses lines that are not UTF-8 or longer than the
# editor takes. VIEWER_FIXTURE_CMD writes the fixture to the file named
# by $1. The viewer is 900x700; Open is centred in its bottom row.
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 2'
OPEN_FILES=("$VIEWER_FIXTURE")

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

"$VIEWER_FIXTURE_CMD" "$scenario_dir/fixtures/$VIEWER_FIXTURE"
[ "$(wc -c < "$scenario_dir/fixtures/$VIEWER_FIXTURE")" -gt 2097152 ] \
  || die "viewer fixture: not over 2 MB"

scenario() {
  # "View Read-Only", the first button under the message.
  click_in '^File Too Large$' 225 130
  wait_idle
  shot viewer 'Read-Only Viewer\)$'
  click_in 'Read-Only Viewer\)$' "${VIEWER_OPEN_X:-450}" 677
  wait_idle
  if xdotool search --all --onlyvisible --pid "$pid" --name '^Error$' >/dev/null; then
    shot refused '^Error$'
    close '^Error$'
    editor
  fi
  shot opened
}
