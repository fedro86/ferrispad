# Scenario: themed popups that name a file with a long name (T0212, T0214):
# the Large File Warning, and Save As's question about the bytes that are
# not UTF-8. Steps: _not-utf8-steps.sh.
NOT_UTF8_FIXTURE=generated-night-shift-export-from-the-warehouse-scanner-2026-12-16-not-utf8.txt
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_not-utf8-steps.sh"

scenario() {
  shot warning '^Large File Warning$'
  open_large
  # File → Save As... (the fourth item).
  menu File; click 30 136
  shot save-as-question '^Bytes That Are Not UTF-8$'
  close '^Bytes That Are Not UTF-8$'
}
