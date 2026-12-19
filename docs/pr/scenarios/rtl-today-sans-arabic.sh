# Scenario: rtl-today.sh with Noto Sans Arabic as the Arabic-script
# fallback (T0222, a study).
#
# shoot.sh's fonts.conf prefers Noto Sans Mono for monospace but names no
# Arabic font, so fontconfig falls back to Noto Nastaliq Urdu for Arabic and
# Persian characters: a very tall font, which FLTK draws below the line
# (see T0222's Notes). A desktop such as Fedora's prefers Noto Sans Arabic.
# This variant adds that preference after the monospace and sans-serif
# ones, then runs the same steps and shots as rtl-today.sh.
#
#   .agents/skills/new-pr/shoot.sh /ferrispad-target/debug/FerrisPad <outdir> \
#       docs/pr/scenarios/rtl-today-sans-arabic.sh --theme light --font 18

# shellcheck source=/dev/null
source "$(dirname "${BASH_SOURCE[0]}")/rtl-today.sh"

sed -i 's|</fontconfig>|  <alias binding="strong"><family>monospace</family><prefer><family>Noto Sans Arabic</family></prefer></alias>\n  <alias binding="strong"><family>Courier</family><prefer><family>Noto Sans Arabic</family></prefer></alias>\n  <alias binding="strong"><family>sans-serif</family><prefer><family>Noto Sans Arabic</family></prefer></alias>\n</fontconfig>|' "$work/fonts.conf"
