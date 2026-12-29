# Scenario: the tail of notes.log is open, and the whole notes.log is opened
# (T0241).
#
# The tail comes from a saved session. The file is opened from the command
# line, by a second launch that hands it to this window (T0134). Before:
# only the tail's tab, and nothing says why. After: the whole file in a tab
# of its own, next to the tail. Steps: _session-part-steps.sh.

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_session-part-steps.sh"

write_session "$(tail_entry)"

scenario() {
  shot tail
  (cd "$work/files" && exec env -i "${app_env[@]}" timeout 20 "$bin" notes.log) >>"$log" 2>&1 \
    || die "the second launch did not hand the file over"
  wait_idle
  shot opened
}
