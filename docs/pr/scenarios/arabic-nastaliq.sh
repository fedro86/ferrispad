# Scenario: arabic-dots.txt in Noto Nastaliq Urdu, a very tall font, which
# fontconfig takes for Arabic letters on a system that prefers no other one
# (T0222, T0234). The font comes with shoot.sh's own Noto fonts.
#
#   .agents/skills/new-pr/compare.sh docs/pr/scenarios/arabic-nastaliq.sh <outdir>

SETTINGS_EXTRA=""
OPEN_FILES=(arabic-dots.txt)

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/_rtl-arabic-font.sh"
sed -i 's/Noto Sans Arabic/Noto Nastaliq Urdu/g' "$work/fonts.conf"

scenario() { shot arabic-nastaliq; }
