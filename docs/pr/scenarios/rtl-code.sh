# Scenario: right-to-left text in highlighted code and in a wrapped line, each
# line in its own direction (T0226), with Noto Sans Arabic as the Arabic font
# (see rtl-today-sans-arabic.sh).
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/rtl-code.sh <outdir> --font 18
#
# Shots:
#   code-plain        rtl-code.rs: a comment and a string in Arabic;
#   code-select       the comment's line selected from its 5th character on;
#   wrap-plain        rtl-wrap.txt: one long Arabic line with Latin words, wrapped;
#   wrap-select       part of it selected, over a wrap point.

SETTINGS_EXTRA=""
OPEN_FILES=(rtl-wrap.txt rtl-code.rs)

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"

scenario() {
  local i
  shot code-plain
  key ctrl+Home; for ((i = 0; i < 5; i++)); do key Right; done
  key shift+End
  shot code-select
  key ctrl+Tab
  shot wrap-plain
  key ctrl+Home; for ((i = 0; i < 40; i++)); do key Right; done
  key shift+Down
  shot wrap-select
}
