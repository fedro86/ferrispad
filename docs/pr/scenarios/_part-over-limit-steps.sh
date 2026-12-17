# Shared steps of open-tail-over-limit.sh and open-lines-over-limit.sh
# (T0211): a generated file of 15,000 lines of 191 bytes (about 2.7 MB)
# over a 1 MB editable limit. Its last 10,000 lines, and its lines
# 1-10000, are about 1.8 MB: more than FerrisPad edits at once. Before
# T0211, Open Tail and Open Lines read them anyway (no part was capped);
# now they are refused with a message. `refused` shows the Error dialog
# when there is one, else the main window. Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 1'
OPEN_FILES=(generated-long-lines.log)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

long_lines_fixture() {
  local f=$scenario_dir/fixtures/generated-long-lines.log
  if [ "$(stat -c %s "$f" 2>/dev/null)" != 2865000 ]; then
    { yes "$(printf 'w%.0s' $(seq 1 190))" || true; } | head -n 15000 > "$f"
  fi
  [ "$(wc -c < "$f")" = 2865000 ] || die "long-lines fixture: not 2865000 bytes"
}
long_lines_fixture

# The Error dialog if the app shows one, else the main window.
shot_refused() {
  if xdotool search --all --onlyvisible --pid "$pid" --name '^Error$' >/dev/null 2>&1; then
    shot refused '^Error$'
  else
    shot refused
  fi
}
