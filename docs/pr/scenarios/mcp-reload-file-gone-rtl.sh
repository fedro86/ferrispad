# Scenario: mcp-reload-file-gone-min.sh for a long Arabic name (T0261). The
# notice starts at the left with its words, and the name follows, shortened.

LONG_FIXTURE=ملاحظات-اجتماع-الفريق-الأسبوعي-حول-خطة-الإصدار-القادم.txt
scenario_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$scenario_dir/_rtl-arabic-font.sh"
# shellcheck source=/dev/null
source "$scenario_dir/mcp-reload-file-gone-min.sh"
