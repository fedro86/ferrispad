# Scenario: a tail whose unsaved edits cannot be read back (their temp file
# is not UTF-8, T0213) next to its whole file in the saved session (T0216).
# Before: only notes.log opened, its tab standing for the tail too. After:
# the tail opens as well, as it is on disk. The toast is the same.

SETTINGS_EXTRA='"session_restore": "Full"'
OPEN_FILES=()

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_session-part-steps.sh"

write_session "$whole_entry" "$(tail_entry 00000000000f0216.tmp)"
printf 'third \xff line\nlast line\n' > "$session_dir/00000000000f0216.tmp"

scenario() {
  shot restored
}
