# Scenario: not-utf8-open.sh with a NUL byte too, and a long file name
# (T0210): one toast says both, and it must fit without clipping.
NOT_UTF8_FIXTURE=generated-night-shift-export-from-the-warehouse-scanner-2026-12-16-not-utf8.txt
NOT_UTF8_NUL=1
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/_not-utf8-steps.sh"

scenario() {
  open_large
  shot opened
}
