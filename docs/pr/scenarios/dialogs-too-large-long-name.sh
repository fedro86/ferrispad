# Scenario: "File Too Large" for a file with a long name (T0164): a
# generated 3 MB fixture over a 2 MB editable limit, whose 255-character
# name has no space, so FLTK cannot wrap it. The dialog shortens it in the
# middle and keeps the extension. Helpers: _dialog-helpers.sh.

LONG_FIXTURE=generated-server-access-log-2026-12-10-production-eu-west-frontend-0001-with-request-headers-and-response-bodies-captured-for-debugging-the-intermittent-timeout-issue-reported-by-the-customer-support-team-on-monday-morning-after-the-deploy-4.log
SETTINGS_EXTRA='"session_restore": "Off", "large_file_warning_mb": 1, "max_editable_size_mb": 2'
OPEN_FILES=("$LONG_FIXTURE")

scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_dialog-helpers.sh"
gen_fixture "$LONG_FIXTURE" 3072000

scenario() {
  shot too-large-long-name '^File Too Large$'
}
