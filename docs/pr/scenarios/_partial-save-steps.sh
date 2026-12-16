# Shared steps of the partial-save-*.sh scenarios (T0209): a file too
# large to edit whole, lines 2-10000 opened with Open Lines, one character
# typed, then another program changes the file (change_the_file, on the
# run's own copy of the fixture in shoot.sh's $work/files), and File →
# Save. Before T0209 the save wrote at the old offsets without a word; now
# it is refused with a message. The fixture is generated: about 2.4 MB,
# over the 1 MB editable limit set below. Menu items are clicked at their
# measured places (File menu, 16 px font, as in _nul-bytes-steps.sh).
# Helpers: _dialog-helpers.sh.

SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 1'
OPEN_FILES=(generated-app-log.txt)

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"

app_log_fixture() {
  local f=$scenario_dir/fixtures/generated-app-log.txt
  [ -f "$f" ] || seq -f 'line %06g of app.log' 1 200000 > "$f"
  [ "$(wc -c < "$f")" -gt 1048576 ] || die "app-log fixture: not over 1 MB"
}
app_log_fixture

scenario() {
  # The File Too Large dialog (450x298): "Open Lines:" at y 209-239, then
  # the start line field ("1").
  click_in '^File Too Large$' 160 224
  key End
  key BackSpace
  type 2
  click_in '^File Too Large$' 50 224
  wait_idle
  # One typed character at the start of the part, then the change.
  click 120 111; key ctrl+Home; type 'x'
  shot edited
  change_the_file "$work/files/generated-app-log.txt"
  # File → Save (the third item).
  menu File; click 21 112
  wait_idle
  shot saved
}
