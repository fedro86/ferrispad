# Scenario: git-diff-revert-tail.sh, with the file's first line changed
# since HEAD too (T0262): what HEAD has in the place of the open part cannot
# be told, so Revert to HEAD changes nothing and a message says why.

change_the_rest='1s/$/, changed/'
# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/git-diff-revert-tail.sh"
